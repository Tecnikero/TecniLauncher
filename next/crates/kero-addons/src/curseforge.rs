//! CurseForge (como `CurseForgeAPI` del WPF). Necesita la clave de la API, que se pasa al compilar
//! con `KERO_CURSEFORGE_API_KEY` ([`API_KEY`]); sin ella CurseForge no está disponible.
//!
//! Los autores pueden bloquear la descarga desde launchers (`downloadUrl` vacío): esos archivos no
//! se instalan y se avisa de que hay que bajarlos a mano.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::time::Duration;

use kero_minecraft::{McError, McErrorCode};
use serde_json::{json, Value};

use crate::{enc, parse, s, Api, Hit, Kind, Known, Local, Target, Version};

pub const BASE: &str = "https://api.curseforge.com/v1";
const GAME_ID: u32 = 432;
/// Clave de la API incluida al compilar, o `None`.
pub const API_KEY: Option<&str> = option_env!("KERO_CURSEFORGE_API_KEY");

/// ¿Esta compilación puede usar CurseForge?
pub fn available() -> bool {
    API_KEY.map_or(false, |k| !k.trim().is_empty())
}

fn class_id(k: Kind) -> u32 {
    match k {
        Kind::Mod => 6,
        Kind::Resourcepack => 12,
        Kind::Shader => 6552,
    }
}

fn loader_type(l: &str) -> Option<u32> {
    match l.to_ascii_lowercase().as_str() {
        "forge" => Some(1),
        "fabric" => Some(4),
        "quilt" => Some(5),
        "neoforge" => Some(6),
        _ => None,
    }
}

/// API real de CurseForge (solo `https://api.curseforge.com`, con la cabecera `x-api-key`).
pub struct CurseHttp {
    agent: ureq::Agent,
    key: String,
}

impl CurseHttp {
    /// `None` si no hay clave.
    pub fn new(key: Option<&str>) -> Option<Self> {
        let key = key.map(str::trim).filter(|k| !k.is_empty())?.to_owned();
        Some(Self {
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(15))
                .timeout_read(Duration::from_secs(30))
                .redirects(0)
                .user_agent(concat!("KeroLauncherNext/", env!("CARGO_PKG_VERSION")))
                .build(),
            key,
        })
    }

    fn read(res: Result<ureq::Response, ureq::Error>) -> Result<Vec<u8>, McError> {
        let resp = res.map_err(|e| {
            let d = match e {
                ureq::Error::Status(403, _) => "rechazó la clave de la API".to_owned(),
                ureq::Error::Status(c, _) => format!("respondió {c}"),
                ureq::Error::Transport(t) => t.kind().to_string(),
            };
            McError::new(McErrorCode::Network, format!("CurseForge {d}."))
        })?;
        let mut buf = Vec::new();
        resp.into_reader()
            .take(16 * 1024 * 1024)
            .read_to_end(&mut buf)
            .map_err(|e| {
                McError::new(
                    McErrorCode::Network,
                    format!("Se cortó la respuesta de CurseForge: {e}"),
                )
            })?;
        Ok(buf)
    }
}

fn check(url: &str) -> Result<(), McError> {
    if url.starts_with("https://api.curseforge.com/") {
        Ok(())
    } else {
        Err(McError::new(
            McErrorCode::Rejected,
            "Solo se habla con api.curseforge.com.",
        ))
    }
}

impl Api for CurseHttp {
    fn rescue_api(&self) -> Option<Box<dyn Api>> {
        Some(Box::new(crate::ModrinthHttp::new()))
    }
    fn get(&self, url: &str) -> Result<Vec<u8>, McError> {
        check(url)?;
        Self::read(
            self.agent
                .get(url)
                .set("x-api-key", &self.key)
                .set("Accept", "application/json")
                .call(),
        )
    }
    fn post_json(&self, url: &str, body: &Value) -> Result<Vec<u8>, McError> {
        check(url)?;
        Self::read(
            self.agent
                .post(url)
                .set("x-api-key", &self.key)
                .set("Accept", "application/json")
                .set("Content-Type", "application/json")
                .send_string(&body.to_string()),
        )
    }
}

