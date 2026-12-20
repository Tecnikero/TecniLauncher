//! Ajustes › Launcher: opciones del juego y de complementos guardadas en `Data/config.json`
//! (mismas claves que el WPF), «Ocultar el launcher al jugar» (preferencias de Next) y limpiar
//! caché.

use std::path::PathBuf;

use kero_core::Settings;
use kero_minecraft::{McError, McErrorCode};
use kero_play::cache::{cache_size, clear_cache, CacheSummary};
use kero_play::game_options::{self, GameOptions};
use kero_storage::StoredSettings;
use serde::{Deserialize, Serialize};
use tauri::{Manager, Runtime, State};

use crate::{Library, Play, Prefs};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OptionsView {
    pub show_snapshots: bool,
    pub game_width: u32,
    pub game_height: u32,
    pub fullscreen: bool,
    /// `modrinth` o `curseforge`.
    pub preferred_source: String,
    pub prefer_latest_version: bool,
    pub hide_on_play: bool,
    pub discord_rpc: bool,
    /// Consola de depuración: el juego se ve en vivo en Consola y el launcher no se oculta.
    pub debug_console: bool,
    /// `es-ES`, `en-US` o `pt-BR` (`IdiomaActual` del WPF).
    pub language: String,
    /// RAM para perfiles nuevos, en MB (preferencias de Next).
    pub default_memory_mb: u32,
    /// Recibir versiones beta de Next (preferencias de Next).
    #[serde(default)]
    pub beta_updates: bool,
}

fn folder(library: &Library) -> Result<PathBuf, McError> {
    library.0.lock().unwrap().clone().ok_or_else(|| {
        McError::new(
            McErrorCode::NotPlayable,
            "Elige primero la carpeta .TecniLauncher en Jugar.",
        )
    })
}

fn io(e: impl std::fmt::Display) -> McError {
    McError::new(McErrorCode::Io, e.to_string())
}

fn defaults() -> StoredSettings {
    StoredSettings::from_settings(&Settings::default(), None)
}

fn hide_on_play(prefs: &Prefs) -> bool {
    prefs
        .0
        .as_deref()
        .and_then(|f| kero_prefs::load(f).ok().flatten())
        .is_some_and(|p| p.hide_on_play)
}

fn beta_updates(prefs: &Prefs) -> bool {
    prefs
        .0
        .as_deref()
        .and_then(|f| kero_prefs::load(f).ok().flatten())
        .is_some_and(|p| p.beta_updates)
}

/// RAM predeterminada para perfiles nuevos (4 GB si no se eligió, como el WPF).
pub fn default_memory(prefs: &Prefs) -> u32 {
    prefs
        .0
        .as_deref()
        .and_then(|f| kero_prefs::load(f).ok().flatten())
        .and_then(|p| p.default_memory_mb)
        .unwrap_or(kero_legacy::store::DEFAULT_MEMORY_MB)
}

/// Opciones de Minecraft para perfiles nuevos (Ajustes › Minecraft). Vacío si no se eligió ninguna.
pub fn game_options(prefs: &Prefs) -> GameOptions {
    prefs
        .0
        .as_deref()
        .and_then(|f| kero_prefs::load(f).ok().flatten())
        .map(|p| p.game_options)
        .unwrap_or_default()
        .into_iter()
        .filter(|(k, v)| game_options::valid(k, v))
        .collect()
}

#[tauri::command]
pub fn game_options_get(prefs: State<'_, Prefs>) -> GameOptions {
    game_options(&prefs)
}

/// Guarda el conjunto entero: lo que no viene queda como lo trae Minecraft.
#[tauri::command]
pub fn game_options_set(
    prefs: State<'_, Prefs>,
    options: GameOptions,
) -> Result<GameOptions, McError> {
    if options.iter().any(|(k, v)| !game_options::valid(k, v)) {
        return Err(McError::new(McErrorCode::NotPlayable, "Opción no válida."));
    }
    let file = prefs.0.as_deref().ok_or_else(|| {
        io("el sistema no indica una carpeta de configuración para la app")
    })?;
    kero_prefs::remember_game_options(file, options).map_err(io)?;
    Ok(game_options(&prefs))
}

