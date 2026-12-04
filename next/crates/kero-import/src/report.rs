//! Textos del comando `kero-import`.

use std::fmt::Write as _;

use kero_core::Loader;

use crate::plan::{
    Candidate, CandidateStatus, Conflict, ImportPlan, PathGroup, SettingsConflict, SettingsPlan,
};
use crate::ApplyReport;

/// Frase final de una vista previa.
pub const PREVIEW_SUMMARY: &str = "vista previa; no se escribió nada";

pub fn render_plan(p: &ImportPlan) -> String {
    let mut o = String::new();
    let o = &mut o;
    line(o, "KeroLauncher Next · plan de importación");
    line(
        o,
        &format!("Origen (solo lectura): {}", p.source_root.display()),
    );
    let state = if p.dest_has_state {
        format!("revisión {}", p.dest_revision)
    } else {
        "sin datos de Next".to_owned()
    };
    line(o, &format!("Destino: {} ({state})", p.dest.display()));
    line(
        o,
        "No se leen sesiones, tokens, contraseñas, secretos ni analítica.",
    );
    line(
        o,
        "Las carpetas de juego se guardan como referencias externas: no se copian ni se modifican.",
    );

    section(o, &format!("PERFILES DEL ORIGEN ({})", p.candidates.len()));
    for c in &p.candidates {
        let mark = if c.selected { "[x]" } else { "[ ]" };
        line(o, &format!("  {mark} {}  «{}»", c.id, c.draft.name));
        line(
            o,
            &format!(
                "        Minecraft {} · {} · carpeta: {} ({})",
                if c.draft.minecraft_version.is_empty() {
                    "(sin versión)"
                } else {
                    &c.draft.minecraft_version
                },
                loader(&c.draft.loader),
                c.draft.game_dir.display(),
                c.path_check
            ),
        );
        line(o, &format!("        Estado: {}", status_text(c)));
    }

    let create: Vec<&Candidate> = p.candidates.iter().filter(|c| c.will_create()).collect();
    list(o, "SE CREARÁN", &create, |c| {
        format!("{} «{}»", c.id, c.draft.name)
    });

    let already: Vec<&Candidate> = p
        .candidates
        .iter()
        .filter(|c| c.selected && c.status == CandidateStatus::AlreadyImported)
        .collect();
    list(o, "YA IMPORTADOS (no se tocan)", &already, |c| {
        format!("{} «{}»", c.id, c.draft.name)
    });

    let conflicts: Vec<&Candidate> = p
        .candidates
        .iter()
        .filter(|c| c.selected && matches!(c.status, CandidateStatus::Conflict(_)))
        .collect();
    list(
        o,
        "CONFLICTOS PENDIENTES (no se importan)",
        &conflicts,
        |c| format!("{} «{}»: {}", c.id, c.draft.name, status_text(c)),
    );

    section(o, "AJUSTES");
    line(o, &format!("  {}", settings_text(&p.settings)));

    section(o, "RUTAS DE LOS PERFILES SELECCIONADOS");
    for (group, title) in [
        (PathGroup::Usable, "Utilizables"),
        (PathGroup::Incompatible, "Incompatibles con este sistema"),
        (PathGroup::PendingCheck, "Pendientes de comprobar"),
    ] {
        let items: Vec<&Candidate> = p
            .candidates
            .iter()
            .filter(|c| c.selected && PathGroup::of(c.path_check) == group)
            .collect();
        line(o, &format!("  {title} ({}):", items.len()));
        for c in items {
            line(
                o,
                &format!(
                    "    - «{}»: {} ({})",
                    c.draft.name,
                    c.draft.game_dir.display(),
                    c.path_check
                ),
            );
        }
    }

    section(o, &format!("ADVERTENCIAS ({})", p.warnings.len()));
    for w in &p.warnings {
        line(o, &format!("  - {w}"));
    }
    section(o, &format!("ENTRADAS OMITIDAS ({})", p.skipped.len()));
    for s in &p.skipped {
        let name = s
            .name
            .as_deref()
            .map(|n| format!(" «{n}»"))
            .unwrap_or_default();
        line(
            o,
            &format!("  - entrada #{}{name}: {}", s.index + 1, s.reason),
        );
    }

    section(o, "CÓDIGO DEL PLAN");
    line(o, &format!("  {}", p.code));
    if p.has_changes() {
        line(
            o,
            "  Para aplicar exactamente este plan, repite el comando añadiendo:",
        );
        line(o, &format!("  --confirm {}", p.code));
    } else {
        line(o, "  El plan no tiene cambios que aplicar.");
    }
    o.clone()
}

