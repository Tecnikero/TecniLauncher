//! Almacenamiento propio de KeroLauncher Next.
//!
//! Todo el estado vive en **un único archivo** (`state.json`) con versión de esquema explícita.
//! Guardar consiste en escribir un archivo temporal completo, validarlo y sustituir `state.json`
//! con un solo renombrado: ese renombrado es el único punto de confirmación. Antes de sustituir
//! se guarda una copia del estado anterior en `backups/`.
//!
//! Este crate no sabe nada del launcher WPF. Ver `next/docs/storage-and-import.md`.

mod destination;
mod fileid;
mod format;
mod lock;
mod store;

use std::fmt;
use std::path::PathBuf;

pub use destination::{canonical, validate_destination};
pub use format::{
    ImportRecord, LastPlayed, ProfileOrigin, SettingsOrigin, StoreFile, StoredGameDir, StoredIcon,
    StoredLoader, StoredProfile, StoredSettings, OLDEST_READABLE_SCHEMA, ORIGIN_LEGACY_WPF,
    SCHEMA_VERSION,
};
pub use lock::{FileLock, StoreLock};
pub use store::{commit, load, CommitOptions, CommitReport, FailPoint, LoadedStore};

/// Archivo con todo el estado.
pub const STATE_FILE: &str = "state.json";
/// Archivo de bloqueo mientras se guarda.
pub const LOCK_FILE: &str = "kero-store.lock";
/// Carpeta con las copias del estado anterior a cada guardado.
pub const BACKUP_DIR: &str = "backups";
/// Prefijo de los temporales de guardado (`state.json.tmp-<pid>-<nanos>`).
pub const TEMP_PREFIX: &str = "state.json.tmp-";

#[derive(Debug)]
pub enum StoreError {
    /// `state.json` existe pero no se puede interpretar. No se modifica.
    Corrupt {
        path: PathBuf,
        reason: String,
        backups: Vec<PathBuf>,
    },
    /// `state.json` es de una versión más nueva de Next. No se modifica.
    NewerSchema {
        path: PathBuf,
        found: u64,
        supported: u32,
    },
    /// El destino no es válido (coincide con el origen, está dentro, es un archivo…).
    ForbiddenDestination { path: PathBuf, reason: String },
    /// Otra operación tiene el destino bloqueado.
    Locked { path: PathBuf, owner: String },
    /// El estado cambió desde que se preparó el plan.
    Changed,
    /// Un archivo del almacén es un enlace simbólico o un punto de reanálisis.
    UnexpectedLink { path: PathBuf },
    /// El archivo temporal no coincide con lo que se quería guardar.
    VerifyFailed { path: PathBuf },
    /// Fallo provocado por una prueba ([`FailPoint`]).
    Injected(FailPoint),
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

impl StoreError {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Corrupt { path, reason, backups } => {
                write!(f, "{} no se puede leer ({reason}); no se ha modificado", path.display())?;
                if let Some(last) = backups.last() {
                    write!(f, ". Copia más reciente: {}", last.display())?;
                }
                Ok(())
            }
            Self::NewerSchema { path, found, supported } => write!(
                f,
                "{} usa el esquema {found}, más nuevo que el admitido ({supported}); no se ha modificado",
                path.display()
            ),
            Self::ForbiddenDestination { path, reason } => {
                write!(f, "destino no permitido {}: {reason}", path.display())
            }
            Self::Locked { path, owner } => write!(
                f,
                "el destino está bloqueado por otra operación ({}: {owner}). No borres el bloqueo \
                 sin comprobar antes que ese proceso ya no existe (ver «Recuperación» en \
                 next/docs/storage-and-import.md)",
                path.display()
            ),
            Self::Changed => write!(f, "el destino cambió desde que se preparó el plan"),
            Self::UnexpectedLink { path } => {
                write!(f, "{} es un enlace; por seguridad no se escribe", path.display())
            }
            Self::VerifyFailed { path } => {
                write!(f, "la verificación del temporal {} falló", path.display())
            }
            Self::Injected(p) => write!(f, "fallo de prueba en {p:?}"),
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
