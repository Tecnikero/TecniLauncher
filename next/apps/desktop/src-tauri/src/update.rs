//! Actualizaciones de Next. Lee `LauncherUpdate/next.json` del repositorio de datos (archivo
//! propio de Next: el WPF sigue con `versionV2.json`). El instalador se comprueba con su sha256
//! y con la firma ECDSA P-256 de la misma clave que firma las versiones del WPF.

use std::io::Read;
use std::time::Duration;

use base64::Engine;
use kero_minecraft::{McError, McErrorCode};
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use p256::pkcs8::DecodePublicKey;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const URL: &str =
    "https://raw.githubusercontent.com/Tecnikero/TecniLauncher-Data/refs/heads/main/LauncherUpdate/next.json";
/// La misma que `CLAVE_PUBLICA_FIRMA` del WPF.
const PUBLIC_KEY: &str = "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAED4piuCWl0GDxFLarf3pgUTDO/1k4+wFAK6tiiqYpMhKxg2TXPHONdRAWrvBNUQAJZpPB/0UCNm5yPNsgyH/Mjw==";
const HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "raw.githubusercontent.com",
];
const MAX_SIZE: u64 = 400 * 1024 * 1024;

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "PascalCase")]
struct Remote {
    version_mas_reciente: String,
    #[serde(default)]
    es_critica: bool,
    link_descarga: String,
    sha256: String,
    firma: String,
    #[serde(default)]
    notas: Vec<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub version: String,
    pub critical: bool,
    pub notes: Vec<String>,
}

fn net(msg: impl Into<String>) -> McError {
    McError::new(McErrorCode::Network, msg)
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .redirects(0)
        .build()
}

fn host_ok(url: &str) -> bool {
    url.strip_prefix("https://")
        .and_then(|r| r.split(['/', '?', '#']).next())
        .is_some_and(|h| HOSTS.contains(&h))
}

/// GET siguiendo como mucho 5 redirecciones, todas HTTPS y a hosts de GitHub.
fn get(url: &str) -> Result<ureq::Response, McError> {
    let a = agent();
    let mut url = url.to_owned();
    for _ in 0..6 {
        if !host_ok(&url) {
            return Err(net(format!("Servidor no permitido: {url}")));
        }
        let r = match a.get(&url).call() {
            Ok(r) => r,
            Err(ureq::Error::Status(c, _)) => return Err(net(format!("El servidor respondió {c}."))),
            Err(e) => return Err(net(format!("No se pudo conectar: {e}"))),
        };
        if (300..400).contains(&r.status()) {
            url = r.header("location").ok_or_else(|| net("Redirección sin destino."))?.to_owned();
            continue;
        }
        return Ok(r);
    }
    Err(net("Demasiadas redirecciones."))
}

/// `1.2.3` → `[1,2,3,0]` (como `TryParseVersion` del WPF).
pub fn parse_version(s: &str) -> Option<[u64; 4]> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let s = s.split(['-', '+', ' ']).next()?;
    let mut out = [0u64; 4];
    let parts: Vec<&str> = s.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    for (i, p) in parts.iter().enumerate() {
        out[i] = p.parse().ok()?;
    }
    Some(out)
}

pub fn newer(remote: &str, local: &str) -> bool {
    matches!((parse_version(remote), parse_version(local)), (Some(r), Some(l)) if r > l)
}

fn remote() -> Result<Remote, McError> {
    let mut body = String::new();
    get(URL)?
        .into_reader()
        .take(1024 * 1024)
        .read_to_string(&mut body)
        .map_err(|e| net(e.to_string()))?;
    serde_json::from_str(&body).map_err(|_| net("El archivo de versión no es válido."))
}

/// Comprueba sha256 y firma del instalador descargado.
pub fn verify(data: &[u8], sha256_hex: &str, firma_b64: &str) -> Result<(), McError> {
    let bad = |m: &str| McError::new(McErrorCode::DownloadCorrupt, m.to_owned());
    let hash: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
    if !hash.eq_ignore_ascii_case(sha256_hex.trim()) {
        return Err(bad("El instalador descargado no coincide con su hash. No se instala."));
    }
    let b64 = base64::engine::general_purpose::STANDARD;
    let key = VerifyingKey::from_public_key_der(&b64.decode(PUBLIC_KEY).map_err(|_| bad("Clave no válida."))?)
        .map_err(|_| bad("Clave no válida."))?;
    let raw = b64.decode(firma_b64.trim()).map_err(|_| bad("La firma no es válida."))?;
    // .NET firma en formato IEEE P1363 (r||s); se acepta también DER.
    let sig = Signature::from_slice(&raw)
        .or_else(|_| Signature::from_der(&raw))
        .map_err(|_| bad("La firma no es válida."))?;
    key.verify(data, &sig)
        .map_err(|_| bad("La firma del instalador no es válida. No se instala."))
}