/// Opciones que tiene ahora un perfil, para copiarlas a Ajustes. Solo lee.
#[tauri::command]
pub fn game_options_from_profile(
    library: State<'_, Library>,
    id: String,
) -> Result<GameOptions, McError> {
    let store = kero_legacy::store::load_wpf(&folder(&library)?).map_err(io)?;
    let profile = store.state.profiles.iter().find(|p| p.id == id).ok_or_else(|| {
        McError::new(McErrorCode::ProfileNotFound, "El perfil ya no existe.")
    })?;
    // Una ruta vacía o relativa leería el `options.txt` de la carpeta de trabajo.
    let dir = std::path::Path::new(&profile.game_dir.path);
    let found = if dir.is_absolute() {
        game_options::read(dir)
            .map_err(|e| McError::io("No se pudieron leer las opciones del perfil", &e))?
    } else {
        None
    };
    found
        .filter(|o| !o.is_empty())
        .ok_or_else(|| {
            McError::new(
                McErrorCode::NotPlayable,
                "Ese perfil aún no tiene opciones guardadas. Ábrelo una vez, cambia algo y ciérralo.",
            )
        })
}

/// «Aplicar mis opciones» a un perfil que ya existe. Guarda antes una copia de su `options.txt`
/// (`options.txt.copia-kero`). Devuelve cuántas cambiaron.
#[tauri::command]
pub fn game_options_apply(
    library: State<'_, Library>,
    prefs: State<'_, Prefs>,
    play: State<'_, Play>,
    id: String,
) -> Result<usize, McError> {
    // Minecraft reescribe options.txt al cerrarse: con el juego abierto se perdería el cambio.
    if matches!(
        play.0.status(),
        kero_play::PlayStatus::Running { .. } | kero_play::PlayStatus::Preparing { .. }
    ) {
        return Err(McError::new(
            McErrorCode::NotPlayable,
            "Cierra el juego antes de aplicar las opciones.",
        ));
    }
    let store = kero_legacy::store::load_wpf(&folder(&library)?).map_err(io)?;
    let profile = store.state.profiles.iter().find(|p| p.id == id).ok_or_else(|| {
        McError::new(McErrorCode::ProfileNotFound, "El perfil ya no existe.")
    })?;
    if !game_options::supported(&profile.minecraft_version) {
        return Err(McError::new(
            McErrorCode::NotPlayable,
            "Solo se pueden aplicar a perfiles de Minecraft 1.21 o más nuevo.",
        ));
    }
    let dir = std::path::Path::new(&profile.game_dir.path);
    if !dir.is_absolute() || !dir.is_dir() {
        return Err(McError::new(
            McErrorCode::NotPlayable,
            "La carpeta de este perfil no existe en este equipo.",
        ));
    }
    game_options::apply(dir, &profile.minecraft_version, &game_options(&prefs))
        .map_err(|e| McError::io("No se pudieron guardar las opciones del perfil", &e))
}

fn view(folder: &std::path::Path, prefs: &Prefs) -> Result<OptionsView, McError> {
    let s = kero_legacy::store::load_wpf(folder)
        .map_err(io)?
        .state
        .settings
        .unwrap_or_else(defaults);
    Ok(OptionsView {
        show_snapshots: s.show_snapshots,
        game_width: s.game_width,
        game_height: s.game_height,
        fullscreen: s.fullscreen,
        preferred_source: s.preferred_source,
        prefer_latest_version: s.prefer_latest_version,
        hide_on_play: hide_on_play(prefs),
        discord_rpc: s.discord_rpc,
        debug_console: s.debug_console,
        language: s.language,
        default_memory_mb: default_memory(prefs),
        beta_updates: beta_updates(prefs),
    })
}

#[tauri::command]
pub fn options_get(
    library: State<'_, Library>,
    prefs: State<'_, Prefs>,
) -> Result<OptionsView, McError> {
    view(&folder(&library)?, &prefs)
}

