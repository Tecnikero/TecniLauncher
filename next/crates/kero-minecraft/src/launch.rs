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

/// Token que se da a Minecraft cuando TecniStudio no entregó el pase de juego: se puede jugar,
/// pero no entrar a mundos de otros.
pub const NO_GAME_PASS: &str = "0";

/// Cuenta con inicio de sesión (Microsoft o TecniStudio). `None` = offline.
#[derive(Clone, PartialEq, Eq)]
pub struct OnlineAccount {
    pub name: String,
    /// UUID sin guiones.
    pub uuid: String,
    pub access_token: String,
    /// `msa` (Microsoft) o `mojang` (TecniStudio).
    pub user_type: String,
    pub xuid: Option<String>,
    /// Servidor de skins de la cuenta (TecniStudio). `None`: el de Mojang.
    pub skins_api: Option<String>,
}

impl std::fmt::Debug for OnlineAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "OnlineAccount({}, {})", self.name, self.user_type)
    }
}

#[derive(Debug, Clone)]
pub struct LaunchOptions {
    pub player_name: String,
    /// Si hay cuenta, se usa en lugar del nombre offline.
    pub account: Option<OnlineAccount>,
    pub memory_mb: Option<u32>,
    /// Carpeta del juego de la instancia (mundos, opciones, capturas…).
    pub game_dir: PathBuf,
    /// Tamaño de la ventana y pantalla completa (Ajustes). `None`: lo que decida el juego.
    pub window: Option<GameWindow>,
}

/// `JuegoAncho`, `JuegoAlto` y `PantallaCompleta` del WPF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameWindow {
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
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
    if let Some(n) = kero_core::valid_offline_name(name) {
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
    let (name, uuid, token, user_type, xuid) = match &opts.account {
        Some(a) => (
            a.name.clone(),
            a.uuid.clone(),
            a.access_token.clone(),
            a.user_type.clone(),
            a.xuid.clone().unwrap_or_else(|| "0".to_owned()),
        ),
        None => {
            let name = validate_player_name(&opts.player_name)?;
            let uuid = kero_core::offline_uuid(&name);
            (
                name,
                uuid,
                OFFLINE_ACCESS_TOKEN.to_owned(),
                "legacy".to_owned(),
                "0".to_owned(),
            )
        }
    };
    if v.arguments.is_none() && v.minecraft_arguments.is_none() {
        return Err(McError::new(
            McErrorCode::UnsupportedVersion,
            "La versión no tiene argumentos de arranque.",
        ));
    }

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
    vars.insert("auth_access_token", token.clone());
    // Solo en el formato antiguo (`minecraftArguments`).
    vars.insert("auth_session", token);
    vars.insert("user_properties", "{}".to_owned());
    vars.insert(
        "game_assets",
        path_str(&crate::assets::game_assets(layout, v, &opts.game_dir)),
    );
    vars.insert("clientid", String::new());
    vars.insert("auth_xuid", xuid);
    vars.insert("user_type", user_type);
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
    match &v.arguments {
        Some(args) => expand(&args.jvm, platform, &vars, &mut out),
        // Formato antiguo: los argumentos de Java que ponía el launcher oficial.
        None => {
            match platform.rule_os() {
                "windows" => out.push(
                    "-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump"
                        .to_owned(),
                ),
                "osx" => out.push("-XstartOnFirstThread".to_owned()),
                _ => {}
            }
            out.push(substitute("-Djava.library.path=${natives_directory}", &vars));
            out.push("-cp".to_owned());
            out.push(vars["classpath"].clone());
        }
    }
    if let Some(log) = v.logging.as_ref().and_then(|l| l.client.as_ref()) {
        let path = layout.assets().join("log_configs").join(&log.file.id);
        out.push(log.argument.replace("${path}", &path_str(&path)));
    }
    out.push(v.main_class.clone());
    match (&v.arguments, &v.minecraft_arguments) {
        (Some(args), _) => expand(&args.game, platform, &vars, &mut out),
        (None, Some(line)) => out.extend(line.split_whitespace().map(|s| substitute(s, &vars))),
        (None, None) => {}
    }
    if let Some(w) = opts.window {
        if !out.iter().any(|a| a == "--width") {
            out.extend([
                "--width".to_owned(),
                w.width.to_string(),
                "--height".to_owned(),
                w.height.to_string(),
            ]);
        }
        if w.fullscreen && !out.iter().any(|a| a == "--fullscreen") {
            out.push("--fullscreen".to_owned());
        }
    }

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