/// ¿Hay una versión más nueva? `None` si no (o si no se pudo mirar: no molesta al usuario).
#[tauri::command]
pub async fn update_check() -> Option<UpdateInfo> {
    let current = env!("CARGO_PKG_VERSION").to_owned();
    let r = tauri::async_runtime::spawn_blocking(remote).await.ok()?.ok()?;
    newer(&r.version_mas_reciente, &current).then(|| UpdateInfo {
        current,
        version: r.version_mas_reciente,
        critical: r.es_critica,
        notes: r.notas,
    })
}

/// Página de la versión en GitHub a partir del enlace del instalador de Windows
/// (`…/releases/download/<etiqueta>/<archivo>` → `…/releases/tag/<etiqueta>`).
fn release_page(download: &str) -> Option<String> {
    let parts: Vec<&str> = download.strip_prefix("https://github.com/")?.split('/').collect();
    let [owner, repo, "releases", "download", tag, _file] = parts[..] else {
        return None;
    };
    let ok = |s: &str| {
        !s.is_empty()
            && !s.starts_with('.')
            && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    (ok(owner) && ok(repo) && ok(tag))
        .then(|| format!("https://github.com/{owner}/{repo}/releases/tag/{tag}"))
}

/// En Windows baja el instalador, lo comprueba, lo abre y cierra Next. `next.json` solo tiene el
/// instalador de Windows: en Linux y macOS abre la página de la versión y devuelve `true`.
#[tauri::command]
pub async fn update_install<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Result<bool, McError> {
    let unexpected =
        |_| McError::new(McErrorCode::Io, "La actualización terminó de forma inesperada.");
    if !cfg!(windows) {
        return tauri::async_runtime::spawn_blocking(|| {
            let page = release_page(&remote()?.link_descarga)
                .ok_or_else(|| net("El archivo de versión no es válido."))?;
            crate::personal::open_url(&page).map(|_| true)
        })
        .await
        .map_err(unexpected)?;
    }
    // Al terminar se cierra Next: no puede ser a media descarga ni con una partida abierta.
    crate::not_busy(&app)?;
    let path = tauri::async_runtime::spawn_blocking(|| -> Result<std::path::PathBuf, McError> {
        let r = remote()?;
        if !newer(&r.version_mas_reciente, env!("CARGO_PKG_VERSION")) {
            return Err(McError::new(McErrorCode::Rejected, "Ya tienes la última versión."));
        }
        let mut data = vec![];
        get(&r.link_descarga)?
            .into_reader()
            .take(MAX_SIZE)
            .read_to_end(&mut data)
            .map_err(|e| net(e.to_string()))?;
        verify(&data, &r.sha256, &r.firma)?;
        let dir = std::env::temp_dir().join("kerolauncher-next-update");
        std::fs::create_dir_all(&dir).map_err(|e| McError::io("No se pudo guardar", &e))?;
        let file = dir.join(format!("KeroLauncher-Next-{}-setup.exe", r.version_mas_reciente.replace(['/', '\\', ':'], "_")));
        std::fs::write(&file, &data).map_err(|e| McError::io("No se pudo guardar", &e))?;
        Ok(file)
    })
    .await
    .map_err(unexpected)??;
    // Pudo empezar algo mientras bajaba.
    crate::not_busy(&app)?;
    std::process::Command::new(&path)
        .spawn()
        .map_err(|e| McError::io("No se pudo abrir el instalador", &e))?;
    app.exit(0);
    Ok(false)
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn versiones() {
        assert!(newer("0.2.0", "0.1.0"));
        assert!(newer("v1.0", "0.9.9"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("basura", "0.1.0"));
        assert!(newer("0.1.1-beta", "0.1.0"));
    }

    #[test]
    fn pagina_de_la_version() {
        assert_eq!(
            release_page("https://github.com/Tecnikero/TecniLauncher/releases/download/next-v0.1.4/a-setup.exe").unwrap(),
            "https://github.com/Tecnikero/TecniLauncher/releases/tag/next-v0.1.4"
        );
        for mal in [
            "http://github.com/a/b/releases/download/v1/x",
            "https://evil.com/a/b/releases/download/v1/x",
            "https://github.com/a/b/releases/download/../x",
            "https://github.com/a/b/releases/download/v1/x/y",
            "https://github.com/a/b/raw/x",
        ] {
            assert!(release_page(mal).is_none(), "{mal}");
        }
    }

    #[test]
    fn solo_github() {
        assert!(host_ok("https://github.com/x"));
        assert!(!host_ok("http://github.com/x"));
        assert!(!host_ok("https://evil.com/github.com"));
    }

    #[test]
    fn rechaza_hash_o_firma_malos() {
        assert!(verify(b"hola", "00", "AA==").is_err());
        let h: String = Sha256::digest(b"hola").iter().map(|b| format!("{b:02x}")).collect();
        assert!(verify(b"hola", &h, &base64::engine::general_purpose::STANDARD.encode([1u8; 64])).is_err());
    }
}
