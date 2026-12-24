//! Actualizaciones de Next.
//!
//! - **Canales** (desde la 0.2): `LauncherUpdate/next/stable.json` y `beta.json` del repositorio de
//!   datos, en el formato del plugin oficial de Tauri. Los genera y firma GitHub Actions
//!   (`kero-next-release.yml`) con la clave propia de Next; aquí solo va la pública
//!   (`KERO_UPDATER_PUBKEY`, al compilar). Se instala dentro de la app el `-setup.exe` de Windows
//!   y el AppImage de Linux; el resto (macOS, `.msi`, `.deb`, `.rpm`) abre la página de la versión.
//! - **`next.json`** (0.1.x): lo leen las versiones viejas. El instalador se comprueba con su
//!   sha256 y la firma ECDSA P-256 de la clave del WPF. Esta versión también lo usa si se compiló
//!   sin la clave pública o si los canales no responden.

use std::io::Read;
use std::time::Duration;

use base64::Engine;
use kero_minecraft::{McError, McErrorCode};
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use p256::pkcs8::DecodePublicKey;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::Manager;
use tauri_plugin_updater::UpdaterExt;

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

pub(crate) fn ensure_tls_provider() {
    // install_default conserva el proveedor existente si otra parte ya lo configuró.
    let _ = rustls::crypto::ring::default_provider().install_default();
}

/// Carpeta de los canales en el repositorio de datos.
const CHANNELS: &str =
    "https://raw.githubusercontent.com/Tecnikero/TecniLauncher-Data/refs/heads/main/LauncherUpdate/next/";
/// Clave pública del actualizador (`tauri signer generate`). La pone GitHub Actions al compilar;
/// sin ella solo se usa `next.json`.
const UPDATER_PUBKEY: Option<&str> = option_env!("KERO_UPDATER_PUBKEY");

/// Lo que Next lee de un canal. El resto del archivo (plataformas, firmas) lo lee el plugin.
#[derive(Deserialize, Debug, Clone)]
struct ChannelFile {
    version: String,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    kero: ChannelExtra,
}

#[derive(Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct ChannelExtra {
    #[serde(default)]
    critical: bool,
    /// Página del Release, para quien no puede actualizar dentro de la app.
    #[serde(default)]
    page: Option<String>,
}

/// Actualización encontrada en la última comprobación: la instala `update_install`.
#[derive(Default)]
pub struct Pending(std::sync::Mutex<Option<Found>>);

#[derive(Clone, Debug)]
enum Found {
    Channel { channel: &'static str, raw: serde_json::Value, page: Option<String> },
    Legacy,
}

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
    /// `stable`, `beta` o `legacy` (`next.json`).
    pub channel: String,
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

/// Canales que se miran: Stable siempre; Beta si el usuario lo eligió.
fn channels(beta: bool) -> &'static [&'static str] {
    if beta {
        &["stable", "beta"]
    } else {
        &["stable"]
    }
}

fn semver(s: &str) -> Option<semver::Version> {
    semver::Version::parse(s.trim().trim_start_matches(['v', 'V'])).ok()
}

/// Notas para la ventana: una por línea, sin viñetas ni Markdown.
fn note_lines(notes: Option<&str>) -> Vec<String> {
    notes
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().trim_start_matches(['-', '*', '•']).trim().replace("**", "").replace('`', ""))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .take(8)
        .collect()
}

fn fetch_json(url: &str) -> Result<serde_json::Value, McError> {
    let mut body = String::new();
    get(url)?
        .into_reader()
        .take(1024 * 1024)
        .read_to_string(&mut body)
        .map_err(|e| net(e.to_string()))?;
    serde_json::from_str(&body).map_err(|_| net("El archivo de versión no es válido."))
}

