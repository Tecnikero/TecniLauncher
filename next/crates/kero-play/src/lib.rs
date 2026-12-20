//! Jugar desde KeroLauncher Next.
//!
//! - [`play_block`]: si un perfil se puede lanzar ya y, si no, por qué. En esta entrega solo
//!   perfiles **Vanilla**, **Fabric**, **Quilt**, **Forge** y **NeoForge**.
//! - [`PlaySession`]: instala (descarga y comprueba) y arranca el juego en un hilo, y deja el
//!   estado listo para que la interfaz lo consulte. Una sola partida o instalación a la vez.
//!
//! Trabaja sobre la carpeta `.TecniLauncher` del WPF (D3 revisada): instala en `Global/` (la raíz
//! de Minecraft compartida), juega en la `RutaCarpeta` del perfil y, al jugar, guarda en
//! `Data/perfiles.json` (`SegundosJugados`) y `Data/config.json` (`UltimoPerfil`) con el bloqueo,
//! el temporal y el `.bak` de `kero_legacy::store`.
//!
//! ## Arranque confirmado, tiempo de juego y cierres inesperados
//!
//! - **Arranque confirmado = la ventana de Minecraft se abrió.** Se sabe porque el juego escribe
//!   [`kero_minecraft::WINDOW_OPENED_MARK`] (`Backend library: …`) en su salida justo después de
//!   crear la ventana. En ese momento se guarda el perfil como «último jugado», aunque luego se
//!   cierre a los pocos segundos. No se usa un plazo fijo: un PC lento puede tardar mucho en
//!   abrir la ventana y un juego puede abrirse y cerrarse enseguida.
//! - **Fallo de arranque:** Java no arranca, o el proceso termina sin haber escrito la marca
//!   (error al cargar, falta memoria…). No cambia el último jugado ni suma tiempo.
//! - **Límite conocido:** si Java se cuelga antes de abrir la ventana y nunca termina, no hay
//!   arranque hasta que se cierre (y entonces cuenta como fallo). Si una versión futura dejara de
//!   escribir la marca, sus partidas no se registrarían (nunca se registra de más).
//! - **Tiempo de juego:** desde que se abre la ventana hasta que el proceso termina, con un reloj
//!   monotónico (no le afectan cambios de hora). No incluye descargas, comprobaciones ni el
//!   arranque de Java. Incluye la pantalla de carga del juego. Se redondea hacia abajo a
//!   segundos.
//! - **El juego se cierra con error tras arrancar** (crash a mitad de partida): cuenta como
//!   jugado; se suma el tiempo hasta el cierre y se muestran las últimas líneas.
//! - **Next se cierra o se cuelga con el juego abierto:** el último jugado ya quedó guardado al
//!   confirmar el arranque; el tiempo de esa partida se pierde (nunca se cuenta de más). El juego
//!   sigue abierto.
//! - **No se puede guardar** (otro proceso bloquea `perfiles.json`, disco lleno…): se reintenta y,
//!   si no se consigue, la partida sigue y la interfaz avisa de que no se guardó.
//! - Si el perfil se borra mientras se juega, su tiempo no se guarda en ningún otro.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub mod cache;
pub mod game_options;

use kero_legacy::store::{commit_wpf, load_wpf, DATA_DIR, GLOBAL_DIR, INSTANCES_DIR};
use kero_minecraft::catalog::CatalogLoader;
use kero_minecraft::loader::install_loader;
use kero_minecraft::{
    build_launch, install, validate_player_name, Cancel, Fetcher, GameExit, GameProcess,
    GameWindow, LaunchOptions, LaunchSpec, Layout, McError, McErrorCode, OnlineAccount, Platform,
    Progress,
};
use kero_storage::{LastPlayed, StoreError, StoreFile, StoreLock, StoredLoader, StoredProfile};
use serde::Serialize;

/// Por qué un perfil no se puede jugar todavía.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayBlock {
    pub code: PlayBlockCode,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayBlockCode {
    /// La carpeta de juego guardada no es una ruta absoluta de este sistema.
    ExternalFolder,
    /// Fabric, Forge, NeoForge, Quilt o un loader desconocido.
    Loader,
}

