// Sin consola extra en las compilaciones de publicación de Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Shell Tauri de KeroLauncher Next.
//!
//! La interfaz nunca envía rutas: las carpetas se eligen con el diálogo nativo, que se abre desde
//! Rust, y se guardan aquí. Los comandos de lectura solo leen esas carpetas.
//!
//! La carpeta de Jugar es la carpeta `.TecniLauncher` del launcher WPF, que Next usa en el sitio
//! (D3 revisada): `Data/perfiles.json`, `Data/config.json`, `Instances/<Nombre>/` y `Global/`.
//! Se recuerda entre aperturas en `preferences.json` (`kero_prefs`), en la carpeta de
//! configuración de la app. Solo guarda esa ruta.
//!
//! Escriben datos crear o editar un perfil (`profile_create`, `profile_update`), el nombre
//! offline (`account_set_offline_name`) y Jugar (último perfil y tiempo de juego), siempre sobre
//! `Data/perfiles.json` y `Data/config.json` con el guardado de `kero-legacy` (temporal y copia
//! `.bak`, como el WPF).
//!
//! Jugar (`play_start`) descarga y comprueba Minecraft Vanilla y el Java de Mojang en `Global/`
//! (la misma raíz que el WPF; solo Java se descarga aparte) y abre el juego con la partida en la
//! carpeta del perfil. Solo perfiles Vanilla, con cuenta offline (`kero-play`). La interfaz
//! consulta el avance con `play_status`: no hay eventos ni permisos de core.

mod accounts;
mod addons;
mod clients;
mod close;
mod modpacks;
mod options;
mod personal;
mod friends;
mod notify;
mod p2p;
mod sysmem;
mod tray;
mod share;
mod update;
mod stats;

use std::path::PathBuf;
use std::sync::Mutex;

use accounts::{Accounts, AccountsView, Active};
use kero_auth::{AccountKind, AuthError, AuthErrorCode};

use kero_minecraft::{HttpFetcher, McError, McErrorCode, Platform};
use kero_play::{PlayConfig, PlaySession, PlayStatus};
use kero_profiles::{
    create_profile, delete_profile, set_offline_name, update_profile, ProfileError, ProfileErrorCode, ProfileInput,
    SaveOptions, SaveResult,
};
use kero_storage::validate_destination;
use kero_view::{library_view, ErrorCode, LibraryView, ViewError};
use serde::Serialize;
use tauri::{Manager, Runtime, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

/// Carpeta de Jugar abierta ahora.
#[derive(Default)]
struct Library(Mutex<Option<PathBuf>>);

/// Ruta de `preferences.json`. `None` si el sistema no da una carpeta de configuración: entonces
/// la app funciona igual, pero no recuerda la carpeta.
struct Prefs(Option<PathBuf>);

impl Prefs {
    fn in_config_dir<R: Runtime>(app: &tauri::App<R>) -> Self {
        Self(
            app.path()
                .app_config_dir()
                .ok()
                .map(|d| d.join(kero_prefs::FILE_NAME)),
        )
    }
}

/// Carpeta abierta en Jugar tras elegirla. `remember_error` explica por qué no se pudo recordar
/// para la próxima apertura (la carpeta se muestra igual).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LibraryChoice {
    library: LibraryView,
    remember_error: Option<String>,
}

/// Lo que Jugar muestra al iniciar.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StartupLibrary {
    /// Carpeta recordada (o la ya abierta en esta ejecución), aunque no se haya podido leer.
    folder: Option<String>,
    library: Option<LibraryView>,
    error: Option<ViewError>,
}

/// Abre el diálogo nativo de carpetas. `None` si el usuario cancela.
pub(crate) async fn pick_folder<R: Runtime>(window: &WebviewWindow<R>, title: &str) -> Option<PathBuf> {
    let builder = window.dialog().file().set_title(title).set_parent(window);
    tauri::async_runtime::spawn_blocking(move || builder.blocking_pick_folder())
        .await
        .ok()
        .flatten()
        .and_then(|p| p.into_path().ok())
}

// --- Jugar (solo lectura de los datos) ---------------------------------------------------------

