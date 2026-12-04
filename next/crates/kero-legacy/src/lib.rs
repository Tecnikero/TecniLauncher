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
mod profiles;
mod read;

use std::fmt;
use std::path::{Path, PathBuf};

use kero_core::{ProfileDraft, Settings};

pub use read::MAX_FILE_BYTES;

/// Nombre de la carpeta raíz del launcher WPF dentro de `%APPDATA%`.
pub const LEGACY_DIR_NAME: &str = ".TecniLauncher";

/// Un perfil leído del WPF, pendiente de importar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedProfile {
    /// Clave del WPF (el nombre del perfil). Sirve para que repetir la importación no duplique.
    pub legacy_key: String,
    pub draft: ProfileDraft,
    /// La carpeta de juego existía al leer.
    pub game_dir_exists: bool,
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

/// Algo que se importa, pero con un valor dudoso o sustituido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    ProfilesFileMissing,
    ProfilesFileUnreadable { reason: String },
    /// `perfiles.json` no se pudo leer y se usó la copia `perfiles.json.bak` que deja el WPF.
    ProfilesReadFromBackup { reason: String },
    ConfigFileMissing,
    ConfigFileUnreadable { reason: String },
    ConfigFieldIgnored { field: String, reason: String },
    UnknownLanguage { value: String },
    LastProfileNotFound { name: String },
    MissingVersion { profile: String },
    UnknownLoader { profile: String, value: String },
    InvalidMemory { profile: String, value: i64 },
    NegativePlayTime { profile: String, value: i64 },
    UnknownIcon { profile: String, value: String },
    GameDirMissingFromFile { profile: String, assumed: PathBuf },
    GameDirNotFound { profile: String, path: PathBuf },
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

#[derive(Debug)]
pub enum LegacyError {
    /// No existe la carpeta raíz o no tiene `Data/`.
    NotFound(PathBuf),
    Io { path: PathBuf, source: std::io::Error },
}

impl fmt::Display for LegacyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(p) => write!(f, "no se encontraron datos del launcher anterior en {}", p.display()),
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

    Ok(ImportPreview { root: root.to_path_buf(), profiles, settings, last_profile, warnings, skipped })
}