/// `None` si el perfil se puede jugar desde Next en esta entrega (Vanilla, en su `RutaCarpeta`).
pub fn play_block(_data_folder: &Path, p: &StoredProfile) -> Option<PlayBlock> {
    let block = |code, message: &str| {
        Some(PlayBlock {
            code,
            message: message.to_owned(),
        })
    };
    match &p.loader {
        StoredLoader::Vanilla => {}
        StoredLoader::Fabric
        | StoredLoader::Quilt
        | StoredLoader::Forge
        | StoredLoader::NeoForge => {
            if p.loader_version
                .as_deref()
                .map_or(true, |v| v.trim().is_empty())
            {
                return block(
                    PlayBlockCode::Loader,
                    "El perfil no indica la versión del loader.",
                );
            }
        }
        StoredLoader::Unknown(_) => return block(PlayBlockCode::Loader, "Loader desconocido."),
    }
    if !PathBuf::from(&p.game_dir.path).is_absolute() {
        return block(
            PlayBlockCode::ExternalFolder,
            "La carpeta de juego guardada no es una ruta válida en este equipo.",
        );
    }
    None
}

/// Nombre offline guardado en los ajustes de Next (`UltimoNombreOffline` del WPF). No se
/// valida aquí: la interfaz lo propone y el usuario puede cambiarlo antes de jugar.
pub fn saved_offline_name(state: &StoreFile) -> Option<String> {
    state
        .settings
        .as_ref()
        .map(|s| s.offline_name.trim().to_owned())
        .filter(|n| !n.is_empty())
}

/// Estado de Jugar que consulta la interfaz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum PlayStatus {
    Idle,
    #[serde(rename_all = "camelCase")]
    Preparing {
        profile_id: String,
        version: String,
        progress: Option<Progress>,
        cancelling: bool,
    },
    #[serde(rename_all = "camelCase")]
    Running {
        profile_id: String,
        pid: u32,
        player_name: String,
        /// `msa` (Microsoft) o `mojang` (TecniStudio); `None` = offline.
        account_type: Option<String>,
        /// Lo que se descargó antes de abrir (0 si ya estaba todo).
        downloaded_files: usize,
        java_version: String,
        /// `true` cuando el arranque se confirmó (ver el módulo).
        started: bool,
        /// Error al guardar el último jugado, si lo hubo.
        record_error: Option<String>,
        /// No se pudieron preparar las skins de la cuenta: se juega sin ellas.
        skins_error: Option<String>,
        /// TecniStudio no dio el pase de juego: se juega, pero no se puede entrar a mundos.
        no_pass: bool,
    },
    #[serde(rename_all = "camelCase")]
    Exited {
        profile_id: String,
        exit: GameExit,
        log_file: String,
        /// `false`: el juego terminó antes de confirmar el arranque (fallo de arranque).
        started: bool,
        /// Segundos sumados al perfil (0 si no arrancó).
        seconds_played: u64,
        /// Error al guardar el último jugado o el tiempo, si lo hubo.
        record_error: Option<String>,
        /// `true`: lo cerró el jugador con «Cerrar Minecraft» desde Next.
        stopped: bool,
    },
    #[serde(rename_all = "camelCase")]
    Failed {
        profile_id: String,
        error: McError,
    },
    #[serde(rename_all = "camelCase")]
    Cancelled {
        profile_id: String,
    },
}

impl PlayStatus {
    pub fn is_busy(&self) -> bool {
        self.busy_profile().is_some()
    }

    /// Perfil que se está preparando o jugando.
    pub fn busy_profile(&self) -> Option<&str> {
        match self {
            Self::Preparing { profile_id, .. } | Self::Running { profile_id, .. } => {
                Some(profile_id)
            }
            _ => None,
        }
    }
}

