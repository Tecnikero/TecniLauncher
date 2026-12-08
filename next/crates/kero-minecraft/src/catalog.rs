//! Listas para los selectores del formulario de perfil, igual que el WPF: versiones de Minecraft
//! (Mojang) y versiones de cada loader para una versión de Minecraft (servidores oficiales de
//! Fabric, Quilt, Forge y NeoForge). Solo lectura de metadatos públicos: no instala nada.

use serde::Deserialize;

use crate::error::{McError, McErrorCode};
use crate::meta::{VersionManifest, VERSION_MANIFEST_URL};
use crate::net::{Cancel, Fetcher};

const MAX_LIST_BYTES: u64 = 16 * 1024 * 1024;

pub const FABRIC_META: &str = "https://meta.fabricmc.net/v2/versions/loader/";
pub const QUILT_META: &str = "https://meta.quiltmc.org/v3/versions/loader/";
pub const FORGE_METADATA: &str =
    "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml";
pub const NEOFORGE_METADATA: &str =
    "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml";

/// Versión de Minecraft para el selector.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameVersion {
    pub id: String,
    /// `release`, `snapshot`, `old_beta`…
    pub kind: String,
}

/// Loaders con lista de versiones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CatalogLoader {
    Fabric,
    Quilt,
    Forge,
    Neoforge,
}

fn get(fetcher: &dyn Fetcher, url: &str) -> Result<Vec<u8>, McError> {
    let mut buf = Vec::new();
    fetcher.fetch(url, MAX_LIST_BYTES, &mut buf, &Cancel::new())?;
    Ok(buf)
}

fn bad(what: &str) -> McError {
    McError::new(
        McErrorCode::DownloadCorrupt,
        format!("La lista de versiones de {what} no se pudo leer."),
    )
}

/// Versiones de Minecraft en el orden de Mojang (la más nueva primero). Sin `snapshots`, solo
/// las *release*, como el WPF con «Mostrar snapshots» desactivado.
pub fn minecraft_versions(
    fetcher: &dyn Fetcher,
    snapshots: bool,
) -> Result<Vec<GameVersion>, McError> {
    let m: VersionManifest =
        serde_json::from_slice(&get(fetcher, VERSION_MANIFEST_URL)?).map_err(|_| bad("Mojang"))?;
    Ok(m.versions
        .into_iter()
        .filter(|v| snapshots || v.kind == "release")
        .map(|v| GameVersion {
            id: v.id,
            kind: v.kind,
        })
        .collect())
}

/// Versiones del loader para `minecraft`, la más nueva primero. Vacía si no hay ninguna.
pub fn loader_versions(
    fetcher: &dyn Fetcher,
    loader: CatalogLoader,
    minecraft: &str,
) -> Result<Vec<String>, McError> {
    crate::install::validate_version_id(minecraft)?;
    match loader {
        CatalogLoader::Fabric => meta_list(fetcher, FABRIC_META, minecraft, "Fabric"),
        CatalogLoader::Quilt => meta_list(fetcher, QUILT_META, minecraft, "Quilt"),
        CatalogLoader::Forge => {
            let xml = get(fetcher, FORGE_METADATA)?;
            let prefix = format!("{minecraft}-");
            let mut v: Vec<String> = maven_versions(&xml)
                .into_iter()
                .filter_map(|s| s.strip_prefix(&prefix).map(str::to_owned))
                .collect();
            sort_desc(&mut v);
            Ok(v)
        }
        CatalogLoader::Neoforge => {
            let xml = get(fetcher, NEOFORGE_METADATA)?;
            let prefix = neoforge_prefix(minecraft);
            let mut v: Vec<String> = maven_versions(&xml)
                .into_iter()
                .filter(|s| s.starts_with(&prefix))
                .collect();
            sort_desc(&mut v);
            Ok(v)
        }
    }
}

#[derive(Deserialize)]
struct MetaEntry {
    loader: MetaLoader,
}
#[derive(Deserialize)]
struct MetaLoader {
    version: String,
}

