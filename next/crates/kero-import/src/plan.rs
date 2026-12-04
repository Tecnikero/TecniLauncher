//! Planificación: lee el origen (solo lectura), lee el destino (solo lectura) y decide.
//!
//! **Identidad de un perfil importado** = (tipo de origen, `source_id`, `legacy_key`):
//! - `source_id`: ruta canónica de la carpeta antigua (enlaces resueltos).
//! - `legacy_key`: nombre exacto del perfil en el WPF (el WPF no tiene otro identificador).
//!
//! El ID de Next se deriva de esa identidad con un UUID v3: es estable entre ejecuciones y no
//! depende del nombre que el perfil tenga después en Next. Al planificar se busca en el destino
//! el perfil cuyo `origin` coincide con esa identidad; el nombre visible nunca basta.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use kero_core::{name_uuid_v3, ProfileDraft, Settings};
use kero_legacy::{path_style, read_legacy, source_fingerprint, PathCheck, Skipped, Warning};
use kero_storage::{
    canonical, load, validate_destination, LoadedStore, StoredProfile, StoredSettings,
    ORIGIN_LEGACY_WPF,
};

use crate::{md5_hex, ImportError};

/// Espacio de nombres (UUID v3) de los perfiles importados del WPF. No cambiar nunca:
/// cambiarlo cambiaría los ID de todos los perfiles importados.
const LEGACY_NAMESPACE: [u8; 16] = [
    0x6b, 0x65, 0x72, 0x6f, 0x2d, 0x6c, 0x65, 0x67, 0x61, 0x63, 0x79, 0x2d, 0x77, 0x70, 0x66, 0x31,
];

