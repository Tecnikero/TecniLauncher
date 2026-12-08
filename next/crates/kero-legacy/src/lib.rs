//! Lectura de los datos del launcher WPF (`%APPDATA%\.TecniLauncher`) para importarlos en Next.
//!
//! **Este crate nunca escribe** en la carpeta de origen: solo abre archivos para leer.
//! Devuelve una vista previa ([`ImportPreview`]) con lo que se importaría, avisos y omitidos.
//! Confirmar la importación (asignar IDs y guardar) es trabajo de otra capa.
//!
//! Reglas: `docs/architecture/kero-next-foundation.md` §5.
//! - Lo que no se entiende se omite o se marca con un aviso; nunca se corrige en silencio.
//! - Sesiones, secretos, analítica, logs y cachés no se leen.

mod config;
mod fingerprint;
mod paths;
mod profiles;
mod read;
pub mod report;
pub mod store;
pub mod wpf;

use std::fmt;
use std::path::{Path, PathBuf};

use kero_core::{ProfileDraft, Settings};

pub use fingerprint::{source_fingerprint, SOURCE_FILES};
pub use paths::{check_game_dir, classify_for_host, path_style, PathCheck, PathStyle};
pub use read::MAX_FILE_BYTES;

/// Nombre de la carpeta raíz del launcher WPF dentro de `%APPDATA%`.
pub const LEGACY_DIR_NAME: &str = ".TecniLauncher";

/// Un perfil leído del WPF, pendiente de importar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedProfile {
    /// Clave del WPF (el nombre del perfil). Sirve para que repetir la importación no duplique.
    pub legacy_key: String,
    pub draft: ProfileDraft,
    /// Estado de la carpeta de juego en este equipo, según las reglas de [`check_game_dir`].
    pub game_dir_check: PathCheck,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportPreview {
    pub root: PathBuf,
    pub profiles: Vec<ImportedProfile>,
    /// `None` si no había `config.json` o no se pudo leer.
    pub settings: Option<Settings>,
    /// `legacy_key` del último perfil usado, si existe entre los importados.
    pub last_profile: Option<String>,
    pub warnings: Vec<Warning>,
    pub skipped: Vec<Skipped>,
}

impl ImportPreview {
    /// `true` si se pudo leer algo útil: al menos un perfil o el archivo de configuración.
    pub fn has_valid_data(&self) -> bool {
        !self.profiles.is_empty() || self.settings.is_some()
    }
}

/// Algo que se importa, pero con un valor dudoso o sustituido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    ProfilesFileMissing,
    ProfilesFileUnreadable {
        reason: String,
    },
    /// `perfiles.json` no se pudo leer y se usó la copia `perfiles.json.bak` que deja el WPF.
    ProfilesReadFromBackup {
        reason: String,
    },
    ConfigFileMissing,
    ConfigFileUnreadable {
        reason: String,
    },
    ConfigFieldIgnored {
        field: String,
        reason: String,
    },
    UnknownLanguage {
        value: String,
    },
    LastProfileNotFound {
        name: String,
    },
    MissingVersion {
        profile: String,
    },
    UnknownLoader {
        profile: String,
        value: String,
    },
    InvalidMemory {
        profile: String,
        value: i64,
    },
    NegativePlayTime {
        profile: String,
        value: i64,
    },
    UnknownIcon {
        profile: String,
        value: String,
    },
    GameDirMissingFromFile {
        profile: String,
        assumed: PathBuf,
    },
    /// La carpeta de juego no se puede usar tal cual en este equipo (ver [`PathCheck`]).
    GameDirNotUsable {
        profile: String,
        path: PathBuf,
        check: PathCheck,
    },
}