/// Lee una carpeta de Jugar con las comprobaciones de ruta de `kero-storage` (absoluta, sin
/// «..», carpeta real). No escribe nada.
fn open_library(path: &std::path::Path) -> Result<LibraryView, ViewError> {
    let view = library_view(path)?;
    validate_destination(std::path::Path::new(&view.folder), &[])
        .map_err(|e| ViewError::new(ErrorCode::NotAFolder, e.to_string()))?;
    Ok(view)
}

/// Recuerda la carpeta para la próxima apertura. Devuelve el motivo si no se pudo.
fn remember(prefs: &Prefs, view: &LibraryView) -> Option<String> {
    let Some(file) = &prefs.0 else {
        return Some("el sistema no indica una carpeta de configuración para la app".into());
    };
    kero_prefs::remember_library_folder(file, std::path::Path::new(&view.folder))
        .err()
        .map(|e| e.to_string())
}

/// Al iniciar: abre la carpeta recordada, si la hay. Solo lee esa carpeta; nunca busca otras.
#[tauri::command]
fn startup_library(
    library: State<'_, Library>,
    prefs: State<'_, Prefs>,
    default: State<'_, DefaultFolder>,
) -> StartupLibrary {
    let mut current = library.0.lock().unwrap();
    // Siempre la carpeta del launcher (ya no se elige otra). La recordada solo se usa si este
    // sistema no da ninguna (y en las pruebas).
    if current.is_none() {
        if let Some(d) = default.0.clone() {
            if d.is_dir() || std::fs::create_dir_all(&d).is_ok() {
                *current = Some(d);
            }
        }
    }
    if current.is_none() {
        let loaded = match &prefs.0 {
            Some(file) => kero_prefs::load(file),
            None => Ok(None),
        };
        match loaded {
            Ok(p) => *current = p.and_then(|p| p.library_folder),
            Err(e) => {
                return StartupLibrary {
                    folder: None,
                    library: None,
                    error: Some(ViewError::new(ErrorCode::PrefsUnreadable, e.to_string())),
                }
            }
        }
    }
    let Some(path) = current.clone() else {
        return StartupLibrary {
            folder: None,
            library: None,
            error: None,
        };
    };
    drop(current);
    let (library, error) = match open_library(&path) {
        Ok(v) => (Some(v), None),
        Err(e) => (None, Some(e)),
    };
    StartupLibrary {
        folder: Some(path.display().to_string()),
        library,
        error,
    }
}

/// Carpeta que se abre si no hay ninguna elegida. En las pruebas, una temporal o ninguna.
pub struct DefaultFolder(pub Option<PathBuf>);

/// Carpeta de datos del WPF: `ApplicationData` de .NET + `.TecniLauncher`, igual que `Core.cs`.
/// - Windows: `%APPDATA%\.TecniLauncher`.
/// - Linux y macOS: `$XDG_CONFIG_HOME/.TecniLauncher` o, si no está, `~/.config/.TecniLauncher`
///   (lo que .NET devuelve en esos sistemas).
fn default_library_folder() -> Option<PathBuf> {
    let var = |k: &str| {
        std::env::var_os(k)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = if cfg!(windows) {
        var("APPDATA")?
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))?
    };
    Some(base.join(".TecniLauncher"))
}

/// Elige otra carpeta. Solo se recuerda si se ha podido leer bien; si no, se muestra el error y
/// se mantiene la recordada.
#[tauri::command]
async fn choose_library_folder<R: Runtime>(
    window: WebviewWindow<R>,
    library: State<'_, Library>,
    prefs: State<'_, Prefs>,
) -> Result<Option<LibraryChoice>, ViewError> {
    let Some(path) = pick_folder(&window, "Elige la carpeta .TecniLauncher").await else {
        return Ok(None);
    };
    *library.0.lock().unwrap() = Some(path.clone());
    let library = open_library(&path)?;
    let remember_error = remember(&prefs, &library);
    Ok(Some(LibraryChoice {
        library,
        remember_error,
    }))
}

#[tauri::command]
fn reload_library(library: State<'_, Library>) -> Result<Option<LibraryView>, ViewError> {
    let path = library.0.lock().unwrap().clone();
    path.map(|p| open_library(&p)).transpose()
}

// --- Crear y editar perfiles --------------------------------------------------------------------

fn library_folder(library: &Library) -> Result<PathBuf, ProfileError> {
    library.0.lock().unwrap().clone().ok_or_else(|| {
        ProfileError::new(
            ProfileErrorCode::NoFolder,
            "elige primero la carpeta .TecniLauncher en Jugar",
        )
    })
}

