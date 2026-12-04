//! Aplicación de un plan confirmado.
//!
//! Orden:
//! 1. Volver a validar el destino (puede haber cambiado un enlace desde la vista previa).
//! 2. Crear la carpeta de destino si falta (única escritura fuera de `kero-storage`).
//! 3. Validar otra vez y tomar el bloqueo del destino.
//! 4. Con el bloqueo tomado: comprobar que origen y destino siguen como en el plan.
//! 5. Construir el estado nuevo y guardarlo con `kero_storage::commit`.
//!
//! Nunca escribe en el origen ni en las carpetas de juego.

use std::fs;
use std::path::PathBuf;

use kero_legacy::source_fingerprint;
use kero_storage::{
    commit, load, validate_destination, CommitOptions, FailPoint, ImportRecord, ProfileOrigin,
    SettingsOrigin, StoreError, StoreLock, StoredProfile, StoredSettings, ORIGIN_LEGACY_WPF,
};

use crate::plan::{ImportPlan, SettingsPlan};
use crate::{ImportError, StaleSide};

#[derive(Debug, Clone, Default)]
pub struct ApplyOptions {
    #[doc(hidden)]
    pub commit: CommitOptions,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyReport {
    /// `false` si el plan no tenía cambios: no se escribió nada.
    pub written: bool,
    pub revision: u64,
    pub created_profiles: Vec<String>,
    pub settings_applied: bool,
    pub state_path: Option<PathBuf>,
    pub backup: Option<PathBuf>,
}

/// Aplica `plan`. Falla con [`ImportError::StalePlan`] si el origen o el destino cambiaron.
pub fn apply(plan: &ImportPlan, opts: &ApplyOptions) -> Result<ApplyReport, ImportError> {
    if !plan.has_changes() {
        // Nada que escribir; aun así se informa si el plan quedó desactualizado.
        check_source(plan)?;
        if load(&plan.dest)?.fingerprint != plan.dest_fingerprint {
            return Err(ImportError::StalePlan(StaleSide::Destination));
        }
        return Ok(ApplyReport {
            written: false,
            revision: plan.dest_revision,
            created_profiles: Vec::new(),
            settings_applied: false,
            state_path: None,
            backup: None,
        });
    }

    let dest = validate_destination(&plan.dest, &plan.forbidden)?;
    if dest != plan.dest {
        return Err(ImportError::StalePlan(StaleSide::Destination));
    }
    fs::create_dir_all(&dest).map_err(|e| ImportError::Io {
        path: dest.clone(),
        source: e,
    })?;
    if validate_destination(&dest, &plan.forbidden)? != dest {
        return Err(ImportError::StalePlan(StaleSide::Destination));
    }

    let lock = StoreLock::acquire(&dest)?;

    check_source(plan)?;
    let base = load(&dest)?;
    if base.fingerprint != plan.dest_fingerprint {
        return Err(ImportError::StalePlan(StaleSide::Destination));
    }

    let revision = base.state.revision + 1;
    let mut state = base.state.clone();
    let mut created = Vec::new();
    for c in plan.candidates.iter().filter(|c| c.will_create()) {
        let origin = ProfileOrigin {
            kind: ORIGIN_LEGACY_WPF.to_owned(),
            source_id: plan.source_id.clone(),
            legacy_key: c.legacy_key.clone(),
            imported_at_revision: revision,
            imported_values_hash: c.values_hash.clone(),
        };
        let stored = StoredProfile::from_draft(c.id.clone(), &c.draft, Some(origin))
            .ok_or_else(|| ImportError::StalePlan(StaleSide::Source))?;
        state.profiles.push(stored);
        created.push(c.id.clone());
    }
    let settings_applied = match &plan.settings {
        SettingsPlan::Apply {
            settings,
            values_hash,
        } => {
            state.settings = Some(StoredSettings::from_settings(
                settings,
                Some(SettingsOrigin {
                    kind: ORIGIN_LEGACY_WPF.to_owned(),
                    source_id: plan.source_id.clone(),
                    imported_at_revision: revision,
                    imported_values_hash: values_hash.clone(),
                }),
            ));
            true
        }
        _ => false,
    };
    state.revision = revision;
    state.imports.push(ImportRecord {
        revision,
        kind: ORIGIN_LEGACY_WPF.to_owned(),
        source_id: plan.source_id.clone(),
        source_fingerprint: plan.source_fingerprint.clone(),
        created_profiles: created.clone(),
        settings_applied,
    });

    match commit(&lock, &base, &state, &opts.commit) {
        Ok(report) => Ok(ApplyReport {
            written: true,
            revision: report.revision,
            created_profiles: created,
            settings_applied,
            state_path: Some(report.state_path),
            backup: report.backup,
        }),
        Err(e @ StoreError::Injected(FailPoint::CrashAfterTempWrite)) => {
            // Simulación de un proceso que muere: el bloqueo y el temporal se quedan.
            std::mem::forget(lock);
            Err(e.into())
        }
        Err(e) => Err(e.into()),
    }
}

fn check_source(plan: &ImportPlan) -> Result<(), ImportError> {
    match source_fingerprint(&plan.source_root) {
        Ok(fp) if fp == plan.source_fingerprint => Ok(()),
        Ok(_) => Err(ImportError::StalePlan(StaleSide::Source)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err(ImportError::StalePlan(StaleSide::Source))
        }
        Err(e) => Err(ImportError::Io {
            path: plan.source_root.clone(),
            source: e,
        }),
    }
}
