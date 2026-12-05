//! Sesión del asistente de importación de KeroLauncher Next.
//!
//! La interfaz nunca tiene el plan: solo recibe una **vista** y un `token` opaco. El plan autorizado
//! (origen, destino, selección y decisiones del motor) se queda aquí, en Rust:
//!
//! 1. [`ImportWizard::set_source`] y [`ImportWizard::set_dest`] guardan las carpetas elegidas con el
//!    diálogo nativo. Cambiar cualquiera **anula** el plan pendiente.
//! 2. [`ImportWizard::prepare`] calcula el plan con `kero_import::plan` (no escribe nada) y lo
//!    guarda con un token nuevo. Preparar otra vez anula el token anterior.
//! 3. [`ImportWizard::begin_apply`] solo acepta el token vigente, lo consume (un segundo envío no
//!    encuentra plan), vuelve a calcular el plan con las mismas entradas y lo rechaza si el código
//!    cambió: nunca aplica un plan distinto del revisado.
//! 4. [`run_apply`] escribe con `kero_import::apply` (que repite sus comprobaciones con el bloqueo
//!    tomado) y vuelve a leer el destino antes de dar el resultado por bueno.
//!
//! Las reglas de identidad, duplicados y conflictos son las de `kero-import`; aquí no se repiten.
//! No se leen sesiones, tokens, contraseñas ni secretos, y el origen nunca se escribe.

use std::path::{Path, PathBuf};

use kero_import::{
    apply, plan, CandidateStatus, Conflict, ImportError, ImportPlan, ProfileSelection, Selection,
    SettingsConflict, SettingsPlan, StaleSide,
};
use kero_legacy::LegacyError;
use kero_storage::{load, validate_destination, StoreError, BACKUP_DIR, LOCK_FILE, STATE_FILE};
use kero_view::{
    legacy_preview_view, legacy_profile, legacy_settings, library_view, ErrorCode as ViewErrorCode,
    LegacyPreviewView, LegacyProfile, LegacySettings, LegacySkipped, ViewError,
};
use serde::Serialize;

pub use kero_import::ApplyOptions;

// ---------------------------------------------------------------------------------------------
// Errores
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WizardErrorCode {
    /// Falta elegir la carpeta del launcher antiguo.
    NoSource,
    /// Falta elegir la carpeta de datos de Next.
    NoDestination,
    FolderNotFound,
    NotAFolder,
    LegacyDataMissing,
    LegacyNoValidData,
    /// El origen cambió mientras se leía.
    SourceChangedDuringRead,
    UnknownProfiles,
    /// El token no es el del plan vigente (se cambió algo, se canceló o ya se envió).
    PlanExpired,
    /// Origen o destino cambiaron desde la revisión: hay que revisar otra vez.
    PlanStale,
    /// El plan no crea nada.
    NothingToImport,
    /// Ya se está aplicando un plan.
    Busy,
    ForbiddenDestination,
    StoreCorrupt,
    StoreNewerSchema,
    StoreUnexpectedLink,
    /// Otra operación tiene el destino bloqueado.
    Locked,
    /// Falló la escritura; el estado anterior sigue intacto.
    WriteFailed,
    /// El motor dijo que guardó, pero al volver a leer no aparece lo esperado.
    WriteUnverified,
    Io,
}

/// Error que la interfaz puede mostrar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WizardError {
    pub code: WizardErrorCode,
    pub message: String,
    /// Tras un fallo al aplicar: lo que se comprobó del destino después del fallo.
    pub checked_state: Option<String>,
    /// Pasos de recuperación disponibles, en orden.
    pub recovery: Vec<String>,
}

impl WizardError {
    fn new(code: WizardErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            checked_state: None,
            recovery: recovery_for(code),
        }
    }
}

impl From<ViewError> for WizardError {
    fn from(e: ViewError) -> Self {
        let code = match e.code {
            ViewErrorCode::FolderNotFound => WizardErrorCode::FolderNotFound,
            ViewErrorCode::NotAFolder => WizardErrorCode::NotAFolder,
            ViewErrorCode::LegacyDataMissing => WizardErrorCode::LegacyDataMissing,
            ViewErrorCode::LegacyNoValidData => WizardErrorCode::LegacyNoValidData,
            ViewErrorCode::StoreCorrupt => WizardErrorCode::StoreCorrupt,
            ViewErrorCode::StoreNewerSchema => WizardErrorCode::StoreNewerSchema,
            ViewErrorCode::StoreUnexpectedLink => WizardErrorCode::StoreUnexpectedLink,
            // El asistente no lee preferencias; por si acaso, es un error del sistema.
            ViewErrorCode::PrefsUnreadable | ViewErrorCode::Io => WizardErrorCode::Io,
        };
        Self::new(code, e.message)
    }
}

