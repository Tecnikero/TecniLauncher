// Sin consola extra en las compilaciones de publicación de Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Shell Tauri de KeroLauncher Next.
//!
//! La interfaz nunca envía rutas: las carpetas se eligen con el diálogo nativo, que se abre desde
//! Rust, y se guardan aquí. Los comandos de lectura solo leen esas carpetas.
//!
//! La carpeta de Jugar se recuerda entre aperturas en `preferences.json` (`kero_prefs`), en la
//! carpeta de configuración de la app y separada de `state.json`. Solo guarda esa ruta.
//!
//! Escriben datos el asistente de importación (`import_apply`) y crear o editar un perfil
//! (`profile_create`, `profile_update`), siempre en `state.json` de la carpeta de Jugar y con el
//! guardado de `kero-storage`. El plan autorizado de la importación vive en
//! `kero_wizard::ImportWizard`: la interfaz solo recibe una vista y un token de un solo uso, y
//! no puede cambiar el origen, el destino ni el contenido del plan.
//!
//! Jugar (`play_start`) descarga y comprueba Minecraft Vanilla y el Java de Mojang dentro de la
//! carpeta de datos (`minecraft/`) y abre el juego con la partida en `instances/<id>/`. Solo
//! perfiles Vanilla creados en Next, con cuenta offline (`kero-play`). La interfaz consulta el
//! avance con `play_status`: no hay eventos ni permisos de core.

use std::path::PathBuf;
use std::sync::Mutex;

use kero_minecraft::{HttpFetcher, McError, McErrorCode, Platform};
use kero_play::{PlayConfig, PlaySession, PlayStatus};
use kero_profiles::{
    create_profile, update_profile, ProfileError, ProfileErrorCode, ProfileInput, SaveOptions,
    SaveResult,
};
use kero_storage::validate_destination;
use kero_view::{library_view, ErrorCode, LegacyPreviewView, LibraryView, ViewError};
use kero_wizard::{
    run_apply, ApplyOptions, ApplyResultView, DestView, ImportWizard, PlanView, WizardError,
    WizardErrorCode,
};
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

/// Sesión del asistente de importación.
#[derive(Default)]
struct Wizard(Mutex<ImportWizard>);

/// Abre el diálogo nativo de carpetas. `None` si el usuario cancela.
async fn pick_folder<R: Runtime>(window: &WebviewWindow<R>, title: &str) -> Option<PathBuf> {
    let builder = window.dialog().file().set_title(title).set_parent(window);
    tauri::async_runtime::spawn_blocking(move || builder.blocking_pick_folder())
        .await
        .ok()
        .flatten()
        .and_then(|p| p.into_path().ok())
}

fn internal(message: &str) -> WizardError {
    WizardError {
        code: WizardErrorCode::Io,
        message: message.to_owned(),
        checked_state: None,
        recovery: Vec::new(),
    }
}

// --- Jugar (solo lectura de los datos) ---------------------------------------------------------

/// Lee una carpeta de Jugar con las mismas comprobaciones de ruta que un destino de importación
/// (absoluta, sin «..», carpeta real). No escribe nada.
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
fn startup_library(library: State<'_, Library>, prefs: State<'_, Prefs>) -> StartupLibrary {
    let mut current = library.0.lock().unwrap();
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

/// Elige otra carpeta. Solo se recuerda si se ha podido leer bien; si no, se muestra el error y
/// se mantiene la recordada.
#[tauri::command]
async fn choose_library_folder<R: Runtime>(
    window: WebviewWindow<R>,
    library: State<'_, Library>,
    prefs: State<'_, Prefs>,
) -> Result<Option<LibraryChoice>, ViewError> {
    let Some(path) = pick_folder(&window, "Elige la carpeta de datos de KeroLauncher Next").await
    else {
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
            "elige primero la carpeta de datos de Next en Jugar",
        )
    })
}

/// Crea un perfil en la carpeta abierta en Jugar. `base_revision` es la revisión que vio el
/// usuario: si `state.json` cambió entretanto, no se guarda.
#[tauri::command]
async fn profile_create<R: Runtime>(
    app: tauri::AppHandle<R>,
    input: ProfileInput,
    base_revision: u64,
) -> Result<SaveResult, ProfileError> {
    let dest = library_folder(&app.state::<Library>())?;
    tauri::async_runtime::spawn_blocking(move || {
        create_profile(&dest, base_revision, &input, &SaveOptions::default())
    })
    .await
    .map_err(|_| {
        ProfileError::new(
            ProfileErrorCode::Io,
            "el guardado terminó de forma inesperada",
        )
    })?
}

/// Edita un perfil de la carpeta abierta en Jugar. Solo escribe en `state.json` de Next.
#[tauri::command]
async fn profile_update<R: Runtime>(
    app: tauri::AppHandle<R>,
    id: String,
    input: ProfileInput,
    base_revision: u64,
) -> Result<SaveResult, ProfileError> {
    let dest = library_folder(&app.state::<Library>())?;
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
    })
}

/// Empieza a preparar y abrir el perfil con el nombre offline dado. Comprueba sin red que el
/// perfil se puede jugar; la descarga sigue en segundo plano (ver `play_status`).
#[tauri::command]
fn play_start(
    library: State<'_, Library>,
    play: State<'_, Play>,
    profile_id: String,
    player_name: String,
) -> Result<PlayStatus, McError> {
    let folder = library.0.lock().unwrap().clone().ok_or_else(|| {
        McError::new(
            McErrorCode::ProfileNotFound,
            "Elige primero la carpeta de datos de Next en Jugar.",
        )
    })?;
    play.0
        .start(&folder, &profile_id, &player_name, play_config()?)
}