/// La versión más nueva entre los canales, si es mayor que `current`. Un canal que no responde se
/// salta; `Err` solo si no respondió ninguno.
fn newest(
    files: Vec<(&'static str, Result<serde_json::Value, McError>)>,
    current: &str,
) -> Result<Option<(&'static str, serde_json::Value, ChannelFile)>, McError> {
    let current = semver(current).ok_or_else(|| net("Versión actual no válida."))?;
    let mut best: Option<(&'static str, serde_json::Value, ChannelFile, semver::Version)> = None;
    let mut last_err = None;
    let mut answered = false;
    for (channel, file) in files {
        let raw = match file {
            Ok(raw) => raw,
            Err(e) => {
                last_err = Some(e);
                continue;
            }
        };
        let Ok(parsed) = serde_json::from_value::<ChannelFile>(raw.clone()) else {
            last_err = Some(net("El archivo de versión no es válido."));
            continue;
        };
        let Some(v) = semver(&parsed.version) else {
            last_err = Some(net("La versión del canal no es válida."));
            continue;
        };
        answered = true;
        if v > current && best.as_ref().is_none_or(|b| v > b.3) {
            best = Some((channel, raw, parsed, v));
        }
    }
    match (answered, last_err) {
        (false, Some(e)) => Err(e),
        _ => Ok(best.map(|(c, raw, f, _)| (c, raw, f))),
    }
}

fn beta_wanted<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    app.try_state::<crate::Prefs>()
        .and_then(|p| p.0.as_deref().and_then(|f| kero_prefs::load(f).ok().flatten()))
        .is_some_and(|p| p.beta_updates)
}

fn legacy_check(current: &str) -> Result<Option<UpdateInfo>, McError> {
    let r = remote()?;
    if parse_version(&r.version_mas_reciente).is_none() {
        return Err(net("El archivo de versión no es válido."));
    }
    Ok(newer(&r.version_mas_reciente, current).then(|| UpdateInfo {
        current: current.to_owned(),
        version: r.version_mas_reciente,
        critical: r.es_critica,
        notes: r.notas,
        channel: "legacy".into(),
    }))
}

/// `None` si no hay una versión nueva; los errores llegan a la interfaz para reintentar.
#[tauri::command]
pub async fn update_check<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Result<Option<UpdateInfo>, McError> {
    let current = env!("CARGO_PKG_VERSION").to_owned();
    let beta = beta_wanted(&app);
    let found = tauri::async_runtime::spawn_blocking(move || {
        if UPDATER_PUBKEY.is_some_and(|k| !k.trim().is_empty()) {
            let files = channels(beta)
                .iter()
                .map(|c| (*c, fetch_json(&format!("{CHANNELS}{c}.json"))))
                .collect();
            if let Ok(found) = newest(files, &current) {
                return Ok(found.map(|(channel, raw, f)| {
                    let info = UpdateInfo {
                        current: current.clone(),
                        version: f.version.clone(),
                        critical: f.kero.critical,
                        notes: note_lines(f.notes.as_deref()),
                        channel: channel.into(),
                    };
                    (info, Found::Channel { channel, raw, page: f.kero.page })
                }));
            }
        }
        // Compilado sin la clave, o los canales no responden.
        legacy_check(&current).map(|info| info.map(|i| (i, Found::Legacy)))
    })
    .await
    .map_err(|_| net("La comprobación de actualizaciones terminó de forma inesperada."))??;
    let Some(found) = found else { return Ok(None) };
    if let Some(p) = app.try_state::<Pending>() {
        *p.0.lock().unwrap() = Some(found.1);
    }
    Ok(Some(found.0))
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

/// ¿Se puede instalar dentro de la app? Solo el `-setup.exe` de Windows y el AppImage de Linux
/// (y en Linux, solo si Next se está ejecutando como AppImage: si no, se pisaría otro archivo).
fn installs_in_app<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    use tauri::utils::{config::BundleType, platform::bundle_type};
    match bundle_type() {
        Some(BundleType::Nsis) => cfg!(windows),
        #[cfg(target_os = "linux")]
        Some(BundleType::AppImage) => app.env().appimage.is_some(),
        _ => {
            let _ = app;
            false
        }
    }
}

fn plugin_error(e: tauri_plugin_updater::Error) -> McError {
    use tauri_plugin_updater::Error as E;
    match e {
        E::Minisign(_) | E::SignatureUtf8(_) | E::Base64(_) | E::MissingSignedVersion | E::SignedVersionMismatch { .. } => {
            McError::new(McErrorCode::DownloadCorrupt, "La firma de la actualización no es válida. No se instala.")
        }
        E::Reqwest(e) => net(format!("No se pudo descargar la actualización: {e}")),
        e => McError::new(McErrorCode::Io, format!("No se pudo actualizar: {e}")),
    }
}

/// Instala la actualización encontrada por `update_check`. En Windows se cierra Next y abre el
/// instalador (que vuelve a abrirlo); en Linux se cambia el AppImage y se reinicia. Donde no se
/// puede dentro de la app, abre la página de la versión y devuelve `true`.
#[tauri::command]
pub async fn update_install<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Result<bool, McError> {
    // Las dependencias pueden activar varios proveedores: Rustls no elige uno automáticamente.
    ensure_tls_provider();
    let found = app.try_state::<Pending>().and_then(|p| p.0.lock().unwrap().clone());
    let Some(Found::Channel { channel, raw, page }) = found else {
        return legacy_install(app).await;
    };
    if !installs_in_app(&app) {
        let page = page
            .as_deref()
            .filter(|p| p.starts_with("https://github.com/"))
            .ok_or_else(|| net("El archivo de versión no es válido."))?
            .to_owned();
        return crate::personal::open_url(&page).map(|_| true);
    }
    // Al terminar se cierra Next: no puede ser a media descarga ni con una partida abierta.
    crate::not_busy(&app)?;
    let endpoint = url::Url::parse(&format!("{CHANNELS}{channel}.json")).map_err(|e| net(e.to_string()))?;
    let mut update = app
        .updater_builder()
        .pubkey(UPDATER_PUBKEY.unwrap_or_default())
        .endpoints(vec![endpoint])
        .map_err(plugin_error)?
        .build()
        .map_err(plugin_error)?
        // Aunque el archivo no va firmado, la firma lleva la versión: no se cuela una vieja.
        .restore_update(raw)
        .map_err(plugin_error)?
        .ok_or_else(|| McError::new(McErrorCode::Rejected, "Ya tienes la última versión."))?;
    if !host_ok(update.download_url.as_str()) {
        return Err(net(format!("Servidor no permitido: {}", update.download_url)));
    }
    update.timeout = Some(Duration::from_secs(300));
    let bytes = update.download(|_, _| {}, || {}).await.map_err(plugin_error)?;
    // Pudo empezar algo mientras bajaba.
    crate::not_busy(&app)?;
    update.install(bytes).map_err(plugin_error)?;
    // Windows ya cerró Next dentro de `install`; en Linux hay que reiniciar.
    app.restart();
}

/// `next.json` (0.1.x): en Windows baja el instalador, lo comprueba, lo abre y cierra Next. Solo
/// tiene el instalador de Windows: en Linux y macOS abre la página de la versión y devuelve `true`.
async fn legacy_install<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Result<bool, McError> {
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
    fn proveedor_tls_disponible_e_inicializacion_repetible() {
        ensure_tls_provider();
        let first = rustls::crypto::CryptoProvider::get_default().unwrap();
        ensure_tls_provider();
        assert!(std::sync::Arc::ptr_eq(first, rustls::crypto::CryptoProvider::get_default().unwrap()));
    }

    fn file(v: &str) -> Result<serde_json::Value, McError> {
        Ok(serde_json::json!({ "version": v, "notes": "- **Uno**\n## Título\n- `dos`", "platforms": {} }))
    }

    #[test]
    fn elige_la_version_mas_nueva_de_los_canales() {
        let pick = |files, current| newest(files, current).unwrap().map(|(c, _, f)| (c, f.version));
        assert_eq!(pick(vec![("stable", file("0.2.0")), ("beta", file("0.3.0-beta.1"))], "0.1.5"), Some(("beta", "0.3.0-beta.1".into())));
        // Una beta de la misma versión es anterior a la estable.
        assert_eq!(pick(vec![("stable", file("0.2.0")), ("beta", file("0.2.0-beta.3"))], "0.1.5"), Some(("stable", "0.2.0".into())));
        assert_eq!(pick(vec![("stable", file("0.2.0"))], "0.2.0-beta.3"), Some(("stable", "0.2.0".into())));
        // Nunca hacia atrás, ni con la misma.
        assert_eq!(pick(vec![("stable", file("0.1.5")), ("beta", file("0.1.4"))], "0.1.5"), None);
        // Un canal caído o roto no impide ver el otro.
        let caido = Err(McError::new(McErrorCode::Network, "x"));
        assert_eq!(pick(vec![("stable", caido), ("beta", file("0.2.0-beta.1"))], "0.1.5"), Some(("beta", "0.2.0-beta.1".into())));
        assert!(newest(vec![("stable", Ok(serde_json::json!({"x": 1}))), ("beta", file("basura"))], "0.1.5").is_err());
        // Si no respondió ninguno, es un error (se mira `next.json`).
        let caido = || Err(McError::new(McErrorCode::Network, "x"));
        assert!(newest(vec![("stable", caido()), ("beta", caido())], "0.1.5").is_err());
    }

    #[test]
    fn canales_y_notas() {
        assert_eq!(channels(false), ["stable"]);
        assert_eq!(channels(true), ["stable", "beta"]);
        assert_eq!(note_lines(Some("- **Uno**\n## Título\n\n- `dos`")), ["Uno", "dos"]);
        assert!(note_lines(None).is_empty());
    }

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