/// Crea un perfil en la carpeta abierta en Jugar. `base_revision` es la revisión que vio el
/// usuario: si `perfiles.json` o `config.json` cambiaron entretanto, no se guarda.
#[tauri::command]
async fn profile_create<R: Runtime>(
    app: tauri::AppHandle<R>,
    mut input: ProfileInput,
    base_revision: u64,
) -> Result<SaveResult, ProfileError> {
    let dest = library_folder(&app.state::<Library>())?;
    // «Por defecto del launcher» = Ajustes › RAM predeterminada.
    if input.memory_mb.is_none() {
        input.memory_mb = Some(options::default_memory(&app.state::<Prefs>()));
    }
    let game_options = options::game_options(&app.state::<Prefs>());
    tauri::async_runtime::spawn_blocking(move || {
        let saved = create_profile(&dest, base_revision, &input, &SaveOptions::default())?;
        if let Some(g) = &input.game {
            // El perfil ya está creado y sirve sin ellas: un fallo aquí no es un error.
            let dir = kero_legacy::store::instance_dir(&dest, &saved.profile_id);
            let _ = kero_play::game_options::write_new(&dir, &g.minecraft_version, &game_options);
        }
        Ok(saved)
    })
    .await
    .map_err(|_| {
        ProfileError::new(
            ProfileErrorCode::Io,
            "el guardado terminó de forma inesperada",
        )
    })?
}

/// Error si hay una partida, una instalación o una importación en marcha.
pub(crate) fn not_busy<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<(), McError> {
    let busy = app.state::<Play>().0.status().is_busy()
        || app.state::<modpacks::Modpacks>().0.status().is_busy()
        || app.state::<share::ShareImport>().is_busy();
    if busy {
        return Err(McError::new(
            McErrorCode::Busy,
            "Espera a que termine la partida o la instalación en marcha.",
        ));
    }
    Ok(())
}

/// Con Minecraft abierto (o descargando) no se puede borrar ni mover la carpeta del perfil.
fn not_in_use<R: Runtime>(app: &tauri::AppHandle<R>, id: &str) -> Result<(), ProfileError> {
    if app.state::<Play>().0.status().busy_profile() == Some(id)
        || app.state::<modpacks::Modpacks>().0.busy_profile().as_deref() == Some(id)
    {
        return Err(ProfileError::new(
            ProfileErrorCode::InUse,
            "Este perfil está en uso. Cierra Minecraft o cancela la descarga y vuelve a intentarlo.",
        ));
    }
    Ok(())
}

/// Edita un perfil de la carpeta abierta en Jugar. Renombrar mueve su carpeta, como el WPF.
#[tauri::command]
async fn profile_update<R: Runtime>(
    app: tauri::AppHandle<R>,
    id: String,
    input: ProfileInput,
    base_revision: u64,
) -> Result<SaveResult, ProfileError> {
    let dest = library_folder(&app.state::<Library>())?;
    if input.name.trim() != id {
        not_in_use(&app, &id)?;
    }
    tauri::async_runtime::spawn_blocking(move || {
        update_profile(&dest, base_revision, &id, &input, &SaveOptions::default())
    })
    .await
    .map_err(|_| {
        ProfileError::new(
            ProfileErrorCode::Io,
            "el guardado terminó de forma inesperada",
        )
    })?
}

/// Borra un perfil de la carpeta abierta en Jugar (y su carpeta si está en `Instances`).
#[tauri::command]
async fn profile_delete<R: Runtime>(
    app: tauri::AppHandle<R>,
    id: String,
    base_revision: u64,
) -> Result<SaveResult, ProfileError> {
    let dest = library_folder(&app.state::<Library>())?;
    not_in_use(&app, &id)?;
    tauri::async_runtime::spawn_blocking(move || {
        delete_profile(&dest, base_revision, &id, &SaveOptions::default())
    })
    .await
    .map_err(|_| {
        ProfileError::new(
            ProfileErrorCode::Io,
            "el guardado terminó de forma inesperada",
        )
    })?
}

// --- Jugar (Vanilla, cuenta offline) -------------------------------------------------------------

/// Instalación y partida en curso de esta ventana.
#[derive(Default)]
struct Play(PlaySession);