/// ID estable en Next de un perfil del WPF.
pub fn legacy_profile_id(source_id: &str, legacy_key: &str) -> String {
    let name = format!("{ORIGIN_LEGACY_WPF}\0{source_id}\0{legacy_key}");
    name_uuid_v3(&LEGACY_NAMESPACE, name.as_bytes())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileSelection {
    None,
    All,
    /// IDs mostrados en la vista previa.
    Ids(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub profiles: ProfileSelection,
    /// Importar los ajustes compatibles.
    pub settings: bool,
}

/// Situación de un perfil del origen respecto al destino.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidateStatus {
    /// No existe en el destino: se puede crear.
    New,
    /// Ya se importó con los mismos valores. No se toca (aunque se haya editado en Next).
    AlreadyImported,
    Conflict(Conflict),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conflict {
    /// Ya se importó, pero el perfil cambió en el origen después. No se sobrescribe.
    SourceChangedSinceImport,
    /// Otro perfil del destino (o de esta misma importación) usa ese nombre.
    NameInUse {
        other_id: String,
        other_name: String,
    },
    /// Otro perfil del destino apunta a la misma carpeta (¿perfil renombrado en el WPF?).
    GameDirInUse {
        other_id: String,
        other_name: String,
    },
    /// El ID derivado ya existe en el destino con otro origen.
    IdInUse,
    /// La ruta de la carpeta no es texto válido y no se puede guardar sin perder datos.
    PathNotUtf8,
}

/// Cómo queda la ruta de juego en este equipo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathGroup {
    Usable,
    Incompatible,
    PendingCheck,
}

impl PathGroup {
    pub fn of(check: PathCheck) -> Self {
        match check {
            PathCheck::Exists => Self::Usable,
            PathCheck::Incompatible(_) | PathCheck::Relative => Self::Incompatible,
            PathCheck::Missing | PathCheck::NotChecked => Self::PendingCheck,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// ID estable que se usará en Next (y para seleccionarlo).
    pub id: String,
    pub legacy_key: String,
    pub draft: ProfileDraft,
    pub path_check: PathCheck,
    pub selected: bool,
    pub status: CandidateStatus,
    /// Huella de los valores importables.
    pub values_hash: String,
}

impl Candidate {
    /// Se creará al aplicar el plan.
    pub fn will_create(&self) -> bool {
        self.selected && self.status == CandidateStatus::New
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsConflict {
    /// El destino ya tiene ajustes que no vienen de este origen, o que se cambiaron.
    AlreadyPresent,
    /// Ya se importaron de este origen, pero el origen cambió después.
    SourceChangedSinceImport,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsPlan {
    NotSelected,
    /// El origen no tiene `config.json` legible.
    NotAvailable,
    Apply {
        settings: Settings,
        values_hash: String,
    },
    AlreadyImported,
    Conflict(SettingsConflict),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportPlan {
    /// Ruta canónica del origen.
    pub source_root: PathBuf,
    pub source_id: String,
    pub source_fingerprint: String,
    /// Destino resuelto (absoluto, enlaces resueltos).
    pub dest: PathBuf,
    pub dest_fingerprint: String,
    pub dest_revision: u64,
    pub dest_has_state: bool,
    /// Rutas en las que nunca se escribe (origen y carpetas de juego existentes).
    pub forbidden: Vec<PathBuf>,
    pub candidates: Vec<Candidate>,
    pub settings: SettingsPlan,
    pub warnings: Vec<Warning>,
    pub skipped: Vec<Skipped>,
    /// Código del plan: cambia si cambia el origen, el destino, la selección o cualquier decisión.
    pub code: String,
}

impl ImportPlan {
    pub fn has_changes(&self) -> bool {
        self.candidates.iter().any(Candidate::will_create)
            || matches!(self.settings, SettingsPlan::Apply { .. })
    }
}

/// Prepara un plan. **No escribe nada** ni en el origen ni en el destino.
pub fn plan(source: &Path, dest: &Path, selection: &Selection) -> Result<ImportPlan, ImportError> {
    let source_root = match canonical(source) {
        Ok(p) => p,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(ImportError::Legacy(kero_legacy::LegacyError::NotFound(
                source.to_path_buf(),
            )))
        }
        Err(e) => {
            return Err(ImportError::Io {
                path: source.to_path_buf(),
                source: e,
            })
        }
    };
    let source_id = source_root.to_string_lossy().into_owned();

    // Huella antes y después de leer: si difieren, se leyó un estado a medias.
    let io = |e| ImportError::Io {
        path: source_root.clone(),
        source: e,
    };
    let fp_before = source_fingerprint(&source_root).map_err(io)?;
    let preview = read_legacy(&source_root).map_err(ImportError::Legacy)?;
    let fp_after = source_fingerprint(&source_root).map_err(io)?;
    if fp_before != fp_after {
        return Err(ImportError::SourceChangedDuringRead);
    }
    if !preview.has_valid_data() {
        return Err(ImportError::NoValidData);
    }

    let mut forbidden = vec![source_root.clone()];
    forbidden.extend(
        preview
            .profiles
            .iter()
            .filter(|p| p.game_dir_check == PathCheck::Exists)
            .map(|p| p.draft.game_dir.clone()),
    );
    let dest = validate_destination(dest, &forbidden)?;
    let loaded = load(&dest)?;

    let known: HashSet<String> = preview
        .profiles
        .iter()
        .map(|p| legacy_profile_id(&source_id, &p.legacy_key))
        .collect();
    if let ProfileSelection::Ids(ids) = &selection.profiles {
        let unknown: Vec<String> = ids
            .iter()
            .filter(|id| !known.contains(*id))
            .cloned()
            .collect();
        if !unknown.is_empty() {
            return Err(ImportError::UnknownProfiles(unknown));
        }
    }

    let mut planned_names: Vec<(String, String)> = Vec::new(); // (nombre en minúsculas, id)
    let mut candidates = Vec::new();
    for p in &preview.profiles {
        let id = legacy_profile_id(&source_id, &p.legacy_key);
        let selected = match &selection.profiles {
            ProfileSelection::None => false,
            ProfileSelection::All => true,
            ProfileSelection::Ids(ids) => ids.contains(&id),
        };
        let values_hash = profile_values_hash(&p.draft);
        let mut status = match values_hash.as_deref() {
            None => CandidateStatus::Conflict(Conflict::PathNotUtf8),
            Some(hash) => {
                status_against_store(&loaded, &source_id, &id, &p.legacy_key, &p.draft, hash)
            }
        };
        if status == CandidateStatus::New && selected {
            let lower = p.draft.name.to_lowercase();
            if let Some((_, other)) = planned_names.iter().find(|(n, _)| *n == lower) {
                let other_name = preview
                    .profiles
                    .iter()
                    .find(|q| legacy_profile_id(&source_id, &q.legacy_key) == *other)
                    .map(|q| q.draft.name.clone())
                    .unwrap_or_default();
                status = CandidateStatus::Conflict(Conflict::NameInUse {
                    other_id: other.clone(),
                    other_name,
                });
            } else {
                planned_names.push((lower, id.clone()));
            }
        }
        candidates.push(Candidate {
            id,
            legacy_key: p.legacy_key.clone(),
            draft: p.draft.clone(),
            path_check: p.game_dir_check,
            selected,
            status,
            values_hash: values_hash.unwrap_or_default(),
        });
    }

    let settings = plan_settings(
        selection.settings,
        preview.settings.as_ref(),
        &loaded,
        &source_id,
    );

    let mut plan = ImportPlan {
        source_root,
        source_id,
        source_fingerprint: fp_after,
        dest,
        dest_fingerprint: loaded.fingerprint.clone(),
        dest_revision: loaded.state.revision,
        dest_has_state: loaded.existed,
        forbidden,
        candidates,
        settings,
        warnings: preview.warnings,
        skipped: preview.skipped,
        code: String::new(),
    };
    plan.code = plan_code(&plan);
    Ok(plan)
}

fn status_against_store(
    loaded: &LoadedStore,
    source_id: &str,
    id: &str,
    legacy_key: &str,
    draft: &ProfileDraft,
    hash: &str,
) -> CandidateStatus {
    let profiles = &loaded.state.profiles;

    let same_origin = profiles.iter().find(|s| {
        s.origin.as_ref().is_some_and(|o| {
            o.kind == ORIGIN_LEGACY_WPF && o.source_id == source_id && o.legacy_key == legacy_key
        })
    });
    if let Some(existing) = same_origin {
        let imported = existing
            .origin
            .as_ref()
            .map(|o| o.imported_values_hash.as_str());
        return if imported == Some(hash) {
            CandidateStatus::AlreadyImported
        } else {
            CandidateStatus::Conflict(Conflict::SourceChangedSinceImport)
        };
    }
    if profiles.iter().any(|s| s.id == id) {
        return CandidateStatus::Conflict(Conflict::IdInUse);
    }
    let lower = draft.name.to_lowercase();
    if let Some(other) = profiles.iter().find(|s| s.name.to_lowercase() == lower) {
        return CandidateStatus::Conflict(Conflict::NameInUse {
            other_id: other.id.clone(),
            other_name: other.name.clone(),
        });
    }
    let dir = draft.game_dir.to_string_lossy();
    if let Some(other) = profiles
        .iter()
        .find(|s| same_path_text(&s.game_dir.path, &dir))
    {
        return CandidateStatus::Conflict(Conflict::GameDirInUse {
            other_id: other.id.clone(),
            other_name: other.name.clone(),
        });
    }
    CandidateStatus::New
}

/// Compara rutas guardadas como texto. Las de Windows no distinguen mayúsculas ni `\` y `/`.
fn same_path_text(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        let s = s.trim_end_matches(['\\', '/']);
        if path_style(s).is_windows_absolute() {
            s.replace('/', "\\").to_lowercase()
        } else {
            s.to_owned()
        }
    };
    norm(a) == norm(b)
}

fn plan_settings(
    selected: bool,
    source: Option<&Settings>,
    loaded: &LoadedStore,
    source_id: &str,
) -> SettingsPlan {
    if !selected {
        return SettingsPlan::NotSelected;
    }
    let Some(settings) = source else {
        return SettingsPlan::NotAvailable;
    };
    let values_hash = settings_values_hash(settings);
    match &loaded.state.settings {
        None => SettingsPlan::Apply {
            settings: settings.clone(),
            values_hash,
        },
        Some(existing) => match &existing.origin {
            Some(o) if o.kind == ORIGIN_LEGACY_WPF && o.source_id == source_id => {
                if o.imported_values_hash == values_hash {
                    SettingsPlan::AlreadyImported
                } else {
                    SettingsPlan::Conflict(SettingsConflict::SourceChangedSinceImport)
                }
            }
            _ => SettingsPlan::Conflict(SettingsConflict::AlreadyPresent),
        },
    }
}

/// Huella de los valores que se guardarían (sin ID ni origen). `None` si la ruta no es UTF-8.
pub(crate) fn profile_values_hash(d: &ProfileDraft) -> Option<String> {
    let stored = StoredProfile::from_draft(String::new(), d, None)?;
    Some(md5_hex(&serde_json::to_vec(&stored).ok()?))
}

pub(crate) fn settings_values_hash(s: &Settings) -> String {
    let stored = StoredSettings::from_settings(s, None);
    md5_hex(&serde_json::to_vec(&stored).unwrap_or_default())
}

/// Código corto que resume todo el plan. Si cualquier entrada cambia, cambia el código.
fn plan_code(p: &ImportPlan) -> String {
    let mut text = String::new();
    text.push_str("kero-import-plan-v1\n");
    text.push_str(&format!(
        "source:{}\n{}\n",
        p.source_id, p.source_fingerprint
    ));
    text.push_str(&format!(
        "dest:{}\n{}\n{}\n",
        p.dest.to_string_lossy(),
        p.dest_fingerprint,
        p.dest_revision
    ));
    for c in &p.candidates {
        text.push_str(&format!(
            "profile:{}:{}:{:?}:{}\n",
            c.id, c.selected, c.status, c.values_hash
        ));
    }
    text.push_str(&format!("settings:{:?}\n", p.settings));
    md5_hex(text.as_bytes())[..16].to_owned()
}