fn data(bytes: &[u8]) -> Result<Value, McError> {
    Ok(parse(bytes)?.get("data").cloned().unwrap_or(Value::Null))
}

fn num(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

fn icon(m: &Value) -> Option<String> {
    let l = m.get("logo")?;
    Some(s(l, "thumbnailUrl"))
        .filter(|u| !u.is_empty())
        .or_else(|| Some(s(l, "url")))
        .filter(|u| u.starts_with("https://"))
}

pub(crate) fn search(
    api: &dyn Api,
    t: &Target,
    loader: Option<&str>,
    query: &str,
    offset: u32,
    limit: u32,
) -> Result<Vec<Hit>, McError> {
    let limit = limit.clamp(1, 50).min(10_000u32.saturating_sub(offset));
    if limit == 0 {
        return Ok(vec![]);
    }
    let mut url = format!(
        "{BASE}/mods/search?gameId={GAME_ID}&classId={}&sortField=2&sortOrder=desc&index={offset}&pageSize={limit}&gameVersion={}",
        class_id(t.kind),
        enc(t.minecraft)
    );
    if !query.trim().is_empty() {
        url += &format!("&searchFilter={}", enc(query.trim()));
    }
    if let Some(lt) = loader.and_then(loader_type) {
        url += &format!("&modLoaderType={lt}");
    }
    Ok(data(&api.get(&url)?)?
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| Hit {
            project_id: num(m, "id").to_string(),
            slug: s(m, "slug"),
            title: s(m, "name"),
            description: s(m, "summary"),
            author: m
                .get("authors")
                .and_then(|a| a.get(0))
                .map(|a| s(a, "name"))
                .unwrap_or_default(),
            icon_url: icon(m),
            downloads: num(m, "downloadCount"),
            categories: vec![],
        })
        .filter(|h| h.project_id != "0")
        .collect())
}

fn sha1_of(f: &Value) -> String {
    f.get("hashes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|h| num(h, "algo") == 1)
        .map(|h| s(h, "value").to_ascii_lowercase())
        .unwrap_or_default()
}

fn parse_file(f: &Value) -> Option<Version> {
    let filename = s(f, "fileName");
    if filename.is_empty() {
        return None;
    }
    Some(Version {
        project_id: num(f, "modId").to_string(),
        version_id: num(f, "id").to_string(),
        name: Some(s(f, "displayName"))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| filename.clone()),
        version_type: match num(f, "releaseType") {
            2 => "beta",
            3 => "alpha",
            _ => "release",
        }
        .into(),
        url: s(f, "downloadUrl"),
        sha1: sha1_of(f),
        filename,
        required: f
            .get("dependencies")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|d| num(d, "relationType") == 3)
            .map(|d| num(d, "modId"))
            .filter(|id| *id > 0)
            .map(|id| (Some(id.to_string()), None))
            .collect(),
    })
}

/// Archivos descargables, el más nuevo primero, y si había alguno bloqueado por su autor.
pub(crate) fn versions(
    api: &dyn Api,
    t: &Target,
    loader: Option<&str>,
    project_id: &str,
) -> Result<(Vec<Version>, bool), McError> {
    let mut url = format!(
        "{BASE}/mods/{}/files?pageSize=50&gameVersion={}",
        enc(project_id),
        enc(t.minecraft)
    );
    if let Some(lt) = loader.and_then(loader_type) {
        url += &format!("&modLoaderType={lt}");
    }
    let mut files: Vec<Value> = data(&api.get(&url)?)?
        .as_array()
        .cloned()
        .unwrap_or_default();
    files.retain(|f| f.get("isServerPack").and_then(Value::as_bool) != Some(true));
    // Fechas ISO 8601: el orden de texto es el orden de tiempo.
    files.sort_by(|a, b| s(b, "fileDate").cmp(&s(a, "fileDate")));
    let mut blocked = false;
    let mut all: Vec<Version> = files.iter().filter_map(parse_file).collect();
    rescue(api.rescue_api().as_deref(), &mut all);
    let list = all
        .into_iter()
        .filter(|v| {
            let ok = !v.url.is_empty();
            blocked |= !ok;
            ok
        })
        .collect();
    Ok((list, blocked))
}

