//! Línea de comandos del juego para una cuenta **offline**.
//!
//! La identidad offline usa el mismo UUID que el launcher WPF (`kero_core::offline_uuid`),
//! así los mundos guardan el inventario del mismo jugador. No hay token real: los servidores que
//! exigen cuenta oficial (online-mode) rechazarán la conexión, como en cualquier launcher offline.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::error::{McError, McErrorCode};
use crate::install::{safe_join, Installed, Layout};
use crate::meta::{rules_allow, Argument};
use crate::platform::Platform;

pub const LAUNCHER_NAME: &str = "KeroLauncherNext";
/// Memoria si el perfil usa «por defecto del launcher».
pub const DEFAULT_MEMORY_MB: u32 = 2048;
/// Valor de `--accessToken` en offline: no es un token y no da acceso a nada.
pub const OFFLINE_ACCESS_TOKEN: &str = "offline";

#[derive(Debug, Clone)]
pub struct LaunchOptions {
    pub player_name: String,
    pub memory_mb: Option<u32>,
    /// Carpeta del juego de la instancia (mundos, opciones, capturas…).
    pub game_dir: PathBuf,
}

/// Programa, argumentos y carpeta de trabajo. No incluye secretos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub uuid: String,
}

/// Nombre offline como lo acepta Minecraft: 3–16 letras, números o `_`. Se recortan espacios.
pub fn validate_player_name(name: &str) -> Result<String, McError> {
    let n = name.trim();
    let ok =
        (3..=16).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if ok {
        Ok(n.to_owned())
    } else {
        Err(McError::new(
            McErrorCode::InvalidPlayerName,
            "El nombre offline debe tener de 3 a 16 caracteres: letras sin acentos, números o _.",
        ))
    }
}

pub fn build(
    layout: &Layout,
    installed: &Installed,
    platform: Platform,
    opts: &LaunchOptions,
) -> Result<LaunchSpec, McError> {
    let v = &installed.version;
    let name = validate_player_name(&opts.player_name)?;
    let uuid = kero_core::offline_uuid(&name);
    let args = v.arguments.as_ref().ok_or_else(|| {
        McError::new(
            McErrorCode::UnsupportedVersion,
            "La versión no tiene argumentos de arranque modernos.",
        )
    })?;

    // Classpath: bibliotecas permitidas (sin repetir) y el jar del cliente al final.
    let mut cp: Vec<String> = Vec::new();
    for lib in &v.libraries {
        if !rules_allow(&lib.rules, platform) {
            continue;
        }
        if let Some(rel) = lib
            .downloads
            .as_ref()
            .and_then(|d| d.artifact.as_ref())
            .and_then(|a| a.path.as_deref())
        {
            let p = path_str(&safe_join(&layout.libraries(), rel)?);
            if !cp.contains(&p) {
                cp.push(p);
            }
        }
    }
    cp.push(path_str(&layout.client_jar(&v.id)));

    let mut vars: BTreeMap<&str, String> = BTreeMap::new();
    vars.insert("auth_player_name", name.clone());
    vars.insert("version_name", v.id.clone());
    vars.insert("game_directory", path_str(&opts.game_dir));
    vars.insert("assets_root", path_str(&layout.assets()));
    vars.insert("assets_index_name", v.asset_index.id.clone());
    vars.insert("auth_uuid", uuid.clone());
    vars.insert("auth_access_token", OFFLINE_ACCESS_TOKEN.to_owned());
    vars.insert("clientid", String::new());
    vars.insert("auth_xuid", "0".to_owned());
    vars.insert("user_type", "legacy".to_owned());
    vars.insert("version_type", v.kind.clone());
    vars.insert("natives_directory", path_str(&layout.natives(&v.id)));
    vars.insert("launcher_name", LAUNCHER_NAME.to_owned());
    vars.insert("launcher_version", env!("CARGO_PKG_VERSION").to_owned());
    vars.insert("classpath", cp.join(platform.classpath_separator()));
    vars.insert(
        "classpath_separator",
        platform.classpath_separator().to_owned(),
    );
    vars.insert("library_directory", path_str(&layout.libraries()));

    let memory = opts.memory_mb.unwrap_or(DEFAULT_MEMORY_MB);
    let mut out = vec![format!("-Xmx{memory}M")];
    expand(&args.jvm, platform, &vars, &mut out);
    if let Some(log) = v.logging.as_ref().and_then(|l| l.client.as_ref()) {
        let path = layout.assets().join("log_configs").join(&log.file.id);
        out.push(log.argument.replace("${path}", &path_str(&path)));
    }
    out.push(v.main_class.clone());
    expand(&args.game, platform, &vars, &mut out);

    Ok(LaunchSpec {
        program: installed.java.clone(),
        args: out,
        cwd: opts.game_dir.clone(),
        uuid,
    })
}

fn expand(
    list: &[Argument],
    platform: Platform,
    vars: &BTreeMap<&str, String>,
    out: &mut Vec<String>,
) {
    for a in list {
        match a {
            Argument::Plain(s) => out.push(substitute(s, vars)),
            Argument::Ruled { rules, value } => {
                if rules_allow(rules, platform) {
                    out.extend(value.values().iter().map(|s| substitute(s, vars)));
                }
            }
        }
    }
}

fn substitute(s: &str, vars: &BTreeMap<&str, String>) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find('}') {
            Some(end) => {
                let key = &after[..end];
                match vars.get(key) {
                    Some(v) => out.push_str(v),
                    None => {
                        out.push_str("${");
                        out.push_str(key);
                        out.push('}');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
