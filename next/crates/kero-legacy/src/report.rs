//! Texto de la vista previa de migración (lo que muestra `kero-inspect`).
//!
//! Solo usa lo que ya está en [`ImportPreview`]: nunca lee sesiones, tokens ni secretos.

use std::fmt::Write as _;

use kero_core::{offline_uuid_hyphenated, ContentSource, Loader, ProfileIcon, Settings};

use crate::{path_style, ImportPreview, ImportedProfile};

/// Frase final obligatoria del informe.
pub const READ_ONLY_SUMMARY: &str = "lectura solamente; no se modificó ningún dato";

/// Genera el informe completo en texto.
pub fn render(p: &ImportPreview) -> String {
    let mut out = String::new();
    let o = &mut out;

    line(
        o,
        "KeroLauncher Next · vista previa de migración (solo lectura)",
    );
    line(o, &format!("Carpeta antigua: {}", p.root.display()));
    line(o, "No se leen sesiones, tokens, contraseñas ni secretos.");

    section(o, &format!("PERFILES ENCONTRADOS ({})", p.profiles.len()));
    if p.profiles.is_empty() {
        line(o, "  (ninguno)");
    }
    for (i, prof) in p.profiles.iter().enumerate() {
        render_profile(o, i + 1, prof);
    }

    section(o, "ÚLTIMO PERFIL USADO");
    line(
        o,
        &format!("  {}", p.last_profile.as_deref().unwrap_or("(ninguno)")),
    );

    section(o, "CONFIGURACIÓN");
    match &p.settings {
        Some(s) => render_settings(o, s),
        None => line(o, "  (no se pudo leer; se usarían los valores por defecto)"),
    }

    let windows: Vec<&ImportedProfile> = p
        .profiles
        .iter()
        .filter(|prof| path_style(&prof.draft.game_dir.to_string_lossy()).is_windows_absolute())
        .collect();
    section(
        o,
        &format!("RUTAS ABSOLUTAS DE WINDOWS DETECTADAS ({})", windows.len()),
    );
    if windows.is_empty() {
        line(o, "  (ninguna)");
    }
    for prof in windows {
        line(
            o,
            &format!(
                "  - {}: {} (existe en este equipo: {})",
                prof.legacy_key,
                prof.draft.game_dir.display(),
                yes_no(prof.game_dir_exists)
            ),
        );
    }

    section(o, &format!("ADVERTENCIAS ({})", p.warnings.len()));
    if p.warnings.is_empty() {
        line(o, "  (ninguna)");
    }
    for w in &p.warnings {
        line(o, &format!("  - {w}"));
    }

    section(o, &format!("ENTRADAS OMITIDAS ({})", p.skipped.len()));
    if p.skipped.is_empty() {
        line(o, "  (ninguna)");
    }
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

    section(o, "RESUMEN");
    line(
        o,
        &format!(
            "  Perfiles: {} · Advertencias: {} · Omitidas: {} · Configuración: {}",
            p.profiles.len(),
            p.warnings.len(),
            p.skipped.len(),
            if p.settings.is_some() {
                "leída"
            } else {
                "no leída"
            }
        ),
    );
    line(o, &format!("  Resumen: {READ_ONLY_SUMMARY}."));
    out
}

fn render_profile(o: &mut String, n: usize, prof: &ImportedProfile) {
    let d = &prof.draft;
    let version = if d.minecraft_version.is_empty() {
        "(sin versión)"
    } else {
        &d.minecraft_version
    };
    let loader = match &d.loader {
        Loader::Vanilla => "Vanilla".to_owned(),
        Loader::Fabric => "Fabric".to_owned(),
        Loader::Forge => "Forge".to_owned(),
        Loader::NeoForge => "NeoForge".to_owned(),
        Loader::Quilt => "Quilt".to_owned(),
        Loader::Unknown(v) if v.is_empty() => "(sin loader)".to_owned(),
        Loader::Unknown(v) => format!("desconocido «{v}»"),
    };
    let loader_version = match (&d.loader, &d.loader_version) {
        (Loader::Vanilla | Loader::Unknown(_), _) => String::new(),
        (_, Some(v)) => format!(" {v}"),
        (_, None) => " (última)".to_owned(),
    };
    let ram = d
        .memory_mb
        .map(|m| format!("{m} MB"))
        .unwrap_or_else(|| "por defecto".to_owned());
    let icon = match &d.icon {
        ProfileIcon::Builtin(i) => format!("incluido nº {i}"),
        ProfileIcon::Url(u) => format!("remoto {u}"),
        ProfileIcon::Default => "por defecto".to_owned(),
    };
    let dir = d.game_dir.to_string_lossy();

    line(o, &format!("  {n}. {}", prof.legacy_key));
    line(
        o,
        &format!("     Minecraft {version} · {loader}{loader_version}"),
    );
    line(
        o,
        &format!(
            "     RAM: {ram} · modo rendimiento: {} · jugado: {} · icono: {icon}",
            yes_no(d.performance_mode),
            played(d.seconds_played)
        ),
    );
    line(
        o,
        &format!(
            "     Carpeta: {dir} [{}] · existe en este equipo: {}",
            path_style(&dir),
            yes_no(prof.game_dir_exists)
        ),
    );
}

fn render_settings(o: &mut String, s: &Settings) {
    line(
        o,
        &format!(
            "  Nombre offline: {} (UUID offline: {})",
            s.offline_name,
            offline_uuid_hyphenated(&s.offline_name)
        ),
    );
    line(o, &format!("  Idioma: {}", s.language.tag()));
    line(
        o,
        &format!(
            "  Ventana del juego: {} × {} · pantalla completa: {}",
            s.game_width,
            s.game_height,
            yes_no(s.fullscreen)
        ),
    );
    line(
        o,
        &format!("  Mostrar snapshots: {}", yes_no(s.show_snapshots)),
    );
    let source = match s.preferred_source {
        ContentSource::Modrinth => "Modrinth",
        ContentSource::CurseForge => "CurseForge",
    };
    line(
        o,
        &format!(
            "  Fuente preferida: {source} · preferir última versión: {}",
            yes_no(s.prefer_latest_version)
        ),
    );
    line(
        o,
        &format!(
            "  Discord Rich Presence: {} · consola de depuración: {}",
            yes_no(s.discord_rpc),
            yes_no(s.debug_console)
        ),
    );
    let news = if s.last_news_seen.is_empty() {
        "(ninguna)"
    } else {
        &s.last_news_seen
    };
    line(o, &format!("  Últimas novedades vistas: {news}"));
    line(
        o,
        "  Sesión TecniStudio: no se importa (hay que iniciar sesión de nuevo en Next)",
    );
}

fn played(seconds: u64) -> String {
    let h = seconds / 3600;
    let m = (seconds % 3600) / 60;
    format!("{h} h {m} min")
}

fn yes_no(b: bool) -> &'static str {
    if b {
        "sí"
    } else {
        "no"
    }
}

fn section(o: &mut String, title: &str) {
    o.push('\n');
    line(o, title);
}

fn line(o: &mut String, text: &str) {
    let _ = writeln!(o, "{text}");
}