/// Fase en la que ocurrió un error del motor: un fallo de E/S al aplicar es un fallo de escritura.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Prepare,
    Apply,
}

fn import_error(e: ImportError, phase: Phase) -> WizardError {
    use WizardErrorCode as C;
    let message = e.to_string();
    let code = match &e {
        ImportError::Legacy(LegacyError::NotFound(_)) => C::LegacyDataMissing,
        ImportError::Legacy(LegacyError::Io { .. }) => C::Io,
        ImportError::NoValidData => C::LegacyNoValidData,
        ImportError::UnknownProfiles(_) => C::UnknownProfiles,
        ImportError::SourceChangedDuringRead => C::SourceChangedDuringRead,
        ImportError::StalePlan(_) => C::PlanStale,
        ImportError::Store(s) => match s {
            StoreError::ForbiddenDestination { .. } => C::ForbiddenDestination,
            StoreError::Corrupt { .. } => C::StoreCorrupt,
            StoreError::NewerSchema { .. } => C::StoreNewerSchema,
            StoreError::UnexpectedLink { .. } => C::StoreUnexpectedLink,
            StoreError::Locked { .. } => C::Locked,
            StoreError::Changed => C::PlanStale,
            StoreError::VerifyFailed { .. } | StoreError::Injected(_) | StoreError::Io { .. } => {
                if phase == Phase::Apply {
                    C::WriteFailed
                } else {
                    C::Io
                }
            }
        },
        ImportError::Io { .. } => {
            if phase == Phase::Apply {
                C::WriteFailed
            } else {
                C::Io
            }
        }
    };
    let message = match &e {
        ImportError::StalePlan(StaleSide::Source) => {
            "El origen cambió desde la revisión. No se ha guardado nada.".to_owned()
        }
        ImportError::StalePlan(StaleSide::Destination) => {
            "El destino cambió desde la revisión. No se ha guardado nada.".to_owned()
        }
        _ => message,
    };
    WizardError::new(code, message)
}

fn recovery_for(code: WizardErrorCode) -> Vec<String> {
    use WizardErrorCode as C;
    let steps: &[&str] = match code {
        C::PlanExpired | C::PlanStale => &[
            "Vuelve a «Revisión» para preparar un plan nuevo con los datos actuales.",
            "Comprueba de nuevo la lista antes de confirmar.",
        ],
        C::Locked => &[
            "Cierra otras ventanas de KeroLauncher Next y cualquier kero-import en marcha.",
            "Si no hay ninguna, comprueba si kero-store.lock está abandonado antes de borrarlo \
             (next/docs/storage-and-import.md, «¿Bloqueo activo o abandonado?»).",
            "Después, vuelve a revisar el plan.",
        ],
        C::WriteFailed => &[
            "Comprueba el espacio libre y los permisos de la carpeta de destino.",
            "Vuelve a revisar el plan e inténtalo de nuevo.",
        ],
        C::WriteUnverified => &[
            "Abre la carpeta de destino en Jugar y comprueba sus perfiles.",
            "Si falta algo, vuelve a revisar el plan: lo ya importado aparecerá como «ya importado».",
        ],
        C::ForbiddenDestination => &[
            "Elige otra carpeta de destino, fuera de la carpeta del launcher antiguo y de las \
             carpetas de juego.",
        ],
        C::StoreCorrupt => &[
            "No se ha modificado state.json.",
            "Con Next cerrado, copia la copia elegida de backups/ sobre state.json, o elige otra \
             carpeta de destino.",
        ],
        C::StoreNewerSchema => &["Usa una versión de Next más reciente o elige otra carpeta."],
        C::StoreUnexpectedLink => &["Elige una carpeta de destino sin enlaces en state.json."],
        C::SourceChangedDuringRead => &[
            "Cierra el launcher antiguo y vuelve a elegir la carpeta de origen.",
        ],
        C::LegacyDataMissing | C::LegacyNoValidData => &[
            "Elige la carpeta .TecniLauncher (la que contiene Data/).",
        ],
        C::NoSource => &["Elige la carpeta del launcher antiguo."],
        C::NoDestination => &["Elige la carpeta de datos de Next."],
        C::NothingToImport => &["Marca algún perfil nuevo o los ajustes, o cierra el asistente."],
        C::Busy => &["Espera a que termine la importación en curso."],
        C::UnknownProfiles => &["Vuelve a elegir la carpeta de origen y marca los perfiles otra vez."],
        C::FolderNotFound | C::NotAFolder | C::Io => &[],
    };
    steps.iter().map(|s| (*s).to_owned()).collect()
}

