//! Ajustes › Personalización (skin de la cuenta, visor 3D de TecniStudio) y enlaces externos fijos.

use kero_auth::skin;
use kero_minecraft::{McError, McErrorCode};
use serde::{Deserialize, Serialize};
use tauri::{Manager, Runtime};

use crate::accounts::{Accounts, Active};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinView {
    /// `offline`, `microsoft` o `tecnistudio`.
    pub account: Active,
    pub name: String,
    pub skin_url: Option<String>,
    pub cape_url: Option<String>,
    /// Página del visor 3D (sin datos de la cuenta salvo las URLs públicas de las texturas).
    pub viewer_url: Option<String>,
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[tauri::command]
pub async fn skin_info<R: Runtime>(
    app: tauri::AppHandle<R>,
    offline_name: Option<String>,
) -> Result<SkinView, McError> {
    let view = app.state::<Accounts>().view();
    let account = view.active;
    let info = match account {
        Active::Microsoft => view.microsoft.clone(),
        Active::Tecnistudio => view.tecnistudio.clone(),
        Active::Offline => None,
    };
    let (name, skin_url, cape_url) = match info {
        Some(i) => {
            let url =
                skin::profile_url(account == Active::Tecnistudio, &i.uuid).ok_or_else(|| {
                    McError::new(McErrorCode::Io, "La cuenta no tiene un UUID válido.")
                })?;
            let (s, c) = tauri::async_runtime::spawn_blocking(move || skin::fetch_textures(&url))
                .await
                .map_err(|e| McError::new(McErrorCode::Io, e.to_string()))?
                .map_err(|e| McError::new(McErrorCode::Network, e))?;
            (i.name, s, c)
        }
        None => {
            // Offline: como el WPF, la skin pública de ese nombre (Minotar), si es válido.
            let n = offline_name
                .as_deref()
                .and_then(kero_core::valid_offline_name)
                .map(str::to_owned)
                .unwrap_or_default();
            let s = (!n.is_empty()).then(|| format!("https://minotar.net/skin/{n}"));
            (n, s, None)
        }
    };
    let viewer_url = skin_url.as_ref().map(|s| {
        let mut u = format!("{}?url={}", skin::VIEWER, enc(s));
        if let Some(c) = &cape_url {
            u.push_str(&format!("&cape={}", enc(c)));
        }
        u
    });
    Ok(SkinView {
        account,
        name,
        skin_url,
        cape_url,
        viewer_url,
    })
}

/// Enlaces que la interfaz puede abrir en el navegador. Solo estos.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Link {
    SkinTecnistudio,
    SkinMinecraft,
    Privacy,
    Discord,
    Github,
}

#[tauri::command]
pub fn open_link(link: Link) -> Result<(), McError> {
    let url = match link {
        Link::SkinTecnistudio => skin::TECNISTUDIO_SKIN_PAGE,
        Link::SkinMinecraft => skin::MINECRAFT_SKIN_PAGE,
        Link::Privacy => kero_analytics::PRIVACY_URL,
        // Los mismos del pie de la barra lateral del WPF.
        Link::Discord => "https://discord.gg/U8E2tV3WMG",
        Link::Github => "https://github.com/Tecnikero/TecniLauncher-Data",
    };
    open_url(url)
}

/// Abre una dirección ya comprobada en el navegador del sistema.
pub(crate) fn open_url(url: &str) -> Result<(), McError> {
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else {
        std::process::Command::new("xdg-open")
    };
    cmd.arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| McError::io("No se pudo abrir el navegador", &e))
}