/// Descarga de Mojang y proceso real del juego. Las pruebas usan `PlaySession` directamente.
fn play_config() -> Result<PlayConfig, McError> {
    let platform = Platform::current().ok_or_else(|| {
        McError::new(
            McErrorCode::JavaUnavailable,
            "Este sistema no está soportado para jugar desde Next.",
        )
    })?;
    Ok(PlayConfig {
        fetcher: std::sync::Arc::new(HttpFetcher::new()),
        platform,
        spawn: kero_minecraft::GameProcess::spawn,
        join: None,
    })
}

/// Empieza a preparar y abrir el perfil con el nombre offline guardado (Ajustes › Cuenta).
/// Comprueba sin red que el perfil se puede jugar; la descarga sigue en segundo plano (ver
/// `play_status`). Al abrirse la ventana del juego y al cerrarse el juego se guardan el último perfil
/// jugado y el tiempo de juego en `config.json` y `perfiles.json`.
#[tauri::command]
async fn play_start<R: Runtime>(
    app: tauri::AppHandle<R>,
    profile_id: String,
) -> Result<PlayStatus, McError> {
    start_play(app, profile_id, None).await
}

/// Jugar y entrar directo a `join` (`host:puerto`), p. ej. el mundo de un amigo por P2P.
pub(crate) async fn start_play<R: Runtime>(
    app: tauri::AppHandle<R>,
    profile_id: String,
    join: Option<String>,
) -> Result<PlayStatus, McError> {
    let folder = app
        .state::<Library>()
        .0
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| {
            McError::new(
                McErrorCode::ProfileNotFound,
                "Elige primero la carpeta .TecniLauncher en Jugar.",
            )
        })?;
    if app.state::<modpacks::Modpacks>().0.busy_profile().as_deref() == Some(profile_id.as_str()) {
        return Err(McError::new(
            McErrorCode::Busy,
            "Este perfil se está cambiando de versión. Espera a que termine.",
        ));
    }
    // Cuenta en uso (Ajustes › Cuenta). Renovar el token puede necesitar red.
    let handle = app.clone();
    let account =
        tauri::async_runtime::spawn_blocking(move || handle.state::<Accounts>().for_play())
            .await
            .map_err(|_| McError::new(McErrorCode::Io, "No se pudo preparar la cuenta."))?
            .map_err(|e| {
                McError::new(
                    McErrorCode::NotPlayable,
                    format!(
                        "No se pudo usar tu cuenta: {} Puedes elegir otra en Ajustes › Cuenta.",
                        e.message
                    ),
                )
            })?;
    app.state::<Play>()
        .0
        .start(&folder, &profile_id, account, PlayConfig { join, ..play_config()? })
}

/// Abre en el explorador la carpeta de juego del perfil (`RutaCarpeta`). La crea si falta.
#[tauri::command]
fn open_profile_folder(library: State<'_, Library>, profile_id: String) -> Result<(), McError> {
    let not_found = || McError::new(McErrorCode::ProfileNotFound, "El perfil ya no existe.");
    let folder = library.0.lock().unwrap().clone().ok_or_else(not_found)?;
    let store = kero_legacy::store::load_wpf(&folder)
        .map_err(|e| McError::new(McErrorCode::Io, e.to_string()))?;
    let p = store
        .state
        .profiles
        .iter()
        .find(|p| p.id == profile_id)
        .ok_or_else(not_found)?;
    let dir = std::path::PathBuf::from(&p.game_dir.path);
    if !dir.is_absolute() {
        return Err(McError::new(
            McErrorCode::NotPlayable,
            "La carpeta del perfil no es una ruta válida en este equipo.",
        ));
    }
    std::fs::create_dir_all(&dir).map_err(|e| McError::io("No se pudo crear la carpeta", &e))?;
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(&dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| McError::io("No se pudo abrir la carpeta", &e))
}

/// Cancela la descarga en curso. Con el juego abierto no hace nada (ver `play_stop`).
#[tauri::command]
fn play_cancel(play: State<'_, Play>) -> PlayStatus {
    play.0.cancel()
}

/// Cierra Minecraft desde Next (botón «Cerrar»).
#[tauri::command]
fn play_stop(play: State<'_, Play>) -> PlayStatus {
    play.0.stop()
}

#[tauri::command]
fn play_status(play: State<'_, Play>) -> PlayStatus {
    play.0.status()
}