// ---------------------------------------------------------------------------------------------
// Vistas
// ---------------------------------------------------------------------------------------------

/// Carpeta de datos de Next elegida como destino.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DestView {
    pub folder: String,
    pub has_data: bool,
    pub revision: u64,
    pub profile_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanProfile {
    #[serde(flatten)]
    pub profile: LegacyProfile,
    pub selected: bool,
    /// `new`, `already_imported`, `conflict` o `not_selected`.
    pub status: &'static str,
    /// Se creará al confirmar.
    pub will_create: bool,
    /// Motivo de un conflicto o de que ya esté importado.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanSettings {
    /// `not_selected`, `not_available`, `apply`, `already_imported` o `conflict`.
    pub status: &'static str,
    pub reason: Option<String>,
    /// Valores que se guardarán (solo con `apply`).
    pub values: Option<LegacySettings>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanSummary {
    pub create: usize,
    pub already_imported: usize,
    pub conflicts: usize,
    pub not_selected: usize,
    pub skipped_entries: usize,
    pub warnings: usize,
}

/// Un archivo que la confirmación escribirá. Nada más se escribe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedWrite {
    /// `create`, `replace`, `backup` o `temporary`.
    pub action: &'static str,
    pub path: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanView {
    /// Token opaco del plan guardado en Rust. Solo sirve una vez.
    pub token: String,
    pub source_folder: String,
    pub dest_folder: String,
    pub dest_has_state: bool,
    pub dest_revision: u64,
    pub profiles: Vec<PlanProfile>,
    pub settings: PlanSettings,
    pub warnings: Vec<String>,
    pub skipped: Vec<LegacySkipped>,
    pub summary: PlanSummary,
    pub has_changes: bool,
    pub writes: Vec<PlannedWrite>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedProfile {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyResultView {
    pub revision: u64,
    pub dest_folder: String,
    pub state_file: String,
    pub backup: Option<String>,
    pub created: Vec<CreatedProfile>,
    pub settings_applied: bool,
    /// Se volvió a leer el destino y contiene lo importado.
    pub verified: bool,
}

fn conflict_reason(c: &Conflict) -> String {
    match c {
        Conflict::SourceChangedSinceImport => {
            "Ya se importó, pero cambió en TecniLauncher después. El perfil de Next no se \
             sobrescribe."
                .into()
        }
        Conflict::NameInUse { other_name, .. } => {
            format!("Ya hay un perfil llamado «{other_name}» en Next o en esta importación.")
        }
        Conflict::GameDirInUse { other_name, .. } => {
            format!("El perfil «{other_name}» de Next ya usa la misma carpeta de juego.")
        }
        Conflict::IdInUse => {
            "Su identificador ya lo usa otro perfil de Next con otro origen.".into()
        }
        Conflict::PathNotUtf8 => {
            "La ruta de su carpeta no es texto válido y no se puede guardar sin perder datos."
                .into()
        }
    }
}

fn plan_view(token: String, p: &ImportPlan) -> PlanView {
    let profiles: Vec<PlanProfile> = p
        .candidates
        .iter()
        .map(|c| {
            let (status, reason) = match &c.status {
                CandidateStatus::AlreadyImported => (
                    "already_imported",
                    Some("Ya está en Next; no se vuelve a crear ni se modifica.".to_owned()),
                ),
                _ if !c.selected => ("not_selected", None),
                CandidateStatus::New => ("new", None),
                CandidateStatus::Conflict(k) => ("conflict", Some(conflict_reason(k))),
            };
            PlanProfile {
                profile: legacy_profile(c.id.clone(), &c.draft, c.path_check),
                selected: c.selected,
                status,
                will_create: c.will_create(),
                reason,
            }
        })
        .collect();
    let count = |s: &str| profiles.iter().filter(|p| p.status == s).count();

    let settings = match &p.settings {
        SettingsPlan::NotSelected => PlanSettings {
            status: "not_selected",
            reason: None,
            values: None,
        },
        SettingsPlan::NotAvailable => PlanSettings {
            status: "not_available",
            reason: Some("El launcher antiguo no tiene config.json legible.".into()),
            values: None,
        },
        SettingsPlan::Apply { settings, .. } => PlanSettings {
            status: "apply",
            reason: None,
            values: Some(legacy_settings(settings)),
        },
        SettingsPlan::AlreadyImported => PlanSettings {
            status: "already_imported",
            reason: Some("Ya se importaron y no han cambiado.".into()),
            values: None,
        },
        SettingsPlan::Conflict(SettingsConflict::AlreadyPresent) => PlanSettings {
            status: "conflict",
            reason: Some(
                "Next ya tiene ajustes de otro origen o cambiados en Next. No se sobrescriben."
                    .into(),
            ),
            values: None,
        },
        SettingsPlan::Conflict(SettingsConflict::SourceChangedSinceImport) => PlanSettings {
            status: "conflict",
            reason: Some(
                "Ya se importaron, pero cambiaron en TecniLauncher después. No se sobrescriben."
                    .into(),
            ),
            values: None,
        },
    };

    let state = p.dest.join(STATE_FILE);
    let mut writes = Vec::new();
    if p.has_changes() {
        if p.dest_has_state {
            writes.push(PlannedWrite {
                action: "backup",
                path: p
                    .dest
                    .join(BACKUP_DIR)
                    .join(format!("state.r{:06}-<hora>.json", p.dest_revision))
                    .display()
                    .to_string(),
                detail: format!(
                    "Copia del estado actual (revisión {}) antes de guardar.",
                    p.dest_revision
                ),
            });
            writes.push(PlannedWrite {
                action: "replace",
                path: state.display().to_string(),
                detail: format!(
                    "Se sustituye de una vez: pasa de la revisión {} a la {}.",
                    p.dest_revision,
                    p.dest_revision + 1
                ),
            });
        } else {
            writes.push(PlannedWrite {
                action: "create",
                path: state.display().to_string(),
                detail: "Se crea con la revisión 1.".into(),
            });
        }
        writes.push(PlannedWrite {
            action: "temporary",
            path: p.dest.join(LOCK_FILE).display().to_string(),
            detail: "Bloqueo y archivo temporal solo durante el guardado; se borran al terminar."
                .into(),
        });
    }

    PlanView {
        token,
        source_folder: p.source_root.display().to_string(),
        dest_folder: p.dest.display().to_string(),
        dest_has_state: p.dest_has_state,
        dest_revision: p.dest_revision,
        summary: PlanSummary {
            create: count("new"),
            already_imported: count("already_imported"),
            conflicts: count("conflict"),
            not_selected: count("not_selected"),
            skipped_entries: p.skipped.len(),
            warnings: p.warnings.len(),
        },
        profiles,
        settings,
        warnings: p.warnings.iter().map(ToString::to_string).collect(),
        skipped: p
            .skipped
            .iter()
            .map(|s| LegacySkipped {
                position: s.index + 1,
                name: s.name.clone(),
                reason: s.reason.to_string(),
            })
            .collect(),
        has_changes: p.has_changes(),
        writes,
    }
}

// ---------------------------------------------------------------------------------------------
// Sesión
// ---------------------------------------------------------------------------------------------

#[derive(Debug)]
struct Pending {
    token: String,
    source: PathBuf,
    dest: PathBuf,
    selection: Selection,
    plan: ImportPlan,
}

/// Plan ya autorizado y retirado de la sesión: solo se puede aplicar una vez.
#[derive(Debug)]
pub struct ApplyTicket {
    pending: Pending,
}

impl ApplyTicket {
    pub fn dest(&self) -> &Path {
        &self.pending.dest
    }
}

/// Estado del asistente. Vive en memoria mientras la app está abierta; nada se recuerda entre
/// ejecuciones.
#[derive(Default)]
pub struct ImportWizard {
    source: Option<PathBuf>,
    dest: Option<PathBuf>,
    pending: Option<Pending>,
    applying: bool,
    counter: u64,
    imported_dest: Option<PathBuf>,
}

impl ImportWizard {
    pub fn new() -> Self {
        Self::default()
    }

    fn not_busy(&self) -> Result<(), WizardError> {
        if self.applying {
            return Err(WizardError::new(
                WizardErrorCode::Busy,
                "Se está guardando la importación. Espera a que termine.",
            ));
        }
        Ok(())
    }

    /// Empieza de cero (al abrir o cerrar el asistente). Anula cualquier plan pendiente.
    pub fn reset(&mut self) -> Result<(), WizardError> {
        self.not_busy()?;
        self.source = None;
        self.dest = None;
        self.pending = None;
        Ok(())
    }

    /// Cancela antes de aplicar: anula el plan pendiente. No escribe nada.
    pub fn cancel(&mut self) -> Result<(), WizardError> {
        self.not_busy()?;
        self.pending = None;
        Ok(())
    }

    pub fn is_applying(&self) -> bool {
        self.applying
    }

    pub fn has_pending_plan(&self) -> bool {
        self.pending.is_some()
    }

    /// Carpeta del launcher antiguo. Solo lee; anula el plan pendiente.
    pub fn set_source(&mut self, path: &Path) -> Result<LegacyPreviewView, WizardError> {
        self.not_busy()?;
        self.pending = None;
        self.source = None;
        let view = legacy_preview_view(path)?;
        self.source = Some(path.to_path_buf());
        Ok(view)
    }

    /// Carpeta de datos de Next. Solo lee; anula el plan pendiente.
    pub fn set_dest(&mut self, path: &Path) -> Result<DestView, WizardError> {
        self.not_busy()?;
        self.pending = None;
        self.dest = None;
        let view = library_view(path)?;
        if let Some(source) = &self.source {
            // Comprobación temprana; el plan repite la completa (también con las carpetas de juego).
            validate_destination(path, std::slice::from_ref(source))
                .map_err(|e| import_error(ImportError::Store(e), Phase::Prepare))?;
        }
        self.dest = Some(path.to_path_buf());
        Ok(DestView {
            folder: view.folder,
            has_data: view.has_data,
            revision: view.revision,
            profile_count: view.profiles.len(),
        })
    }

    /// Calcula el plan para la selección (IDs mostrados en la vista previa y si se importan los
    /// ajustes). **No escribe nada.** Sustituye cualquier plan anterior.
    pub fn prepare(
        &mut self,
        profile_ids: Vec<String>,
        settings: bool,
    ) -> Result<PlanView, WizardError> {
        self.not_busy()?;
        self.pending = None;
        let source = self.source.clone().ok_or_else(|| {
            WizardError::new(
                WizardErrorCode::NoSource,
                "Falta elegir la carpeta de origen.",
            )
        })?;
        let dest = self.dest.clone().ok_or_else(|| {
            WizardError::new(
                WizardErrorCode::NoDestination,
                "Falta elegir la carpeta de datos de Next.",
            )
        })?;
        let selection = Selection {
            profiles: if profile_ids.is_empty() {
                ProfileSelection::None
            } else {
                ProfileSelection::Ids(profile_ids)
            },
            settings,
        };
        let p = plan(&source, &dest, &selection).map_err(|e| import_error(e, Phase::Prepare))?;
        self.counter += 1;
        let token = format!("{}-{}", self.counter, p.code);
        let view = plan_view(token.clone(), &p);
        self.pending = Some(Pending {
            token,
            source,
            dest,
            selection,
            plan: p,
        });
        Ok(view)
    }

    /// Retira el plan del `token` para aplicarlo. Vuelve a calcularlo con las mismas entradas y lo
    /// rechaza si algo cambió. Un segundo envío del mismo token falla con `PlanExpired`.
    pub fn begin_apply(&mut self, token: &str) -> Result<ApplyTicket, WizardError> {
        self.not_busy()?;
        let pending = match self.pending.take() {
            Some(p) if p.token == token => p,
            other => {
                self.pending = other;
                return Err(WizardError::new(
                    WizardErrorCode::PlanExpired,
                    "Esta confirmación ya no es válida: cambiaste el origen, el destino o la \
                     selección, o ya se envió. No se ha guardado nada.",
                ));
            }
        };
        if self.source.as_deref() != Some(pending.source.as_path())
            || self.dest.as_deref() != Some(pending.dest.as_path())
        {
            return Err(WizardError::new(
                WizardErrorCode::PlanExpired,
                "El origen o el destino elegidos ya no son los del plan. No se ha guardado nada.",
            ));
        }
        if !pending.plan.has_changes() {
            return Err(WizardError::new(
                WizardErrorCode::NothingToImport,
                "El plan no crea ningún perfil ni ajuste. No hay nada que guardar.",
            ));
        }
        let fresh = plan(&pending.source, &pending.dest, &pending.selection).map_err(|e| {
            let mut err = import_error(e, Phase::Prepare);
            err.message = format!("No se pudo comprobar el plan otra vez: {}", err.message);
            err
        })?;
        if fresh.code != pending.plan.code {
            let reason = if fresh.source_fingerprint != pending.plan.source_fingerprint {
                "El origen cambió desde la revisión (perfiles.json, perfiles.json.bak o \
                 config.json)."
            } else if fresh.dest_fingerprint != pending.plan.dest_fingerprint
                || fresh.dest != pending.plan.dest
            {
                "El destino cambió desde la revisión (otro programa guardó state.json)."
            } else {
                "Cambió la situación de algún perfil desde la revisión (por ejemplo, una carpeta \
                 de juego)."
            };
            return Err(WizardError::new(
                WizardErrorCode::PlanStale,
                format!("{reason} No se ha guardado nada."),
            ));
        }
        self.applying = true;
        Ok(ApplyTicket { pending })
    }

    /// Cierra una aplicación empezada con [`Self::begin_apply`].
    pub fn finish_apply(&mut self, dest: &Path, result: &Result<ApplyResultView, WizardError>) {
        self.applying = false;
        if result.is_ok() {
            self.imported_dest = Some(dest.to_path_buf());
        }
    }

    /// `begin_apply` + [`run_apply`] + `finish_apply` en un solo paso (sin soltar la sesión).
    pub fn apply(
        &mut self,
        token: &str,
        opts: &ApplyOptions,
    ) -> Result<ApplyResultView, WizardError> {
        let ticket = self.begin_apply(token)?;
        let dest = ticket.dest().to_path_buf();
        let result = run_apply(ticket, opts);
        self.finish_apply(&dest, &result);
        result
    }

    /// Destino de la última importación guardada, para abrirlo en Jugar.
    pub fn imported_dest(&self) -> Option<&Path> {
        self.imported_dest.as_deref()
    }
}

/// Escribe el plan del ticket. No toca la sesión: se puede llamar sin tenerla bloqueada.
/// Solo devuelve éxito si el motor confirma el guardado **y** al volver a leer el destino están
/// los perfiles creados.
pub fn run_apply(ticket: ApplyTicket, opts: &ApplyOptions) -> Result<ApplyResultView, WizardError> {
    let p = &ticket.pending.plan;
    let report = match apply(p, opts) {
        Ok(r) => r,
        Err(e) => {
            let mut err = import_error(e, Phase::Apply);
            err.checked_state = Some(check_state(p));
            return Err(err);
        }
    };
    let created: Vec<CreatedProfile> = report
        .created_profiles
        .iter()
        .map(|id| CreatedProfile {
            id: id.clone(),
            name: p
                .candidates
                .iter()
                .find(|c| &c.id == id)
                .map(|c| c.draft.name.clone())
                .unwrap_or_default(),
        })
        .collect();

    let verified = match library_view(&p.dest) {
        Ok(v) => {
            v.revision == report.revision
                && created
                    .iter()
                    .all(|c| v.profiles.iter().any(|q| q.id == c.id))
        }
        Err(_) => false,
    };
    if !verified {
        let mut err = WizardError::new(
            WizardErrorCode::WriteUnverified,
            "El guardado terminó, pero al volver a leer el destino no aparece lo importado.",
        );
        err.checked_state = Some(check_state(p));
        return Err(err);
    }
    Ok(ApplyResultView {
        revision: report.revision,
        dest_folder: p.dest.display().to_string(),
        state_file: report
            .state_path
            .unwrap_or_else(|| p.dest.join(STATE_FILE))
            .display()
            .to_string(),
        backup: report.backup.map(|b| b.display().to_string()),
        created,
        settings_applied: report.settings_applied,
        verified,
    })
}

/// Qué hay en el destino después de un fallo, comprobado leyendo el disco.
fn check_state(p: &ImportPlan) -> String {
    let mut out = match load(&p.dest) {
        Ok(l) if l.fingerprint == p.dest_fingerprint => {
            if l.existed {
                format!(
                    "Comprobado tras el fallo: state.json no ha cambiado (revisión {}).",
                    l.state.revision
                )
            } else {
                "Comprobado tras el fallo: no existe state.json; no se guardó nada.".to_owned()
            }
        }
        Ok(l) => format!(
            "Comprobado tras el fallo: state.json está en la revisión {}, distinta de la revisada \
             ({}). Otro programa lo cambió.",
            l.state.revision, p.dest_revision
        ),
        Err(e) => format!("No se pudo comprobar state.json después del fallo: {e}"),
    };
    if p.dest.join(LOCK_FILE).exists() {
        out.push_str(" En el destino existe kero-store.lock.");
    }
    out
}
