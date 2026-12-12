//! Skins y capas de TecniStudio dentro del juego, con authlib-injector (como el WPF).
//!
//! El jar es el mismo archivo `Global/authlib-injector.jar` que usa el WPF y solo se acepta si su
//! SHA-256 coincide. Los datos del servidor se piden aquí y se pasan ya leídos al juego: si el
//! agente los pidiera él y el servidor no respondiera, cerraría Minecraft al abrir.

use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{McError, McErrorCode};
use crate::install::{write_atomic, Layout};
use crate::net::{Cancel, Fetcher};

/// Sitio oficial del proyecto. Es el mismo archivo que el de GitHub, sin redirecciones.
pub const JAR_URL: &str =
    "https://authlib-injector.yushi.moe/artifact/56/authlib-injector-1.2.8.jar";
const JAR_SHA256: &str = "9c7f4343e6c82034958ffb48c14a2cb0c85928be7283103ce17da00c6d5a7b10";
const JAR_NAME: &str = "authlib-injector.jar";
const MAX_JAR: u64 = 4 << 20;
const MAX_META: u64 = 64 << 10;

/// Argumentos de Java para que el juego use las skins de `api`. Van antes de la clase principal.
pub fn agent_args(
    layout: &Layout,
    api: &str,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
) -> Result<Vec<String>, McError> {
    let jar = ensure_jar(layout, fetcher, cancel)?;
    let mut meta = Vec::new();
    fetcher.fetch(api, MAX_META, &mut meta, cancel)?;
    let valid = serde_json::from_slice::<serde_json::Value>(&meta)
        .is_ok_and(|v| v["signaturePublickey"].is_string() && v["skinDomains"].is_array());
    if !valid {
        return Err(McError::new(
            McErrorCode::Network,
            "El servidor de skins respondió algo que no se entiende.",
        ));
    }
    Ok(vec![
        format!("-javaagent:{}={api}", jar.display()),
        format!("-Dauthlibinjector.yggdrasil.prefetched={}", base64(&meta)),
    ])
}

fn ensure_jar(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
) -> Result<PathBuf, McError> {
    let dest = layout.root().join(JAR_NAME);
    if jar_ok(&dest) {
        return Ok(dest);
    }
    let mut bytes = Vec::new();
    fetcher.fetch(JAR_URL, MAX_JAR, &mut bytes, cancel)?;
    if sha256(&bytes) != JAR_SHA256 {
        return Err(McError::new(
            McErrorCode::DownloadCorrupt,
            "authlib-injector no coincide con el archivo oficial.",
        ));
    }
    write_atomic(&dest, &bytes)?;
    Ok(dest)
}

fn jar_ok(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX_JAR)
        && fs::read(path).is_ok_and(|b| sha256(&b) == JAR_SHA256)
}

fn sha256(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = u32::from(c[0]) << 16
            | u32::from(*c.get(1).unwrap_or(&0)) << 8
            | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            out.push(if k <= c.len() {
                A[(n >> (18 - 6 * k) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Jar equivocado y datos correctos.
    struct Fake;
    impl Fetcher for Fake {
        fn fetch(&self, _: &str, _: u64, sink: &mut dyn Write, _: &Cancel) -> Result<(), McError> {
            sink.write_all(b"{}").unwrap();
            Ok(())
        }
    }

    #[test]
    fn base64_matches_known_values() {
        for (a, b) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg==")] {
            assert_eq!(base64(a.as_bytes()), b);
        }
    }

    #[test]
    fn a_jar_with_another_hash_is_rejected_and_not_saved() {
        let dir = std::env::temp_dir().join(format!("kero-authlib-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let e = agent_args(&Layout::at(&dir), "https://x", &Fake, &Cancel::new()).unwrap_err();
        assert_eq!(e.code, McErrorCode::DownloadCorrupt);
        assert!(!dir.join(JAR_NAME).exists());
        fs::remove_dir(&dir).unwrap();
    }

    /// Red y Java de verdad. Uso:
    /// `KERO_TEST_JAVA=<java> KERO_TEST_SKINS=<url> cargo test -p kero-minecraft -- --ignored real_agent`
    #[test]
    #[ignore = "necesita red y Java"]
    fn real_agent_loads_with_the_real_server() {
        let java = std::env::var("KERO_TEST_JAVA").unwrap();
        let api = std::env::var("KERO_TEST_SKINS").unwrap();
        // Con espacios y acentos, como puede ser una carpeta de usuario.
        let dir = std::env::temp_dir().join(format!("kero authlib ñ {}", std::process::id()));
        let layout = Layout::at(&dir);
        let net = crate::HttpFetcher::new();
        let args = agent_args(&layout, &api, &net, &Cancel::new()).unwrap();
        let out = std::process::Command::new(java)
            .args(&args)
            .args(["-Dauthlibinjector.debug", "ClaseQueNoExiste"])
            .current_dir(&dir)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stderr).into_owned()
            + &String::from_utf8_lossy(&out.stdout);
        println!("{text}");
        assert!(text.contains("Prefetched metadata detected"), "{text}");
        assert!(text.contains("Loaded metadata") || text.contains("TecniStudio"), "{text}");
        assert!(text.contains("ClaseQueNoExiste"), "el agente cortó el arranque: {text}");
        fs::remove_file(dir.join(JAR_NAME)).unwrap();
        let _ = fs::remove_file(dir.join("authlib-injector.log"));
        let _ = fs::remove_dir(&dir);
    }
}