/// Guarda las opciones. Solo se escriben en `config.json` las que cambiaron.
#[tauri::command]
pub fn options_set(
    library: State<'_, Library>,
    prefs: State<'_, Prefs>,
    options: OptionsView,
) -> Result<OptionsView, McError> {
    let folder = folder(&library)?;
    for (v, what) in [(options.game_width, "ancho"), (options.game_height, "alto")] {
        if !(1..=16384).contains(&v) {
            return Err(McError::new(
                McErrorCode::NotPlayable,
                format!("El {what} de la ventana debe estar entre 1 y 16384."),
            ));
        }
    }
    if !["es-ES", "en-US", "pt-BR"].contains(&options.language.as_str()) {
        return Err(McError::new(McErrorCode::NotPlayable, "Idioma no válido."));
    }
    if !["modrinth", "curseforge"].contains(&options.preferred_source.as_str()) {
        return Err(McError::new(McErrorCode::NotPlayable, "Fuente no válida."));
    }
    kero_play::update_store(&folder, |state| {
        let mut s = state.settings.clone().unwrap_or_else(defaults);
        s.show_snapshots = options.show_snapshots;
        s.game_width = options.game_width;
        s.game_height = options.game_height;
        s.fullscreen = options.fullscreen;
        s.preferred_source = options.preferred_source.clone();
        s.prefer_latest_version = options.prefer_latest_version;
        s.discord_rpc = options.discord_rpc;
        s.debug_console = options.debug_console;
        s.language = options.language.clone();
        let changed = state.settings.as_ref() != Some(&s);
        state.settings = Some(s);
        changed
    })
    .map_err(io)?;
    if !(512..=65536).contains(&options.default_memory_mb) {
        return Err(McError::new(McErrorCode::NotPlayable, "RAM no válida."));
    }
    if let Some(file) = prefs.0.as_deref() {
        if default_memory(&prefs) != options.default_memory_mb {
            kero_prefs::remember_default_memory(file, options.default_memory_mb).map_err(io)?;
        }
        if hide_on_play(&prefs) != options.hide_on_play {
            kero_prefs::remember_hide_on_play(file, options.hide_on_play).map_err(io)?;
        }
        if beta_updates(&prefs) != options.beta_updates {
            kero_prefs::remember_beta_updates(file, options.beta_updates).map_err(io)?;
        }
    }
    view(&folder, &prefs)
}

fn game_dirs(folder: &std::path::Path) -> Vec<PathBuf> {
    kero_legacy::store::load_wpf(folder)
        .map(|s| {
            s.state
                .profiles
                .iter()
                .map(|p| PathBuf::from(&p.game_dir.path))
                .filter(|p| p.is_absolute())
                .collect()
        })
        .unwrap_or_default()
}

#[tauri::command]
pub async fn options_cache_size(library: State<'_, Library>) -> Result<CacheSummary, McError> {
    let folder = folder(&library)?;
    tauri::async_runtime::spawn_blocking(move || cache_size(&folder, &game_dirs(&folder)))
        .await
        .map_err(io)
}

/// Borra la caché. No se hace con una partida, instalación o modpack en marcha.
#[tauri::command]
pub async fn options_clear_cache<R: Runtime>(app: tauri::AppHandle<R>) -> Result<u64, McError> {
    let folder = folder(&app.state::<Library>())?;
    crate::not_busy(&app)?;
    tauri::async_runtime::spawn_blocking(move || clear_cache(&folder, &game_dirs(&folder)))
        .await
        .map_err(io)
}

/// Qué hace la ventana del launcher al abrirse el juego.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OnPlay {
    Hide,
    Minimize,
    Stay,
}

/// «Ocultar el launcher al jugar» manda siempre. Si no, se minimiza, salvo con la consola de
/// depuración activa: entonces se queda a la vista, como en el WPF.
fn on_play(hide: bool, console: bool) -> OnPlay {
    match (hide, console) {
        (true, _) => OnPlay::Hide,
        (false, true) => OnPlay::Stay,
        (false, false) => OnPlay::Minimize,
    }
}

/// Oculta o minimiza la ventana mientras se juega y la devuelve al terminar. Lo hace el hilo de
/// fondo y no la interfaz: así funciona desde cualquier sección (Jugar, KeroClient o Amigos).
#[derive(Default)]
struct PlayWindow {
    /// Ya se decidió para la partida en marcha.
    handled: bool,
    /// Se ocultó o minimizó: hay que devolverla.
    away: bool,
}

impl PlayWindow {
    /// `Some(acción)` una vez por partida, al abrirse el juego.
    fn opened(&mut self, started: bool, hide: bool, console: bool) -> Option<OnPlay> {
        if !started || self.handled {
            return None;
        }
        self.handled = true;
        let what = on_play(hide, console);
        self.away = what != OnPlay::Stay;
        Some(what)
    }

    /// `true` si al terminar la partida hay que volver a mostrar la ventana.
    fn closed(&mut self, busy: bool) -> bool {
        if busy {
            return false;
        }
        self.handled = false;
        std::mem::take(&mut self.away)
    }

