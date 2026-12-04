//! Importación de perfiles y ajustes del launcher WPF a un almacén de KeroLauncher Next.
//!
//! Tres capas separadas:
//! - **Lectura** del formato antiguo: `kero-legacy` (solo lectura).
//! - **Planificación**: [`plan`] decide qué se crearía, qué ya está y qué choca. No escribe nada.
//! - **Escritura** del formato nuevo: [`apply`] aplica un plan confirmado con `kero-storage`.
//!
//! Reglas de identidad, duplicados y conflictos: `next/docs/storage-and-import.md`.

mod apply;
mod plan;
pub mod report;

use std::fmt;
use std::path::PathBuf;

use kero_legacy::LegacyError;
use kero_storage::StoreError;

pub use apply::{apply, ApplyOptions, ApplyReport};
pub use plan::{
    legacy_profile_id, plan, Candidate, CandidateStatus, Conflict, ImportPlan, PathGroup,
    ProfileSelection, Selection, SettingsConflict, SettingsPlan,
};

/// Qué parte cambió desde que se preparó el plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaleSide {
    Source,
    Destination,
}

#[derive(Debug)]
pub enum ImportError {
    /// No existe el origen o no tiene `Data/`.
    Legacy(LegacyError),
    /// El origen existe, pero no tiene perfiles ni configuración legibles.
    NoValidData,
    /// Se seleccionaron IDs que no existen en el origen.
    UnknownProfiles(Vec<String>),
    /// El origen cambió mientras se leía. Hay que volver a intentarlo.
    SourceChangedDuringRead,
    /// El origen o el destino cambiaron desde la vista previa: hay que generar un plan nuevo.
    StalePlan(StaleSide),
    /// Error del almacén de Next (destino prohibido, dañado, bloqueado, fallo al guardar…).
    Store(StoreError),
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Legacy(e) => write!(f, "{e}"),
            Self::NoValidData => {
                write!(f, "el origen no contiene perfiles ni configuración legibles")
            }
            Self::UnknownProfiles(ids) => {
                write!(f, "IDs de perfil desconocidos en el origen: {}", ids.join(", "))
            }
            Self::SourceChangedDuringRead => write!(
                f,
                "el origen cambió mientras se leía; cierra el launcher antiguo y vuelve a intentarlo"
            ),
            Self::StalePlan(StaleSide::Source) => write!(
                f,
                "el origen cambió desde la vista previa; genera un plan nuevo"
            ),
            Self::StalePlan(StaleSide::Destination) => write!(
                f,
                "el destino cambió desde la vista previa; genera un plan nuevo"
            ),
            Self::Store(e) => write!(f, "{e}"),
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

impl std::error::Error for ImportError {}

impl From<StoreError> for ImportError {
    fn from(e: StoreError) -> Self {
        match e {
            StoreError::Changed => Self::StalePlan(StaleSide::Destination),
            other => Self::Store(other),
        }
    }
}

pub(crate) fn md5_hex(bytes: &[u8]) -> String {
    use md5::{Digest, Md5};
    Md5::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