/// Cancela la descarga en curso. Con el juego abierto no hace nada: se cierra desde el juego.
#[tauri::command]
fn play_cancel(play: State<'_, Play>) -> PlayStatus {
    play.0.cancel()
}

#[tauri::command]
fn play_status(play: State<'_, Play>) -> PlayStatus {
    play.0.status()
}

// --- Asistente de importación ------------------------------------------------------------------

/// Empieza o termina el asistente: olvida origen, destino y plan. Falla si se está guardando.
#[tauri::command]
fn import_reset(wizard: State<'_, Wizard>) -> Result<(), WizardError> {
    wizard.0.lock().unwrap().reset()
}

/// Cancela antes de aplicar: anula el plan pendiente. No escribe nada.
#[tauri::command]
fn import_cancel(wizard: State<'_, Wizard>) -> Result<(), WizardError> {
    wizard.0.lock().unwrap().cancel()
}

#[tauri::command]
async fn import_choose_source<R: Runtime>(
    window: WebviewWindow<R>,
    wizard: State<'_, Wizard>,
) -> Result<Option<LegacyPreviewView>, WizardError> {
    let Some(path) = pick_folder(
        &window,
        "Elige la carpeta del launcher antiguo (.TecniLauncher)",
    )
    .await
    else {
        return Ok(None);
    };
    wizard.0.lock().unwrap().set_source(&path).map(Some)
}

#[tauri::command]
async fn import_choose_dest<R: Runtime>(
    window: WebviewWindow<R>,
    wizard: State<'_, Wizard>,
) -> Result<Option<DestView>, WizardError> {
    let Some(path) = pick_folder(&window, "Elige la carpeta de datos de KeroLauncher Next").await
    else {
        return Ok(None);
    };
    wizard.0.lock().unwrap().set_dest(&path).map(Some)
}

/// Calcula el plan para la selección. No escribe nada.
#[tauri::command]
async fn import_prepare<R: Runtime>(
    app: tauri::AppHandle<R>,
    profile_ids: Vec<String>,
    settings: bool,
) -> Result<PlanView, WizardError> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Wizard>()
            .0
            .lock()
            .unwrap()
            .prepare(profile_ids, settings)
    })
    .await
    .map_err(|_| internal("no se pudo preparar el plan"))?
}

/// Aplica el plan del token. El plan se retira de la sesión antes de escribir: un segundo envío
/// recibe `busy` o `plan_expired` y no escribe nada.
#[tauri::command]
async fn import_apply<R: Runtime>(
    app: tauri::AppHandle<R>,
    token: String,
) -> Result<ApplyResultView, WizardError> {
    tauri::async_runtime::spawn_blocking(move || {
        let wizard = app.state::<Wizard>();
        // Comprobaciones y retirada del plan con la sesión bloqueada.
        let ticket = wizard.0.lock().unwrap().begin_apply(&token)?;
        let dest = ticket.dest().to_path_buf();
        // La escritura se hace sin bloquear la sesión, para que otro envío vea «ocupado».
        let result = run_apply(ticket, &ApplyOptions::default());
        wizard.0.lock().unwrap().finish_apply(&dest, &result);
        result
    })
    .await
    .map_err(|_| {
        internal(
            "la importación terminó de forma inesperada; abre el destino en Jugar para \
             comprobar qué se guardó",
        )
    })?
}

/// Abre en Jugar el destino de la última importación guardada, lo vuelve a leer y lo recuerda.
#[tauri::command]
fn import_open_in_play(
    wizard: State<'_, Wizard>,
    library: State<'_, Library>,
    prefs: State<'_, Prefs>,
) -> Result<Option<LibraryChoice>, ViewError> {
    let Some(dest) = wizard.0.lock().unwrap().imported_dest().map(PathBuf::from) else {
        return Ok(None);
    };
    *library.0.lock().unwrap() = Some(dest.clone());
    let library = open_library(&dest)?;
    let remember_error = remember(&prefs, &library);
    Ok(Some(LibraryChoice {
        library,
        remember_error,
    }))
}

/// Comandos y estado de la app (también lo usan las pruebas con el runtime simulado). La ruta de
/// las preferencias (`Prefs`) la pone `main` o cada prueba: así las pruebas nunca tocan la
/// carpeta de configuración real.
fn builder<R: Runtime>(base: tauri::Builder<R>) -> tauri::Builder<R> {
    base.manage(Library::default())
        .manage(Wizard::default())
        .manage(Play::default())
        .invoke_handler(tauri::generate_handler![
            startup_library,
            choose_library_folder,
            reload_library,
            profile_create,
            profile_update,
            import_reset,
            import_cancel,
            import_choose_source,
            import_choose_dest,
            import_prepare,
            import_apply,
            import_open_in_play,
            play_start,
            play_cancel,
            play_status
        ])
}

/// Configuración y permisos de la app. `generate_context!` se expande una sola vez en todo el
/// binario: en macOS incrusta `Info.plist` como símbolo y dos expansiones chocan al enlazar las
/// pruebas.
fn context<R: Runtime>() -> tauri::Context<R> {
    tauri::generate_context!()
}

fn main() {
    builder(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let prefs = Prefs::in_config_dir(app);
            app.manage(prefs);
            Ok(())
        })
        .run(context())
        .expect("error al iniciar KeroLauncher Next");
}

#[cfg(test)]
mod tests;