// --- Listas de versiones (selectores del formulario de perfil) ----------------------------------

/// Versiones de Minecraft de Mojang (solo *release* salvo `snapshots`), la más nueva primero.
#[tauri::command]
async fn catalog_minecraft_versions(
    snapshots: bool,
) -> Result<Vec<kero_minecraft::catalog::GameVersion>, McError> {
    tauri::async_runtime::spawn_blocking(move || {
        kero_minecraft::catalog::minecraft_versions(&HttpFetcher::new(), snapshots)
    })
    .await
    .map_err(|_| {
        McError::new(
            McErrorCode::Network,
            "No se pudo leer la lista de versiones.",
        )
    })?
}

/// Versiones de un loader para una versión de Minecraft, la más nueva primero.
#[tauri::command]
async fn catalog_loader_versions(
    loader: kero_minecraft::catalog::CatalogLoader,
    minecraft: String,
) -> Result<Vec<String>, McError> {
    tauri::async_runtime::spawn_blocking(move || {
        kero_minecraft::catalog::loader_versions(&HttpFetcher::new(), loader, &minecraft)
    })
    .await
    .map_err(|_| {
        McError::new(
            McErrorCode::Network,
            "No se pudo leer la lista de versiones.",
        )
    })?
}

// --- Cuenta (nombre offline) -----------------------------------------------------------------------

/// Guarda el nombre de jugador offline (`UltimoNombreOffline` de `config.json`).
#[tauri::command]
async fn account_set_offline_name<R: Runtime>(
    app: tauri::AppHandle<R>,
    name: String,
    base_revision: u64,
) -> Result<SaveResult, ProfileError> {
    let dest = library_folder(&app.state::<Library>())?;
    tauri::async_runtime::spawn_blocking(move || {
        set_offline_name(&dest, base_revision, &name, &SaveOptions::default())
    })
    .await
    .map_err(|_| {
        ProfileError::new(
            ProfileErrorCode::Io,
            "el guardado terminó de forma inesperada",
        )
    })?
}

// --- Cuentas Microsoft y TecniStudio ------------------------------------------------------------

#[tauri::command]
fn account_status(accounts: State<'_, Accounts>) -> AccountsView {
    accounts.view()
}

/// Elige con qué cuenta se juega (`offline`, `microsoft` o `tecnistudio`).
#[tauri::command]
fn account_use(accounts: State<'_, Accounts>, active: Active) -> Result<AccountsView, AuthError> {
    accounts.set_active(active)?;
    Ok(accounts.view())
}

#[tauri::command]
async fn account_logout<R: Runtime>(
    app: tauri::AppHandle<R>,
    kind: AccountKind,
) -> Result<AccountsView, AuthError> {
    tauri::async_runtime::spawn_blocking(move || app.state::<Accounts>().logout(kind))
        .await
        .map_err(|_| AuthError::new(AuthErrorCode::Server, "No se pudo cerrar la sesión."))
}

/// Correo y contraseña de TecniStudio. La contraseña solo se envía a TecniStudio; no se guarda.
#[tauri::command]
async fn account_login_tecnistudio<R: Runtime>(
    app: tauri::AppHandle<R>,
    email: String,
    password: String,
) -> Result<AccountsView, AuthError> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Accounts>().login_tecnistudio(&email, &password)
    })
    .await
    .map_err(|_| AuthError::new(AuthErrorCode::Server, "No se pudo iniciar sesión."))?
}

/// Microsoft, con código de dispositivo: pide el código y abre
/// `microsoft.com/link` en el navegador del sistema (ahí funcionan contraseñas y passkeys).
#[tauri::command]
async fn account_microsoft_start<R: Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<accounts::DeviceView, AuthError> {
    let view =
        tauri::async_runtime::spawn_blocking(move || app.state::<Accounts>().microsoft_start())
            .await
            .map_err(|_| AuthError::new(AuthErrorCode::Server, "No se pudo iniciar sesión."))??;
    open_in_browser(&view.verification_uri);
    Ok(view)
}

/// Espera a que el usuario termine en el navegador.
#[tauri::command]
async fn account_microsoft_wait<R: Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<AccountsView, AuthError> {
    tauri::async_runtime::spawn_blocking(move || app.state::<Accounts>().microsoft_wait())
        .await
        .map_err(|_| AuthError::new(AuthErrorCode::Server, "No se pudo iniciar sesión."))?
}