/// Algo que no se importa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// Posición en `perfiles.json` (desde 0).
    pub index: usize,
    pub name: Option<String>,
    pub reason: SkipReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    NotAnObject,
    MissingName,
    DuplicateName,
    InvalidFields { detail: String },
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ProfilesFileMissing => write!(f, "no existe Data/perfiles.json"),
            Self::ProfilesFileUnreadable { reason } => write!(f, "Data/perfiles.json no se pudo leer: {reason}"),
            Self::ProfilesReadFromBackup { reason } => write!(
                f,
                "Data/perfiles.json no se pudo leer ({reason}); se usó la copia Data/perfiles.json.bak"
            ),
            Self::ConfigFileMissing => write!(f, "no existe Data/config.json; se usarán los ajustes por defecto"),
            Self::ConfigFileUnreadable { reason } => {
                write!(f, "Data/config.json no se pudo leer: {reason}; se usarán los ajustes por defecto")
            }
            Self::ConfigFieldIgnored { field, reason } => {
                write!(f, "ajuste «{field}» ignorado ({reason}); se usa el valor por defecto")
            }
            Self::UnknownLanguage { value } => write!(f, "idioma «{value}» no admitido; se usa el idioma por defecto"),
            Self::LastProfileNotFound { name } => {
                write!(f, "el último perfil usado («{name}») no está entre los perfiles importados")
            }
            Self::MissingVersion { profile } => write!(f, "perfil «{profile}»: no tiene versión de Minecraft"),
            Self::UnknownLoader { profile, value } if value.is_empty() => {
                write!(f, "perfil «{profile}»: no tiene loader")
            }
            Self::UnknownLoader { profile, value } => write!(f, "perfil «{profile}»: loader desconocido «{value}»"),
            Self::InvalidMemory { profile, value } => {
                write!(f, "perfil «{profile}»: memoria RAM no válida ({value} MB); se usará la de por defecto")
            }
            Self::NegativePlayTime { profile, value } => {
                write!(f, "perfil «{profile}»: tiempo jugado negativo ({value} s); se pone a 0")
            }
            Self::UnknownIcon { profile, value } => {
                write!(f, "perfil «{profile}»: icono «{value}» no reconocido; se usa el de por defecto")
            }
            Self::GameDirMissingFromFile { profile, assumed } => write!(
                f,
                "perfil «{profile}»: no indica carpeta; se supone {}",
                assumed.display()
            ),
            Self::GameDirNotUsable {
                profile,
                path,
                check,
            } => write!(f, "perfil «{profile}»: carpeta {}: {check}", path.display()),
        }
    }
}

impl fmt::Display for SkipReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAnObject => write!(f, "la entrada no es un perfil (no es un objeto JSON)"),
            Self::MissingName => write!(f, "no tiene nombre"),
            Self::DuplicateName => write!(f, "nombre repetido; se conserva el primero"),
            Self::InvalidFields { detail } => write!(f, "campos con tipo incorrecto: {detail}"),
        }
    }
}

#[derive(Debug)]
pub enum LegacyError {
    /// No existe la carpeta raíz o no tiene `Data/`.
    NotFound(PathBuf),
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

impl fmt::Display for LegacyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(p) => write!(
                f,
                "no se encontraron datos del launcher anterior en {}",
                p.display()
            ),
            Self::Io { path, source } => write!(f, "no se pudo leer {}: {source}", path.display()),
        }
    }
}

impl std::error::Error for LegacyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::NotFound(_) => None,
        }
    }
}

/// Lee la carpeta raíz del WPF (la que contiene `Data/`, `Global/`, `Instances/`).
///
/// Solo falla si la carpeta no existe o no se puede listar. Archivos ausentes o dañados
/// no son un error: quedan como avisos en la vista previa.
pub fn read_legacy(root: &Path) -> Result<ImportPreview, LegacyError> {
    let data = root.join("Data");
    match std::fs::metadata(&data) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => return Err(LegacyError::NotFound(root.to_path_buf())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(LegacyError::NotFound(root.to_path_buf()))
        }
        Err(source) => return Err(LegacyError::Io { path: data, source }),
    }

    let mut warnings = Vec::new();
    let mut skipped = Vec::new();

    let profiles = profiles::read_profiles(root, &data, &mut warnings, &mut skipped);
    let (settings, last_profile_name) = match config::read_config(&data, &mut warnings) {
        Some((s, last)) => (Some(s), last),
        None => (None, None),
    };

    let last_profile = match last_profile_name {
        Some(name) if profiles.iter().any(|p| p.legacy_key == name) => Some(name),
        Some(name) => {
            warnings.push(Warning::LastProfileNotFound { name });
            None
        }
        None => None,
    };

    Ok(ImportPreview {
        root: root.to_path_buf(),
        profiles,
        settings,
        last_profile,
        warnings,
        skipped,
    })
}