/// Cómo se inicia el proceso del juego. En la app es [`GameProcess::spawn`]; las pruebas lo
/// sustituyen para no necesitar Java real.
pub type Spawner = fn(&LaunchSpec) -> Result<GameProcess, McError>;

#[derive(Clone)]
pub struct PlayConfig {
    pub fetcher: Arc<dyn Fetcher>,
    pub platform: Platform,
    pub spawn: Spawner,
    /// Entrar directo a un servidor al abrir (`host:puerto`), p. ej. el túnel P2P de un amigo.
    pub join: Option<String>,
}

/// Argumentos para entrar directo a un servidor. 1.20+ usa `--quickPlayMultiplayer`; las
/// versiones anteriores, `--server`/`--port`. Minecraft ignora las opciones que no conoce, así
/// que se pasan las dos. `None` si la dirección no es `host:puerto` válido.
pub fn join_args(address: &str) -> Option<Vec<String>> {
    let (host, port) = address.rsplit_once(':')?;
    let port: u16 = port.parse().ok().filter(|p| *p > 0)?;
    let host_ok = !host.is_empty()
        && !host.starts_with(['-', '.'])
        && host.len() <= 253
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b));
    if !host_ok {
        return None;
    }
    Some(vec![
        "--quickPlayMultiplayer".into(),
        format!("{host}:{port}"),
        "--server".into(),
        host.into(),
        "--port".into(),
        port.to_string(),
    ])
}

/// Sesión de Jugar de una ventana.
#[derive(Default)]
pub struct PlaySession {
    status: Arc<Mutex<PlayStatus>>,
    cancel: Mutex<Option<Cancel>>,
    /// Carpeta del juego de la última partida (para la consola de depuración).
    last_game_dir: Mutex<Option<PathBuf>>,
}

impl Default for PlayStatus {
    fn default() -> Self {
        Self::Idle
    }
}

impl PlaySession {
    pub fn status(&self) -> PlayStatus {
        self.status.lock().unwrap().clone()
    }

    /// Registro de salida (`logs/…`) de la partida en marcha o de la última.
    pub fn log_file(&self) -> Option<PathBuf> {
        self.last_game_dir
            .lock()
            .unwrap()
            .as_deref()
            .map(kero_minecraft::process::output_log)
    }

    /// Cierra Minecraft si está abierto (lo pide el jugador con «Cerrar Minecraft»).
    pub fn stop(&self) -> PlayStatus {
        let st = self.status.lock().unwrap();
        if matches!(*st, PlayStatus::Running { .. }) {
            if let Some(c) = self.cancel.lock().unwrap().as_ref() {
                c.cancel();
            }
        }
        st.clone()
    }

    /// Pide cancelar la instalación en curso. Con el juego ya abierto no hace nada (para eso
    /// está [`Self::stop`]).
    pub fn cancel(&self) -> PlayStatus {
        let mut st = self.status.lock().unwrap();
        if let PlayStatus::Preparing { cancelling, .. } = &mut *st {
            *cancelling = true;
            if let Some(c) = self.cancel.lock().unwrap().as_ref() {
                c.cancel();
            }
        }
        st.clone()
    }

    /// Comprueba todo lo que se puede comprobar sin red y empieza a instalar y lanzar en un hilo.
    /// Devuelve el estado inicial (`Preparing`).
    pub fn start(
        &self,
        data_folder: &Path,
        profile_id: &str,
        account: Option<OnlineAccount>,
        config: PlayConfig,
    ) -> Result<PlayStatus, McError> {
        let loaded = load_wpf(data_folder).map_err(|e| {
            McError::new(
                McErrorCode::Io,
                format!("No se pudieron leer los perfiles: {e}"),
            )
        })?;
        let profile = loaded
            .state
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .ok_or_else(|| McError::new(McErrorCode::ProfileNotFound, "El perfil ya no existe."))?;
        if let Some(b) = play_block(data_folder, &profile) {
            return Err(McError::new(McErrorCode::NotPlayable, b.message));
        }
        let player = resolve_player(&loaded.state, &account)?;
        self.begin(data_folder, profile, player, account, config, true, None)
    }