/// Fabric y Quilt: `[{ "loader": { "version": … } }, …]`.
fn meta_list(
    fetcher: &dyn Fetcher,
    base: &str,
    minecraft: &str,
    what: &str,
) -> Result<Vec<String>, McError> {
    let bytes = match get(fetcher, &format!("{base}{minecraft}")) {
        Ok(b) => b,
        // Versión que el loader no soporta: responde 400/404.
        Err(e) if e.code == McErrorCode::Network && e.message.contains("respondió 4") => {
            return Ok(Vec::new())
        }
        Err(e) => return Err(e),
    };
    let list: Vec<MetaEntry> = serde_json::from_slice(&bytes).map_err(|_| bad(what))?;
    let mut v: Vec<String> = list.into_iter().map(|e| e.loader.version).collect();
    sort_desc(&mut v);
    Ok(v)
}

/// Prefijo de NeoForge: `1.21.1` → `21.1.`, `1.21` → `21.0.`, `26.1` → `26.1.0.`,
/// `26.1.2` → `26.1.2.`.
pub fn neoforge_prefix(minecraft: &str) -> String {
    let mut parts: Vec<&str> = minecraft.split('.').collect();
    if parts.first() == Some(&"1") {
        parts.remove(0);
        if parts.len() == 1 {
            parts.push("0");
        }
    } else if parts.len() == 2 {
        parts.push("0");
    }
    format!("{}.", parts.join("."))
}

/// Contenido de cada `<version>…</version>` de un `maven-metadata.xml`.
fn maven_versions(xml: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(xml);
    let mut out = Vec::new();
    let mut rest = text.as_ref();
    while let Some(i) = rest.find("<version>") {
        rest = &rest[i + 9..];
        let Some(j) = rest.find("</version>") else {
            break;
        };
        let v = rest[..j].trim();
        if !v.is_empty() && v.len() <= 64 {
            out.push(v.to_owned());
        }
        rest = &rest[j..];
    }
    out
}

/// Compara por tramos numéricos (`52.1.21` > `52.1.9`); una versión con sufijo (`0.20.0-beta.9`)
/// va detrás de la final (`0.20.0`).
fn version_key(v: &str) -> Vec<(u8, u64, String)> {
    let mut k: Vec<(u8, u64, String)> = v
        .split(['.', '-', '+'])
        .map(|p| match p.parse::<u64>() {
            Ok(n) => (2, n, String::new()),
            Err(_) => (0, 0, p.to_owned()),
        })
        .collect();
    k.push((1, 0, String::new()));
    k
}

fn sort_desc(v: &mut [String]) {
    v.sort_by(|a, b| version_key(b).cmp(&version_key(a)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neoforge_prefixes() {
        assert_eq!(neoforge_prefix("1.21.1"), "21.1.");
        assert_eq!(neoforge_prefix("1.21"), "21.0.");
        assert_eq!(neoforge_prefix("26.1"), "26.1.0.");
        assert_eq!(neoforge_prefix("26.1.2"), "26.1.2.");
    }

    #[test]
    fn maven_list_and_order() {
        let xml = b"<metadata><versioning><versions><version>1.21.1-52.1.9</version>\
            <version>1.21.1-52.1.21</version><version>1.21-51.0.33</version>\
            <version>1.21.10-60.0.1</version></versions></versioning></metadata>";
        let mut v: Vec<String> = maven_versions(xml)
            .into_iter()
            .filter_map(|s| s.strip_prefix("1.21.1-").map(str::to_owned))
            .collect();
        sort_desc(&mut v);
        assert_eq!(v, ["52.1.21", "52.1.9"]);
        let mut q: Vec<String> = ["0.20.0-beta.9", "0.29.2", "0.20.0", "0.29.10"]
            .map(String::from)
            .to_vec();
        sort_desc(&mut q);
        assert_eq!(q, ["0.29.10", "0.29.2", "0.20.0", "0.20.0-beta.9"]);
    }
}
