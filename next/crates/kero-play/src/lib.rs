//! Jugar desde KeroLauncher Next.
//!
//! - [`play_block`]: si un perfil se puede lanzar ya y, si no, por qué. En esta entrega solo los
//!   perfiles **Vanilla creados en Next**, con su partida en `<datos>/instances/<id>`. Los
//!   importados del WPF y los de Fabric, Forge, NeoForge o Quilt quedan bloqueados.
//! - [`PlaySession`]: instala (descarga y comprueba) y arranca el juego en un hilo, y deja el
//!   estado listo para que la interfaz lo consulte. Una sola partida o instalación a la vez.
//!
//! Escribe solo dentro de la carpeta de datos de Next: `minecraft/` (archivos compartidos por
//! los perfiles de Next) e `instances/<id>/` (la partida). No modifica `state.json`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Igual que `kero_profiles::INSTANCES_DIR`.
const INSTANCES_DIR: &str = "instances";
use kero_minecraft::{
    build_launch, install, validate_player_name, Cancel, Fetcher, GameExit, GameProcess,
    LaunchOptions, LaunchSpec, Layout, McError, McErrorCode, Platform, Progress,
};
use kero_storage::{load, StoreFile, StoredLoader, StoredProfile};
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
    /// Importado del WPF: su carpeta de juego es la del launcher antiguo.
    Imported,
    /// Carpeta de juego fuera de `<datos>/instances/<id>`.
    ExternalFolder,
    /// Fabric, Forge, NeoForge, Quilt o un loader desconocido.
    Loader,
}

/// `None` si el perfil se puede jugar desde Next en esta entrega.
pub fn play_block(data_folder: &Path, p: &StoredProfile) -> Option<PlayBlock> {
    let block = |code, message: &str| {
        Some(PlayBlock {
            code,
            message: message.to_owned(),
        })
    };
    if p.origin.is_some() {
        return block(
            PlayBlockCode::Imported,
            "Perfil importado del launcher antiguo: por ahora se juega desde ese launcher. \
             Next no lanza ni modifica su carpeta.",
        );
    }
    match &p.loader {
        StoredLoader::Vanilla => {}
        StoredLoader::Fabric
        | StoredLoader::Forge
        | StoredLoader::NeoForge
        | StoredLoader::Quilt => {
            return block(
                PlayBlockCode::Loader,
                "Next todavía no instala este loader. Por ahora solo se puede jugar Vanilla.",
            )
        }
        StoredLoader::Unknown(_) => {
            return block(
                PlayBlockCode::Loader,
                "Loader desconocido: edita el perfil y elige Vanilla.",
            )
        }
    }
    if p.game_dir.external || !is_own_instance(data_folder, p) {
        return block(
            PlayBlockCode::ExternalFolder,
            "La carpeta de juego no es la de Next para este perfil, así que no se usa.",
        );
    }
    None
}

/// La carpeta guardada es exactamente `<datos>/instances/<id>` y el ID es simple.
fn is_own_instance(data_folder: &Path, p: &StoredProfile) -> bool {
    let plain = !p.id.is_empty()
        && p.id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if !plain {
        return false;
    }
    let stored = PathBuf::from(&p.game_dir.path);
    let mut bases = vec![data_folder.to_path_buf()];
    if let Ok(c) = kero_storage::canonical(data_folder) {
        bases.push(c);
    }
    bases
        .iter()
        .any(|b| stored == b.join(INSTANCES_DIR).join(&p.id))
}

/// Nombre offline guardado en los ajustes de Next (importado del WPF o por defecto). No se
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
        /// Lo que se descargó antes de abrir (0 si ya estaba todo).
        downloaded_files: usize,
        java_version: String,
    },
    #[serde(rename_all = "camelCase")]
    Exited {
        profile_id: String,
        exit: GameExit,
        log_file: String,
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
        matches!(self, Self::Preparing { .. } | Self::Running { .. })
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
}

/// Sesión de Jugar de una ventana.
#[derive(Default)]
pub struct PlaySession {
    status: Arc<Mutex<PlayStatus>>,
    cancel: Mutex<Option<Cancel>>,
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

    /// Pide cancelar la instalación en curso. Con el juego ya abierto no hace nada: Next no
    /// cierra Minecraft (podría perder la partida); se cierra desde el propio juego.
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
        player_name: &str,
        config: PlayConfig,
    ) -> Result<PlayStatus, McError> {
        let player = validate_player_name(player_name)?;
        let loaded = load(data_folder).map_err(|e| {
            McError::new(
                McErrorCode::Io,
                format!("No se pudieron leer los datos de Next: {e}"),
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

        let status = self.status.clone();
        let job = Job {
            layout: Layout::new(data_folder),
            game_dir: PathBuf::from(&profile.game_dir.path),
            profile,
            player,
            cancel,
            config,
        };
        std::thread::spawn(move || job.run(&status));
        Ok(first)
    }
}

struct Job {
    layout: Layout,
    game_dir: PathBuf,
    profile: StoredProfile,
    player: String,
    cancel: Cancel,
    config: PlayConfig,
}

impl Job {
    fn run(self, status: &Mutex<PlayStatus>) {
        let id = self.profile.id.clone();
        let end = match self.prepare_and_launch(status) {
            Ok(exit) => PlayStatus::Exited {
                profile_id: id,
                exit,
                log_file: kero_minecraft::process::output_log(&self.game_dir)
                    .display()
                    .to_string(),
            },
            Err(e) if e.code == McErrorCode::Cancelled => PlayStatus::Cancelled { profile_id: id },
            Err(error) => PlayStatus::Failed {
                profile_id: id,
                error,
            },
        };
        *status.lock().unwrap() = end;
    }

    fn prepare_and_launch(&self, status: &Mutex<PlayStatus>) -> Result<GameExit, McError> {
        let on_progress = |p: &Progress| {
            if let PlayStatus::Preparing { progress, .. } = &mut *status.lock().unwrap() {
                *progress = Some(p.clone());
            }
        };
        let installed = install(
            &self.layout,
            &self.profile.minecraft_version,
            self.config.platform,
            self.config.fetcher.as_ref(),
            &self.cancel,
            &on_progress,
        )?;
        // Última oportunidad de cancelar: después el juego ya se abre.
        self.cancel.check()?;
        let spec = build_launch(
            &self.layout,
            &installed,
            self.config.platform,
            &LaunchOptions {
                player_name: self.player.clone(),
                memory_mb: self.profile.memory_mb,
                game_dir: self.game_dir.clone(),
            },
        )?;
        let process = (self.config.spawn)(&spec)?;
        *status.lock().unwrap() = PlayStatus::Running {
            profile_id: self.profile.id.clone(),
            pid: process.pid(),
            player_name: self.player.clone(),
            downloaded_files: installed.downloaded_files,
            java_version: installed.java_version.clone(),
        };
        Ok(process.wait())
    }
}