    /// Juega un perfil fijo que no está en `perfiles.json` (KeroClient): no guarda último jugado
    /// ni tiempo. `prepare` corre en el hilo antes de instalar Minecraft (p. ej. el paquete de mods).
    pub fn start_fixed(
        &self,
        data_folder: &Path,
        run: FixedRun,
        account: Option<OnlineAccount>,
        config: PlayConfig,
    ) -> Result<PlayStatus, McError> {
        let state = load_wpf(data_folder).map(|l| l.state).map_err(|e| {
            McError::new(
                McErrorCode::Io,
                format!("No se pudieron leer los datos: {e}"),
            )
        })?;
        let player = resolve_player(&state, &account)?;
        let profile = StoredProfile {
            id: run.id,
            name: run.name,
            minecraft_version: run.minecraft_version,
            loader: run.loader,
            loader_version: run.loader_version,
            game_dir: kero_storage::StoredGameDir {
                path: run.game_dir.display().to_string(),
                external: false,
            },
            memory_mb: run.memory_mb,
            performance_mode: true,
            seconds_played: 0,
            icon: kero_storage::StoredIcon::Default,
            origin: None,
        };
        self.begin(
            data_folder,
            profile,
            player,
            account,
            config,
            false,
            Some(run.prepare),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn begin(
        &self,
        data_folder: &Path,
        profile: StoredProfile,
        player: String,
        account: Option<OnlineAccount>,
        config: PlayConfig,
        record: bool,
        prepare: Option<Prepare>,
    ) -> Result<PlayStatus, McError> {
        let mut st = self.status.lock().unwrap();
        if st.is_busy() {
            return Err(McError::new(
                McErrorCode::Busy,
                "Ya hay una instalación o una partida en marcha.",
            ));
        }
        let cancel = Cancel::new();
        *self.cancel.lock().unwrap() = Some(cancel.clone());
        *st = PlayStatus::Preparing {
            profile_id: profile.id.clone(),
            version: profile.minecraft_version.clone(),
            progress: None,
            cancelling: false,
        };
        let first = st.clone();
        drop(st);

        *self.last_game_dir.lock().unwrap() = Some(PathBuf::from(&profile.game_dir.path));
        let status = self.status.clone();
        let job = Job {
            folder: data_folder.to_path_buf(),
            // Raíz de Minecraft compartida del WPF.
            layout: Layout::at(&data_folder.join(GLOBAL_DIR)),
            game_dir: PathBuf::from(&profile.game_dir.path),
            profile,
            player,
            account,
            cancel,
            config,
            record,
            prepare: Mutex::new(prepare),
        };
        std::thread::spawn(move || job.run(&status));
        Ok(first)
    }
}

struct Job {
    folder: PathBuf,
    layout: Layout,
    game_dir: PathBuf,
    profile: StoredProfile,
    player: String,
    account: Option<OnlineAccount>,
    cancel: Cancel,
    config: PlayConfig,
    /// Guardar último jugado y tiempo en `perfiles.json` (no en KeroClient).
    record: bool,
    prepare: Mutex<Option<Prepare>>,
}

/// Paso previo de un perfil fijo (corre en el hilo de la partida).
pub type Prepare = Box<dyn FnOnce(&Cancel, &dyn Fn(&Progress)) -> Result<(), McError> + Send>;

/// Perfil fijo para [`PlaySession::start_fixed`].
pub struct FixedRun {
    /// Id que verá la interfaz en el estado (p. ej. `keroclient:<id>`).
    pub id: String,
    pub name: String,
    pub minecraft_version: String,
    pub loader: StoredLoader,
    pub loader_version: Option<String>,
    pub memory_mb: Option<u32>,
    pub game_dir: PathBuf,
    pub prepare: Prepare,
}

/// Resolución y pantalla completa de Ajustes (`config.json`). Sin ajustes, `None`.
fn game_window(folder: &Path) -> Option<GameWindow> {
    let s = load_wpf(folder).ok()?.state.settings?;
    Some(GameWindow {
        width: s.game_width,
        height: s.game_height,
        fullscreen: s.fullscreen,
    })
}

/// Con cuenta, su nombre; si no, el nombre offline guardado en Ajustes › Cuenta.
fn resolve_player(state: &StoreFile, account: &Option<OnlineAccount>) -> Result<String, McError> {
    match account {
        Some(a) => Ok(a.name.clone()),
        None => saved_offline_name(state)
            .ok_or(())
            .and_then(|n| validate_player_name(&n).map_err(|_| ()))
            .map_err(|_| {
                McError::new(
                    McErrorCode::InvalidPlayerName,
                    "Elige un nombre de jugador offline válido en Ajustes › Cuenta.",
                )
            }),
    }
}

/// Final de una partida que llegó a abrir el proceso.
struct Played {
    exit: GameExit,
    started: bool,
    seconds: u64,
    record_error: Option<String>,
    stopped: bool,
}

impl Job {
    fn run(self, status: &Mutex<PlayStatus>) {
        let id = self.profile.id.clone();
        // Un fallo interno no puede dejar el estado en «Preparando» para siempre.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.prepare_and_launch(status)
        }))
        .unwrap_or_else(|_| {
            Err(McError::new(
                McErrorCode::Io,
                "La partida terminó por un error interno de Next.",
            ))
        });
        let end = match result {
            Ok(p) => PlayStatus::Exited {
                profile_id: id,
                exit: p.exit,
                log_file: kero_minecraft::process::output_log(&self.game_dir)
                    .display()
                    .to_string(),
                started: p.started,
                seconds_played: if p.started { p.seconds } else { 0 },
                record_error: p.record_error,
                stopped: p.stopped,
            },
            Err(e) if e.code == McErrorCode::Cancelled => PlayStatus::Cancelled { profile_id: id },
            Err(error) => PlayStatus::Failed {
                profile_id: id,
                error,
            },
        };
        *status.lock().unwrap() = end;
    }

    fn prepare_and_launch(&self, status: &Mutex<PlayStatus>) -> Result<Played, McError> {
        let on_progress = |p: &Progress| {
            if let PlayStatus::Preparing { progress, .. } = &mut *status.lock().unwrap() {
                *progress = Some(p.clone());
            }
        };
        if let Some(prepare) = self.prepare.lock().unwrap().take() {
            prepare(&self.cancel, &on_progress)?;
            self.cancel.check()?;
        }
        let loader = match self.profile.loader {
            StoredLoader::Fabric => Some(CatalogLoader::Fabric),
            StoredLoader::Quilt => Some(CatalogLoader::Quilt),
            StoredLoader::Forge => Some(CatalogLoader::Forge),
            StoredLoader::NeoForge => Some(CatalogLoader::Neoforge),
            _ => None,
        };
        let installed = match (loader, self.profile.loader_version.as_deref()) {
            (Some(l), Some(lv)) => install_loader(
                &self.layout,
                &self.profile.minecraft_version,
                l,
                lv.trim(),
                self.config.platform,
                self.config.fetcher.as_ref(),
                &self.cancel,
                &on_progress,
            )?,
            _ => install(
                &self.layout,
                &self.profile.minecraft_version,
                self.config.platform,
                self.config.fetcher.as_ref(),
                &self.cancel,
                &on_progress,
            )?,
        };
        // Skins y capa de TecniStudio. Sin ellas se puede jugar igual.
        let api = self.account.as_ref().and_then(|a| a.skins_api.as_deref());
        let (agent, skins_error) = match api.map(|api| {
            kero_minecraft::authlib::agent_args(
                &self.layout,
                api,
                self.config.fetcher.as_ref(),
                &self.cancel,
            )
        }) {
            None => (Vec::new(), None),
            Some(Ok(args)) => (args, None),
            Some(Err(e)) if e.code == McErrorCode::Cancelled => return Err(e),
            Some(Err(e)) => (Vec::new(), Some(e.message)),
        };
        kero_minecraft::prepare_named_assets(
            &self.layout,
            &installed.version,
            &self.game_dir,
            &self.cancel,
        )?;
        // Última oportunidad de cancelar: después el juego ya se abre.
        self.cancel.check()?;
        let spec = build_launch(
            &self.layout,
            &installed,
            self.config.platform,
            &LaunchOptions {
                player_name: self.player.clone(),
                account: self.account.clone(),
                memory_mb: self.profile.memory_mb,
                game_dir: self.game_dir.clone(),
                window: game_window(&self.folder),
            },
        )?;
        let mut spec = spec;
        spec.args.splice(0..0, agent);
        if let Some(args) = self.config.join.as_deref().and_then(join_args) {
            spec.args.extend(args);
        }
        let mut process = (self.config.spawn)(&spec)?;
        *status.lock().unwrap() = PlayStatus::Running {
            profile_id: self.profile.id.clone(),
            pid: process.pid(),
            player_name: self.player.clone(),
            account_type: self.account.as_ref().map(|a| a.user_type.clone()),
            downloaded_files: installed.downloaded_files,
            java_version: installed.java_version.clone(),
            started: false,
            record_error: None,
            skins_error,
            no_pass: self.account.as_ref().is_some_and(|a| {
                a.skins_api.is_some() && a.access_token == kero_minecraft::NO_GAME_PASS
            }),
        };

        let mut started = false;
        let mut record_error = None;
        let mut stopped = false;
        let exit = loop {
            if !stopped && self.cancel.is_cancelled() {
                stopped = true;
                process.kill();
            }
            let exit = process.try_exit();
            if !started && process.window_opened_at().is_some() {
                started = true;
                let id = self.profile.id.clone();
                let at_unix = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                record_error = update_store(&self.folder, |s| {
                    if !self.record {
                        return false;
                    }
                    if !s.profiles.iter().any(|p| p.id == id) {
                        return false;
                    }
                    s.last_played = Some(LastPlayed {
                        profile_id: id.clone(),
                        at_unix,
                    });
                    true
                })
                .err();
                if let PlayStatus::Running {
                    started: st,
                    record_error: re,
                    ..
                } = &mut *status.lock().unwrap()
                {
                    *st = true;
                    *re = record_error.clone();
                }
            }
            if let Some(exit) = exit {
                break exit;
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let seconds = process
            .window_opened_at()
            .map_or(0, |t| t.elapsed().as_secs());
        if self.record && started && seconds > 0 {
            let id = self.profile.id.clone();
            if let Err(e) = update_store(&self.folder, |s| {
                match s.profiles.iter_mut().find(|p| p.id == id) {
                    Some(p) => {
                        p.seconds_played = p.seconds_played.saturating_add(seconds);
                        true
                    }
                    None => false,
                }
            }) {
                record_error = Some(e);
            }
        }
        Ok(Played {
            exit,
            started,
            seconds,
            record_error,
            stopped,
        })
    }
}

/// Aplica `change` a los datos del WPF con el bloqueo, el temporal y el `.bak` de
/// `kero_legacy::store`.
/// Si otra operación está guardando o el archivo cambió, vuelve a leer y reintenta. `change`
/// devuelve `false` si no hay nada que guardar.
pub fn update_store(
    folder: &Path,
    mut change: impl FnMut(&mut StoreFile) -> bool,
) -> Result<(), String> {
    let mut last = String::new();
    for attempt in 0..20u64 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(50 * attempt.min(10)));
        }
        let lock = match StoreLock::acquire(&folder.join(DATA_DIR)) {
            Ok(l) => l,
            Err(e @ StoreError::Locked { .. }) => {
                last = e.to_string();
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        let base = load_wpf(folder).map_err(|e| e.to_string())?;
        let mut state = base.state.clone();
        if !change(&mut state) {
            return Ok(());
        }
        let result = commit_wpf(&base, &state);
        drop(lock);
        match result {
            Ok(_) => return Ok(()),
            Err(e @ StoreError::Changed) => last = e.to_string(),
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(format!(
        "no se pudo guardar después de varios intentos: {last}"
    ))
}