pub(crate) fn version_by_id(
    api: &dyn Api,
    project_id: &str,
    file_id: &str,
) -> Result<Option<Version>, McError> {
    let mut v: Vec<Version> = parse_file(&data(&api.get(&format!(
        "{BASE}/mods/{}/files/{}",
        enc(project_id),
        enc(file_id)
    ))?)?)
    .into_iter()
    .collect();
    rescue(api.rescue_api().as_deref(), &mut v);
    Ok(v.pop())
}

/// Archivos bloqueados por su autor (`downloadUrl` vacío): si el mismo archivo (mismo sha1) está
/// en Modrinth, se baja de allí. Se sigue comprobando el sha1 al descargar.
pub(crate) fn rescue(mr: Option<&dyn Api>, list: &mut [Version]) {
    let Some(mr) = mr else { return };
    let hashes: Vec<String> = list
        .iter()
        .filter(|v| v.url.is_empty())
        .map(|v| v.sha1.clone())
        .collect();
    let found = modrinth_urls(mr, &hashes);
    for v in list.iter_mut().filter(|v| v.url.is_empty()) {
        if let Some(u) = found.get(&v.sha1.to_ascii_lowercase()) {
            v.url = u.clone();
        }
    }
}

/// Dónde está en Modrinth cada archivo, por su sha1 (en minúsculas). Los que no están, o si
/// Modrinth no responde, simplemente no salen.
pub fn modrinth_urls(mr: &dyn Api, sha1s: &[String]) -> BTreeMap<String, String> {
    let hashes: Vec<String> = sha1s
        .iter()
        .filter(|h| h.len() == 40)
        .map(|h| h.to_ascii_lowercase())
        .collect();
    let mut out = BTreeMap::new();
    for chunk in hashes.chunks(200) {
        let Ok(found) = mr
            .post_json(
                &format!("{}/version_files", crate::API),
                &json!({ "hashes": chunk, "algorithm": "sha1" }),
            )
            .and_then(|b| parse(&b))
        else {
            continue;
        };
        for h in chunk {
            let url = found
                .get(h)
                .and_then(|x| x.get("files"))
                .and_then(Value::as_array)
                .and_then(|fs| {
                    fs.iter().find(|f| {
                        f.get("hashes")
                            .and_then(|x| x.get("sha1"))
                            .and_then(Value::as_str)
                            .is_some_and(|x| x.eq_ignore_ascii_case(h))
                    })
                })
                .map(|f| s(f, "url"));
            if let Some(u) = url.filter(|u| u.starts_with("https://cdn.modrinth.com/")) {
                out.insert(h.clone(), u);
            }
        }
    }
    out
}

pub(crate) fn title_of(api: &dyn Api, project_id: &str) -> String {
    api.get(&format!("{BASE}/mods/{}", enc(project_id)))
        .ok()
        .and_then(|b| data(&b).ok())
        .map(|v| s(&v, "name"))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| project_id.to_owned())
}

/// Huella de CurseForge: MurmurHash2 (semilla 1) sin los bytes 9, 10, 13 y 32.
pub fn fingerprint(bytes: &[u8]) -> u32 {
    let buf: Vec<u8> = bytes
        .iter()
        .copied()
        .filter(|b| !matches!(b, 9 | 10 | 13 | 32))
        .collect();
    const M: u32 = 0x5bd1_e995;
    let len = buf.len();
    let mut h: u32 = 1 ^ (len as u32);
    let mut chunks = buf.chunks_exact(4);
    for c in &mut chunks {
        let mut k = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        k = k.wrapping_mul(M);
        k ^= k >> 24;
        k = k.wrapping_mul(M);
        h = h.wrapping_mul(M) ^ k;
    }
    let r = chunks.remainder();
    if r.len() >= 3 {
        h ^= (r[2] as u32) << 16;
    }
    if r.len() >= 2 {
        h ^= (r[1] as u32) << 8;
    }
    if !r.is_empty() {
        h ^= r[0] as u32;
        h = h.wrapping_mul(M);
    }
    h ^= h >> 13;
    h = h.wrapping_mul(M);
    h ^ (h >> 15)
}