pub fn render_applied(r: &ApplyReport) -> String {
    let mut o = String::new();
    section(&mut o, "RESULTADO");
    if !r.written {
        line(&mut o, "  No había cambios: no se escribió nada.");
        return o;
    }
    line(
        &mut o,
        &format!("  Guardado en la revisión {}.", r.revision),
    );
    line(
        &mut o,
        &format!("  Perfiles creados: {}", r.created_profiles.len()),
    );
    for id in &r.created_profiles {
        line(&mut o, &format!("    - {id}"));
    }
    line(
        &mut o,
        &format!(
            "  Ajustes aplicados: {}",
            if r.settings_applied { "sí" } else { "no" }
        ),
    );
    if let Some(p) = &r.state_path {
        line(&mut o, &format!("  Estado: {}", p.display()));
    }
    if let Some(b) = &r.backup {
        line(
            &mut o,
            &format!("  Copia del estado anterior: {}", b.display()),
        );
    }
    line(&mut o, "  El origen no se modificó.");
    o
}

fn status_text(c: &Candidate) -> String {
    let base = match &c.status {
        CandidateStatus::New => "nuevo".to_owned(),
        CandidateStatus::AlreadyImported => "ya importado".to_owned(),
        CandidateStatus::Conflict(k) => format!("conflicto: {}", conflict_text(k)),
    };
    match (c.selected, &c.status) {
        (true, CandidateStatus::New) => format!("{base} → se creará"),
        (false, _) => format!("{base} (no seleccionado)"),
        _ => base,
    }
}

fn conflict_text(k: &Conflict) -> String {
    match k {
        Conflict::SourceChangedSinceImport => {
            "ya importado, pero cambió en el origen después; no se sobrescribe".to_owned()
        }
        Conflict::NameInUse {
            other_id,
            other_name,
        } => format!("el nombre ya lo usa «{other_name}» ({other_id})"),
        Conflict::GameDirInUse {
            other_id,
            other_name,
        } => format!(
            "la carpeta ya la usa «{other_name}» ({other_id}); ¿se renombró en el launcher antiguo?"
        ),
        Conflict::IdInUse => "el ID ya existe en el destino con otro origen".to_owned(),
        Conflict::PathNotUtf8 => "la ruta de la carpeta no es texto válido".to_owned(),
    }
}

fn settings_text(s: &SettingsPlan) -> String {
    match s {
        SettingsPlan::NotSelected => "no seleccionados (usa --settings)".to_owned(),
        SettingsPlan::NotAvailable => "el origen no tiene configuración legible".to_owned(),
        SettingsPlan::Apply { settings, .. } => format!(
            "se aplicarán: nombre offline «{}», idioma {}, ventana {}×{}, fuente {:?}. \
             La sesión TecniStudio no se importa",
            settings.offline_name,
            settings.language.tag(),
            settings.game_width,
            settings.game_height,
            settings.preferred_source
        ),
        SettingsPlan::AlreadyImported => "ya importados; no se tocan".to_owned(),
        SettingsPlan::Conflict(SettingsConflict::AlreadyPresent) => {
            "conflicto: el destino ya tiene ajustes; no se sobrescriben".to_owned()
        }
        SettingsPlan::Conflict(SettingsConflict::SourceChangedSinceImport) => {
            "conflicto: ya importados, pero cambiaron en el origen; no se sobrescriben".to_owned()
        }
    }
}

fn loader(l: &Loader) -> String {
    match l {
        Loader::Unknown(v) if v.is_empty() => "(sin loader)".to_owned(),
        Loader::Unknown(v) => format!("loader desconocido «{v}»"),
        Loader::NeoForge => "NeoForge".to_owned(),
        other => format!("{other:?}"),
    }
}

fn list<T>(o: &mut String, title: &str, items: &[T], f: impl Fn(&T) -> String) {
    section(o, &format!("{title} ({})", items.len()));
    if items.is_empty() {
        line(o, "  (ninguno)");
    }
    for i in items {
        line(o, &format!("  - {}", f(i)));
    }
}

fn section(o: &mut String, title: &str) {
    o.push('\n');
    line(o, title);
}

fn line(o: &mut String, text: &str) {
    let _ = writeln!(o, "{text}");
}