#[tauri::command]
fn account_microsoft_cancel(accounts: State<'_, Accounts>) {
    accounts.microsoft_cancel();
}

/// Abre una URL `https://` de Microsoft en el navegador del sistema.
fn open_in_browser(url: &str) {
    if !url.starts_with("https://") {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .creation_flags(0x0800_0000)
            .spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

/// Comandos y estado de la app (también lo usan las pruebas con el runtime simulado). La ruta de
/// las preferencias (`Prefs`) la pone `main` o cada prueba: así las pruebas nunca tocan la
/// carpeta de configuración real.
fn builder<R: Runtime>(base: tauri::Builder<R>) -> tauri::Builder<R> {
    base.manage(Library::default())
        .manage(Play::default())
        .manage(clients::Clients::default())
        .manage(modpacks::Modpacks::default())
        .manage(modpacks::ModpackLinks::default())
        .manage(share::ShareImport::default())
        .invoke_handler(tauri::generate_handler![
            startup_library,
            choose_library_folder,
            reload_library,
            profile_create,
            profile_update,
            play_start,
            play_cancel,
            play_stop,
            play_status,
            account_set_offline_name,
            catalog_minecraft_versions,
            catalog_loader_versions,
            open_profile_folder,
            account_status,
            account_use,
            account_logout,
            account_login_tecnistudio,
            account_microsoft_start,
            account_microsoft_wait,
            account_microsoft_cancel,
            clients::client_list,
            clients::client_set_ram,
            clients::client_set_pvp,
            clients::client_play,
            addons::addons_search,
            addons::addons_install,
            addons::addons_installed,
            addons::addons_versions,
            stats::onboarding_get,
            stats::onboarding_done,
            update::update_check,
            update::update_install,
            addons::addons_updates,
            addons::addons_apply_updates,
            profile_delete,
            share::share_create,
            friends::friends_call,
            p2p::world_lan,
            p2p::world_host_start,
            p2p::world_host_view,
            p2p::world_host_kick,
            p2p::world_host_stop,
            p2p::world_join,
            p2p::world_join_view,
            p2p::world_join_stop,
            p2p::world_play,
            notify::notify_os,
            sysmem::system_memory_mb,
            share::share_import,
            share::share_import_status,
            share::share_import_cancel,
            addons::addons_set_enabled,
            addons::addons_remove,
            addons::addons_sources,
            modpacks::modpacks_search,
            modpacks::modpacks_versions,
            modpacks::modpacks_install,
            modpacks::modpacks_status,
            modpacks::modpacks_cancel,
            modpacks::modpacks_missing,
            modpacks::modpacks_open_page,
            modpacks::modpacks_collect,
            modpacks::modpacks_details,
            modpacks::modpacks_installed,
            modpacks::modpacks_update,
            modpacks::modpacks_open_link,
            options::options_get,
            options::options_set,
            options::options_cache_size,
            options::options_clear_cache,
            options::game_options_get,
            options::game_options_set,
            options::game_options_from_profile,
            options::console_read,
            stats::stats_status,
            stats::stats_set,
            personal::skin_info,
            personal::open_link
        ])
}

/// Configuración y permisos de la app. `generate_context!` se expande una sola vez en todo el
/// binario: en macOS incrusta `Info.plist` como símbolo y dos expansiones chocan al enlazar las
/// pruebas.
fn context<R: Runtime>() -> tauri::Context<R> {
    tauri::generate_context!()
}

fn main() {
    // La instancia única va primero: la segunda copia avisa a la primera y se cierra.
    let base = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| tray::show_main(app)));
    builder(base)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        // Solo desde Rust (`update.rs`): la interfaz no tiene permisos del plugin.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let prefs = Prefs::in_config_dir(app);
            app.manage(prefs);
            app.manage(DefaultFolder(default_library_folder()));
            app.manage(p2p::Worlds::default());
            app.manage(update::Pending::default());
            app.manage(Accounts::system(app.path().app_config_dir().ok()));
            app.manage(stats::Stats::system(app));
            tray::setup(app.handle());
            options::start_background(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if close::requested(window) {
                    api.prevent_close();
                }
            }
        })
        .run(context())
        .expect("error al iniciar KeroLauncher Next");
}

#[cfg(test)]
mod tests;