/// Identifica archivos por su huella en CurseForge. Devuelve archivo → proyecto.
pub fn identify(api: &dyn Api, files: &[Local]) -> Result<BTreeMap<String, Known>, McError> {
    let mut by_fp = BTreeMap::new();
    for f in files {
        if let Ok(b) = fs::read(&f.path) {
            by_fp.insert(fingerprint(&b) as u64, f.file.clone());
        }
    }
    if by_fp.is_empty() {
        return Ok(BTreeMap::new());
    }
    let fps: Vec<u64> = by_fp.keys().copied().collect();
    let d = data(&api.post_json(
        &format!("{BASE}/fingerprints/{GAME_ID}"),
        &json!({ "fingerprints": fps }),
    )?)?;
    let mut file_mod = BTreeMap::new();
    for m in d
        .get("exactMatches")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let fp = m
            .get("file")
            .map(|f| num(f, "fileFingerprint"))
            .unwrap_or(0);
        if let (Some(file), id) = (by_fp.get(&fp), num(m, "id")) {
            if id > 0 {
                let fid = m.get("file").map(|f| num(f, "id")).unwrap_or(0);
                file_mod.insert(file.clone(), (id, fid));
            }
        }
    }
    let ids: Vec<u64> = {
        let mut v: Vec<u64> = file_mod.values().map(|(id, _)| *id).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let mut info = BTreeMap::new();
    for chunk in ids.chunks(200) {
        if let Ok(b) = api.post_json(&format!("{BASE}/mods"), &json!({ "modIds": chunk })) {
            for m in data(&b)?.as_array().into_iter().flatten() {
                info.insert(num(m, "id"), (s(m, "name"), icon(m)));
            }
        }
    }
    Ok(file_mod
        .into_iter()
        .map(|(file, (id, fid))| {
            let (title, icon_url) = info
                .get(&id)
                .cloned()
                .unwrap_or_else(|| (file.clone(), None));
            (
                file,
                Known {
                    project_id: id.to_string(),
                    version_id: fid.to_string(),
                    title,
                    icon_url,
                },
            )
        })
        .collect())
}

#[cfg(test)]
mod rescue_tests {
    use super::*;

    struct Mr;
    impl Api for Mr {
        fn get(&self, _: &str) -> Result<Vec<u8>, McError> {
            unreachable!()
        }
        fn post_json(&self, _: &str, _: &Value) -> Result<Vec<u8>, McError> {
            let h = "a".repeat(40);
            Ok(json!({ h.clone(): { "files": [
                { "hashes": { "sha1": h }, "url": "https://cdn.modrinth.com/data/x/m.jar" }
            ] } })
            .to_string()
            .into_bytes())
        }
    }

    fn v(sha1: &str, url: &str) -> Version {
        Version {
            project_id: "1".into(),
            version_id: "2".into(),
            name: "m".into(),
            version_type: "release".into(),
            filename: "m.jar".into(),
            url: url.into(),
            sha1: sha1.into(),
            required: vec![],
        }
    }

    #[test]
    fn un_bloqueado_se_baja_de_modrinth_por_su_sha1() {
        let mut l = vec![v(&"a".repeat(40), ""), v(&"b".repeat(40), ""), v("c", "https://edge.forgecdn.net/x.jar")];
        rescue(Some(&Mr), &mut l);
        assert_eq!(l[0].url, "https://cdn.modrinth.com/data/x/m.jar");
        assert!(l[1].url.is_empty());
        assert_eq!(l[2].url, "https://edge.forgecdn.net/x.jar");
        let mut l = vec![v(&"a".repeat(40), "")];
        rescue(None, &mut l);
        assert!(l[0].url.is_empty());
    }
}