    fn update<R: Runtime>(
        &mut self,
        app: &tauri::AppHandle<R>,
        status: &kero_play::PlayStatus,
        console: bool,
        language: &str,
    ) {
        let Some(window) = app.get_webview_window("main") else {
            return;
        };
        let started = matches!(status, kero_play::PlayStatus::Running { started: true, .. });
        let hide = started && hide_on_play(&app.state::<Prefs>());
        let _ = match self.opened(started, hide, console) {
            Some(OnPlay::Hide) => {
                crate::tray::set_visible(app, true, language);
                window.hide()
            }
            Some(OnPlay::Minimize) => window.minimize(),
            _ => Ok(()),
        };
        if self.closed(status.is_busy()) {
            crate::tray::set_visible(app, false, language);
            crate::tray::show_main(app);
        }
    }
}

/// Hilo de fondo: cada segundo mira Ajustes y la partida. Actualiza Discord («Jugando a…») y
/// anota en las estadísticas (si el usuario las activó) el inicio, arranque o fallo de partidas.
pub fn start_background<R: Runtime>(app: tauri::AppHandle<R>) {
    let rpc = kero_discord::DiscordRpc::start();
    let version = app.package_info().version.to_string();
    if let Some(a) = app.state::<crate::stats::Stats>().0.clone() {
        std::thread::spawn(move || a.start());
    }
    std::thread::spawn(move || {
        let mut last = String::new();
        let mut play_window = PlayWindow::default();
        loop {
            let folder = app.state::<Library>().0.lock().unwrap().clone();
            let store = folder
                .as_deref()
                .and_then(|f| kero_legacy::store::load_wpf(f).ok());
            // Sin carpeta o sin config.json, el valor por defecto del WPF: activado.
            let enabled = store
                .as_ref()
                .and_then(|s| s.state.settings.as_ref())
                .map_or(true, |s| s.discord_rpc);
            rpc.set_enabled(enabled);
            let status = app.state::<Play>().0.status();
            let console = store
                .as_ref()
                .and_then(|s| s.state.settings.as_ref())
                .is_some_and(|s| s.debug_console);
            let language = store
                .as_ref()
                .and_then(|s| s.state.settings.as_ref())
                .map_or("", |s| s.language.as_str());
            play_window.update(&app, &status, console, language);
            // (nombre, versión, loader) de lo que se juega.
            let what = |id: &str| -> Option<(String, String, String)> {
                if let Some(cid) = id.strip_prefix("keroclient:") {
                    let clients = app.state::<crate::clients::Clients>();
                    let list = clients.0.lock().unwrap();
                    let c = list.iter().find(|c| c.id == cid)?;
                    Some((
                        c.name.clone(),
                        c.minecraft_version.clone(),
                        c.loader.clone(),
                    ))
                } else {
                    let p = store.as_ref()?.state.profiles.iter().find(|p| p.id == id)?;
                    let loader = serde_json::to_value(&p.loader)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_owned))
                        .unwrap_or_default();
                    Some((p.name.clone(), p.minecraft_version.clone(), loader))
                }
            };
            let stats = app.state::<crate::stats::Stats>().0.clone();
            let key = match &status {
                kero_play::PlayStatus::Preparing { profile_id, .. } => format!("prep:{profile_id}"),
                kero_play::PlayStatus::Running {
                    profile_id,
                    started,
                    ..
                } => {
                    format!("run:{profile_id}:{started}")
                }
                kero_play::PlayStatus::Failed { profile_id, .. } => format!("fail:{profile_id}"),
                _ => "idle".to_owned(),
            };
            if key != last {
                if let Some(a) = &stats {
                    match &status {
                        kero_play::PlayStatus::Preparing {
                            profile_id,
                            version,
                            ..
                        } => {
                            let loader = what(profile_id).map(|w| w.2).unwrap_or_default();
                            a.game_launch_requested(version, &loader);
                        }
                        kero_play::PlayStatus::Running { started: true, .. } => {
                            a.game_process_started()
                        }
                        kero_play::PlayStatus::Failed { error, .. } => {
                            a.game_launch_failed(crate::stats::error_category(error.code))
                        }
                        _ => {}
                    }
                }
                last = key;
            }
            let presence = match &status {
                kero_play::PlayStatus::Running { profile_id, .. } => {
                    what(profile_id).map(|(name, mc, _)| {
                        if profile_id.starts_with("keroclient:") {
                            (format!("Jugando a {name}"), "KeroClient Oficial".to_owned())
                        } else {
                            (format!("Jugando a {name}"), format!("Versión {mc}"))
                        }
                    })
                }
                _ => None,
            };
            let (details, state) = presence
                .unwrap_or_else(|| ("En el Menú Principal".to_owned(), format!("v{version}")));
            rpc.set(kero_discord::Presence { details, state });
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    });
}

/// Trozo nuevo del registro del juego para la consola de depuración.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleChunk {
    /// Ruta del registro (vacía si aún no se jugó en esta apertura).
    pub file: String,
    pub text: String,
    /// Posición para la próxima lectura.
    pub next: u64,
    /// El archivo empezó de nuevo (otra partida): la interfaz borra lo anterior.
    pub reset: bool,
    pub running: bool,
}

/// Lee el registro del juego desde `offset` (como mucho 256 KB por llamada).
#[tauri::command]
pub fn console_read(
    play: State<'_, Play>,
    file: String,
    offset: u64,
) -> Result<ConsoleChunk, McError> {
    use std::io::{Read, Seek, SeekFrom};
    const MAX: u64 = 256 * 1024;
    let running = play.0.status().is_busy();
    let Some(path) = play.0.log_file() else {
        return Ok(ConsoleChunk {
            file: String::new(),
            text: String::new(),
            next: 0,
            reset: false,
            running,
        });
    };
    let shown = path.display().to_string();
    let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let reset = shown != file || offset > len;
    let mut start = if reset { 0 } else { offset };
    // Al abrir la consola con un registro grande, solo el final.
    if reset && len > MAX {
        start = len - MAX;
    }
    let mut text = String::new();
    if len > start {
        let mut f = std::fs::File::open(&path).map_err(io)?;
        f.seek(SeekFrom::Start(start)).map_err(io)?;
        let mut buf = Vec::new();
        f.take(MAX).read_to_end(&mut buf).map_err(io)?;
        start += buf.len() as u64;
        text = String::from_utf8_lossy(&buf).into_owned();
    }
    Ok(ConsoleChunk {
        file: shown,
        text,
        next: start,
        reset,
        running,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ocultar_manda_sobre_la_consola() {
        assert_eq!(on_play(true, true), OnPlay::Hide);
        assert_eq!(on_play(true, false), OnPlay::Hide);
        assert_eq!(on_play(false, false), OnPlay::Minimize);
        assert_eq!(on_play(false, true), OnPlay::Stay);
    }

    #[test]
    fn la_ventana_se_va_una_vez_y_vuelve_al_terminar() {
        let mut w = PlayWindow::default();
        assert_eq!(w.opened(false, true, false), None, "descargando");
        assert!(!w.closed(true));
        assert_eq!(w.opened(true, true, false), Some(OnPlay::Hide));
        // Si el usuario la vuelve a abrir durante la partida, no se le quita otra vez.
        assert_eq!(w.opened(true, true, false), None);
        assert!(!w.closed(true));
        assert!(w.closed(false), "terminó: se muestra");
        assert!(!w.closed(false), "solo una vez");
        // Segunda partida, con la consola y sin ocultar: no se toca la ventana.
        assert_eq!(w.opened(true, false, true), Some(OnPlay::Stay));
        assert!(!w.closed(false));
    }

    #[test]
    fn la_opcion_se_guarda_en_disco() {
        let dir = std::env::temp_dir().join(format!("kero-hide-{}", std::process::id()));
        let file = dir.join(kero_prefs::FILE_NAME);
        let prefs = Prefs(Some(file.clone()));
        assert!(!hide_on_play(&prefs));
        kero_prefs::remember_hide_on_play(&file, true).unwrap();
        kero_prefs::remember_default_memory(&file, 6144).unwrap();
        assert!(hide_on_play(&prefs), "otra preferencia no la borra");
        let chosen: GameOptions = [
            ("guiScale".to_owned(), "3".to_owned()),
            ("mala".to_owned(), "1".to_owned()),
        ]
        .into();
        kero_prefs::remember_game_options(&file, chosen).unwrap();
        assert_eq!(game_options(&prefs).len(), 1, "lo que no se conoce no se usa");
        assert_eq!(default_memory(&prefs), 6144);
        kero_prefs::remember_hide_on_play(&file, false).unwrap();
        assert!(!hide_on_play(&prefs));
        std::fs::remove_dir_all(&dir).ok();
    }
}
