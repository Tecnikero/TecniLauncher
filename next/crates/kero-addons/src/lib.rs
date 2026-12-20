//! Complementos: mods, texturas y shaders de **Modrinth** en la carpeta de un perfil, como la
//! pestaña Complementos del WPF (`ModrinthAPI` y `DescargarModYDependencias`). CurseForge llegará
//! en otra fase.
//!
//! - [`search`]: busca según la versión de Minecraft y el loader del perfil (Quilt también ve los
//!   mods de Fabric).
//! - [`install`]: elige la última versión estable (o la última si no hay estable), resuelve las
//!   dependencias obligatorias (máx. 50) y descarga solo de `cdn.modrinth.com`, comprobando el
//!   sha1. Nunca escribe fuera de la carpeta del tipo (`mods`, `resourcepacks`, `shaderpacks`).
//! - [`list_installed`], [`identify`], [`set_enabled`] y [`remove`]: pestaña Instalados. Desactivar
//!   añade `.disabled` al nombre, como el WPF.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use kero_minecraft::{Cancel, Fetcher, McError, McErrorCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

pub mod curseforge;

/// De dónde sale el complemento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Modrinth,
    Curseforge,
}

pub const API: &str = "https://api.modrinth.com/v2";
const DISABLED: &str = ".disabled";
const MAX_FILE: u64 = 512 * 1024 * 1024;
const MAX_DEPS: usize = 50;

/// Tipo de complemento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Mod,
    Resourcepack,
    Shader,
}

impl Kind {
    pub fn folder(self) -> &'static str {
        match self {
            Kind::Mod => "mods",
            Kind::Resourcepack => "resourcepacks",
            Kind::Shader => "shaderpacks",
        }
    }
    fn project_type(self) -> &'static str {
        match self {
            Kind::Mod => "mod",
            Kind::Resourcepack => "resourcepack",
            Kind::Shader => "shader",
        }
    }
    fn ext(self) -> &'static str {
        match self {
            Kind::Mod => ".jar",
            _ => ".zip",
        }
    }
    /// Categorías de Modrinth que ofrece el filtro (las mismas que el WPF).
    pub fn categories(self) -> &'static [&'static str] {
        match self {
            Kind::Resourcepack => &[
                "vanilla-like",
                "realistic",
                "simplistic",
                "themed",
                "cursed",
                "decoration",
                "combat",
                "tweaks",
                "utility",
                "16x",
                "32x",
                "64x",
                "128x",
                "256x",
                "512x+",
            ],
            Kind::Shader => &[
                "vanilla-like",
                "realistic",
                "semi-realistic",
                "cartoon",
                "fantasy",
                "cursed",
                "atmosphere",
                "bloom",
                "colored-lighting",
                "foliage",
                "path-tracing",
                "pbr",
                "reflections",
                "shadows",
            ],
            Kind::Mod => &[
                "adventure",
                "cursed",
                "decoration",
                "economy",
                "equipment",
                "food",
                "game-mechanics",
                "library",
                "magic",
                "management",
                "minigame",
                "mobs",
                "optimization",
                "social",
                "storage",
                "technology",
                "transportation",
                "utility",
                "worldgen",
            ],
        }
    }
}

/// Peticiones a la API de Modrinth; en las pruebas se sustituye por una falsa.
pub trait Api: Send + Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>, McError>;
    fn post_json(&self, url: &str, body: &Value) -> Result<Vec<u8>, McError>;
    /// Modrinth, para buscar por hash los archivos de CurseForge con descarga bloqueada (como el
    /// WPF). `None` = no se buscan (las APIs falsas de las pruebas).
    fn rescue_api(&self) -> Option<Box<dyn Api>> {
        None
    }
}

/// API real (solo `https://api.modrinth.com`).
pub struct ModrinthHttp {
    agent: ureq::Agent,
}

impl Default for ModrinthHttp {
    fn default() -> Self {
        Self::new()
    }
}

impl ModrinthHttp {
    pub fn new() -> Self {
        Self {
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(15))
                .timeout_read(Duration::from_secs(30))
                .redirects(0)
                .user_agent(concat!(
                    "TecniStudio/KeroLauncherNext/",
                    env!("CARGO_PKG_VERSION")
                ))
                .build(),
        }
    }

    fn read(res: Result<ureq::Response, ureq::Error>) -> Result<Vec<u8>, McError> {
        let resp = res.map_err(|e| {
            let d = match e {
                ureq::Error::Status(429, _) => {
                    "pide esperar un poco (demasiadas peticiones)".into()
                }
                ureq::Error::Status(c, _) => format!("respondió {c}"),
                ureq::Error::Transport(t) => t.kind().to_string(),
            };
            McError::new(
                McErrorCode::Network,
                format!("Modrinth no respondió bien: {d}."),
            )
        })?;
        let mut buf = Vec::new();
        resp.into_reader()
            .take(16 * 1024 * 1024)
            .read_to_end(&mut buf)
            .map_err(|e| {
                McError::new(
                    McErrorCode::Network,
                    format!("Se cortó la respuesta de Modrinth: {e}"),
                )
            })?;
        Ok(buf)
    }
}

fn check_api(url: &str) -> Result<(), McError> {
    if url.starts_with("https://api.modrinth.com/") {
        Ok(())
    } else {
        Err(McError::new(
            McErrorCode::Rejected,
            "Solo se habla con api.modrinth.com.",
        ))
    }
}

impl Api for ModrinthHttp {
    fn get(&self, url: &str) -> Result<Vec<u8>, McError> {
        check_api(url)?;
        Self::read(self.agent.get(url).call())
    }
    fn post_json(&self, url: &str, body: &Value) -> Result<Vec<u8>, McError> {
        check_api(url)?;
        Self::read(
            self.agent
                .post(url)
                .set("Content-Type", "application/json")
                .send_string(&body.to_string()),
        )
    }
}

fn enc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

fn parse(bytes: &[u8]) -> Result<Value, McError> {
    serde_json::from_slice(bytes)
        .map_err(|_| McError::new(McErrorCode::Network, "Respuesta no válida de Modrinth."))
}

fn s(v: &Value, k: &str) -> String {
    v.get(k)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Loaders cuyos mods sirven: Quilt también carga los de Fabric.
fn loaders(loader: &str) -> Vec<String> {
    let l = loader.trim().to_ascii_lowercase();
    if l == "quilt" {
        vec!["quilt".into(), "fabric".into()]
    } else {
        vec![l]
    }
}

/// Resultado de búsqueda.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub icon_url: Option<String>,
    pub downloads: u64,
    pub categories: Vec<String>,
}

/// Lo que define dónde y para qué se busca o instala.
#[derive(Debug, Clone)]
pub struct Target<'a> {
    pub kind: Kind,
    pub minecraft: &'a str,
    /// Solo para mods (`fabric`, `quilt`, `forge`, `neoforge`).
    pub loader: Option<&'a str>,
}

impl Target<'_> {
    fn mod_loader(&self) -> Result<Option<&str>, McError> {
        if self.kind != Kind::Mod {
            return Ok(None);
        }
        match self
            .loader
            .map(str::trim)
            .filter(|l| !l.is_empty() && *l != "vanilla")
        {
            Some(l) => Ok(Some(l)),
            None => Err(McError::new(
                McErrorCode::NotPlayable,
                "Este perfil es Vanilla: los mods necesitan Fabric, Quilt, Forge o NeoForge.",
            )),
        }
    }
}

/// Busca. Sin texto ordena por descargas. `category` solo se usa en Modrinth.
pub fn search(
    api: &dyn Api,
    src: Source,
    t: &Target,
    query: &str,
    category: Option<&str>,
    offset: u32,
    limit: u32,
) -> Result<Vec<Hit>, McError> {
    match src {
        Source::Modrinth => mr_search(api, t, query, category, offset, limit),
        Source::Curseforge => {
            let loader = t.mod_loader()?;
            curseforge::search(api, t, loader, query, offset, limit)
        }
    }
}

fn mr_search(
    api: &dyn Api,
    t: &Target,
    query: &str,
    category: Option<&str>,
    offset: u32,
    limit: u32,
) -> Result<Vec<Hit>, McError> {
    let loader = t.mod_loader()?;
    let mut facets: Vec<Vec<String>> = vec![];
    if let Some(l) = loader {
        facets.push(
            loaders(l)
                .iter()
                .map(|l| format!("categories:{l}"))
                .collect(),
        );
    }
    facets.push(vec![format!("versions:{}", t.minecraft)]);
    facets.push(vec![format!("project_type:{}", t.kind.project_type())]);
    if let Some(c) = category.filter(|c| !c.is_empty()) {
        facets.push(vec![format!("categories:{}", c.to_ascii_lowercase())]);
    }
    let index = if query.trim().is_empty() {
        "downloads"
    } else {
        "relevance"
    };
    let url = format!(
        "{API}/search?query={}&facets={}&index={index}&limit={}&offset={offset}",
        enc(query.trim()),
        enc(&serde_json::to_string(&facets).unwrap()),
        limit.clamp(1, 100)
    );
    let v = parse(&api.get(&url)?)?;
    Ok(v.get("hits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|h| Hit {
            project_id: s(h, "project_id"),
            slug: s(h, "slug"),
            title: s(h, "title"),
            description: s(h, "description"),
            author: s(h, "author"),
            icon_url: Some(s(h, "icon_url")).filter(|u| u.starts_with("https://")),
            downloads: h.get("downloads").and_then(Value::as_u64).unwrap_or(0),
            categories: h
                .get("categories")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|c| c.as_str().map(str::to_owned))
                .collect(),
        })
        .filter(|h| !h.project_id.is_empty())
        .collect())
}

/// Una versión publicada de un proyecto.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub project_id: String,
    pub version_id: String,
    pub name: String,
    /// `release`, `beta` o `alpha`.
    pub version_type: String,
    pub filename: String,
    pub url: String,
    pub sha1: String,
    #[serde(skip)]
    required: Vec<(Option<String>, Option<String>)>,
}

fn parse_version(v: &Value) -> Option<Version> {
    let files = v.get("files")?.as_array()?;
    let f = files
        .iter()
        .find(|f| f.get("primary").and_then(Value::as_bool) == Some(true))
        .or_else(|| files.first())?;
    let ver = Version {
        project_id: s(v, "project_id"),
        version_id: s(v, "id"),
        name: s(v, "name"),
        version_type: Some(s(v, "version_type"))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "release".into()),
        filename: s(f, "filename"),
        url: s(f, "url"),
        sha1: f
            .get("hashes")
            .map(|h| s(h, "sha1").to_ascii_lowercase())
            .unwrap_or_default(),
        required: v
            .get("dependencies")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|d| d.get("dependency_type").and_then(Value::as_str) == Some("required"))
            .map(|d| {
                let o = |k| d.get(k).and_then(Value::as_str).map(str::to_owned);
                (o("project_id"), o("version_id"))
            })
            .filter(|(p, v)| p.is_some() || v.is_some())
            .collect(),
    };
    (!ver.filename.is_empty() && !ver.url.is_empty()).then_some(ver)
}

/// Versiones de un proyecto para esa versión de Minecraft (y loader, en mods), la más nueva primero.
pub fn versions(
    api: &dyn Api,
    src: Source,
    t: &Target,
    project_id: &str,
) -> Result<Vec<Version>, McError> {
    versions_b(api, src, t, project_id).map(|(v, _)| v)
}

/// Como [`versions`] y además si había archivos bloqueados por su autor (CurseForge).
fn versions_b(
    api: &dyn Api,
    src: Source,
    t: &Target,
    project_id: &str,
) -> Result<(Vec<Version>, bool), McError> {
    match src {
        Source::Modrinth => mr_versions(api, t, project_id).map(|v| (v, false)),
        Source::Curseforge => curseforge::versions(api, t, t.mod_loader()?, project_id),
    }
}

fn mr_versions(api: &dyn Api, t: &Target, project_id: &str) -> Result<Vec<Version>, McError> {
    let loader = t.mod_loader()?;
    let mut url = format!(
        "{API}/project/{}/version?game_versions={}",
        enc(project_id),
        enc(&json!([t.minecraft]).to_string())
    );
    if let Some(l) = loader {
        url += &format!("&loaders={}", enc(&json!(loaders(l)).to_string()));
    }
    let v = parse(&api.get(&url)?)?;
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .filter_map(parse_version)
        .collect())
}

/// La última estable o, si no hay, la última.
pub fn choose(list: &[Version]) -> Option<&Version> {
    list.iter()
        .find(|v| v.version_type == "release")
        .or_else(|| list.first())
}

fn version_by_id(
    api: &dyn Api,
    src: Source,
    project_id: &str,
    id: &str,
) -> Result<Option<Version>, McError> {
    match src {
        Source::Modrinth => mr_version_by_id(api, id),
        Source::Curseforge => curseforge::version_by_id(api, project_id, id),
    }
}

fn mr_version_by_id(api: &dyn Api, id: &str) -> Result<Option<Version>, McError> {
    Ok(parse_version(&parse(
        &api.get(&format!("{API}/version/{}", enc(id)))?,
    )?))
}

fn title_of(api: &dyn Api, src: Source, project_id: &str) -> String {
    if src == Source::Curseforge {
        return curseforge::title_of(api, project_id);
    }
    api.get(&format!("{API}/project/{}", enc(project_id)))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .map(|v| s(&v, "title"))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| project_id.to_owned())
}

/// Resultado de instalar.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallReport {
    /// Archivos nuevos (o reactivados).
    pub installed: Vec<String>,
    /// Dependencias obligatorias sin versión compatible (nombre del proyecto).
    pub missing: Vec<String>,
    /// Archivo de la versión pedida (recién bajado o que ya estaba).
    #[serde(skip)]
    pub base_file: String,
}

/// Nombre de archivo seguro: sin rutas ni nombres raros, y con la extensión del tipo.
fn safe_name(name: &str, kind: Kind) -> Option<&str> {
    let ok = !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':', '\0'])
        && !name.contains("..")
        && name.to_ascii_lowercase().ends_with(kind.ext());
    ok.then_some(name)
}

/// Instala `version_id` (o, si es `None`, la mejor versión de `project_id`) con sus dependencias
/// obligatorias (solo mods) en `<game_dir>/<carpeta del tipo>`.
pub fn install(
    api: &dyn Api,
    src: Source,
    fetcher: &dyn Fetcher,
    game_dir: &Path,
    t: &Target,
    project_id: &str,
    version_id: Option<&str>,
    cancel: &Cancel,
) -> Result<InstallReport, McError> {
    install_with(api, src, fetcher, game_dir, t, project_id, version_id, false, cancel)
}

/// Como [`install`]; con `prefer_latest` (Ajustes › «Última versión aunque sea beta») el mod y sus
/// dependencias usan la última versión aunque sea beta, no la última estable.
#[allow(clippy::too_many_arguments)]
pub fn install_with(
    api: &dyn Api,
    src: Source,
    fetcher: &dyn Fetcher,
    game_dir: &Path,
    t: &Target,
    project_id: &str,
    version_id: Option<&str>,
    prefer_latest: bool,
    cancel: &Cancel,
) -> Result<InstallReport, McError> {
    let pick = |l: &[Version]| if prefer_latest { l.first().cloned() } else { choose(l).cloned() };
    let loader = t.mod_loader()?;
    let base = match version_id {
        Some(id) => version_by_id(api, src, project_id, id)?,
        None => {
            let (list, blocked) = versions_b(api, src, t, project_id)?;
            if list.is_empty() && blocked {
                return Err(McError::new(
                    McErrorCode::NotPlayable,
                    "El autor no permite descargarlo desde launchers: bájalo a mano desde CurseForge.",
                ));
            }
            pick(&list)
        }
    }
    .ok_or_else(|| {
        McError::new(
            McErrorCode::VersionNotFound,
            format!(
                "No hay una versión para Minecraft {} en este perfil.",
                t.minecraft
            ),
        )
    })?;

    // Plan: el elegido y, en mods, sus dependencias obligatorias.
    let mut report = InstallReport::default();
    let mut plan = vec![];
    let mut seen: HashSet<String> = HashSet::new();
    seen.insert(base.project_id.clone());
    let mut queue = VecDeque::from([base]);
    while let Some(cur) = queue.pop_front() {
        cancel.check()?;
        if plan.len() >= MAX_DEPS {
            break;
        }
        if loader.is_some() {
            for (pid, vid) in &cur.required {
                let mut chosen = None;
                let mut pid = pid.clone();
                if let Some(vid) = vid {
                    chosen = version_by_id(api, src, "", vid).ok().flatten();
                    if let Some(c) = &chosen {
                        if !c.project_id.is_empty() {
                            pid = Some(c.project_id.clone());
                        }
                    }
                }
                let Some(pid) = pid else { continue };
                if !seen.insert(pid.clone()) {
                    continue;
                }
                let mut blocked = false;
                if chosen.is_none() {
                    if let Ok((l, b)) = versions_b(api, src, t, &pid) {
                        blocked = b;
                        chosen = pick(&l);
                    }
                }
                match chosen {
                    Some(c) => queue.push_back(c),
                    None if blocked => report.missing.push(format!(
                        "{} (descarga manual: el autor no permite launchers)",
                        title_of(api, src, &pid)
                    )),
                    None => report.missing.push(title_of(api, src, &pid)),
                }
            }
        }
        plan.push(cur);
    }

    let dir = game_dir.join(t.kind.folder());
    fs::create_dir_all(&dir).map_err(|e| McError::io("No se pudo crear la carpeta", &e))?;
    let installed_ids = if plan.len() > 1 {
        match src {
            Source::Modrinth => identify(api, &list_installed(game_dir, t.kind)),
            Source::Curseforge => curseforge::identify(api, &list_installed(game_dir, t.kind)),
        }
        .map(|m| {
            m.into_values()
                .map(|i| i.project_id)
                .collect::<HashSet<_>>()
        })
        .unwrap_or_default()
    } else {
        HashSet::new()
    };
    for (i, v) in plan.iter().enumerate() {
        cancel.check()?;
        // Una dependencia que ya está (aunque con otro archivo) no se repite.
        if i > 0 && installed_ids.contains(&v.project_id) {
            continue;
        }
        let name = safe_name(&v.filename, t.kind).ok_or_else(|| {
            McError::new(
                McErrorCode::Rejected,
                format!("Nombre de archivo no válido: {}", v.filename),
            )
        })?;
        if i == 0 {
            report.base_file = name.to_owned();
        }
        let dest = dir.join(name);
        if dest.exists() {
            continue;
        }
        let disabled = dir.join(format!("{name}{DISABLED}"));
        if disabled.exists() {
            fs::rename(&disabled, &dest).map_err(|e| McError::io("No se pudo activar", &e))?;
            report.installed.push(name.to_owned());
            continue;
        }
        download(fetcher, v, &dest, cancel)?;
        report.installed.push(name.to_owned());
    }
    Ok(report)
}

fn download(
    fetcher: &dyn Fetcher,
    v: &Version,
    dest: &Path,
    cancel: &Cancel,
) -> Result<(), McError> {
    if v.sha1.len() != 40 {
        return Err(McError::new(
            McErrorCode::Rejected,
            format!("{} no publica su hash: no se instala.", v.filename),
        ));
    }
    let part = dest.with_extension("part");
    let r = (|| {
        let mut buf = Vec::new();
        fetcher.fetch(&v.url, MAX_FILE, &mut buf, cancel)?;
        if sha1_hex(&buf) != v.sha1 {
            return Err(McError::new(
                McErrorCode::DownloadCorrupt,
                format!("{} no coincide con el hash publicado.", v.filename),
            ));
        }
        fs::write(&part, &buf).map_err(|e| McError::io("No se pudo guardar", &e))?;
        fs::rename(&part, dest).map_err(|e| McError::io("No se pudo guardar", &e))
    })();
    if r.is_err() {
        let _ = fs::remove_file(&part);
    }
    r
}

fn sha1_hex(b: &[u8]) -> String {
    Sha1::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// Un archivo de la pestaña Instalados.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Local {
    /// Nombre sin `.disabled`.
    pub file: String,
    pub enabled: bool,
    pub size: u64,
    #[serde(skip)]
    path: PathBuf,
}

/// Archivos del tipo en la carpeta del perfil (sin red), por nombre.
pub fn list_installed(game_dir: &Path, kind: Kind) -> Vec<Local> {
    let mut out: Vec<Local> = fs::read_dir(game_dir.join(kind.folder()))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let meta = e.metadata().ok().filter(|m| m.is_file())?;
            let (file, enabled) = match name.strip_suffix(DISABLED) {
                Some(n) => (n.to_owned(), false),
                None => (name.clone(), true),
            };
            safe_name(&file, kind)?;
            Some(Local {
                file,
                enabled,
                size: meta.len(),
                path: e.path(),
            })
        })
        .collect();
    out.sort_by_key(|l| l.file.to_ascii_lowercase());
    out
}

/// Lo que Modrinth sabe de un archivo instalado.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Known {
    pub project_id: String,
    /// Versión (Modrinth) o archivo (CurseForge) exacto que hay instalado.
    pub version_id: String,
    pub title: String,
    pub icon_url: Option<String>,
}

/// Identifica los archivos por su sha1 en Modrinth. Devuelve archivo → proyecto.
pub fn identify(api: &dyn Api, files: &[Local]) -> Result<BTreeMap<String, Known>, McError> {
    let mut by_hash = BTreeMap::new();
    for f in files {
        if let Ok(b) = fs::read(&f.path) {
            by_hash.insert(sha1_hex(&b), f.file.clone());
        }
    }
    if by_hash.is_empty() {
        return Ok(BTreeMap::new());
    }
    let hashes: Vec<&String> = by_hash.keys().collect();
    let v = parse(&api.post_json(
        &format!("{API}/version_files"),
        &json!({ "hashes": hashes, "algorithm": "sha1" }),
    )?)?;
    let mut file_project = BTreeMap::new();
    for (hash, ver) in v.as_object().into_iter().flatten() {
        if let (Some(file), pid) = (by_hash.get(hash), s(ver, "project_id")) {
            if !pid.is_empty() {
                file_project.insert(file.clone(), (pid, s(ver, "id")));
            }
        }
    }
    let ids: Vec<&String> = file_project
        .values()
        .map(|(p, _)| p)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let mut info = BTreeMap::new();
    for chunk in ids.chunks(100) {
        let url = format!("{API}/projects?ids={}", enc(&json!(chunk).to_string()));
        if let Ok(b) = api.get(&url) {
            for p in parse(&b)?.as_array().into_iter().flatten() {
                info.insert(
                    s(p, "id"),
                    (
                        s(p, "title"),
                        Some(s(p, "icon_url")).filter(|u| u.starts_with("https://")),
                    ),
                );
            }
        }
    }
    Ok(file_project
        .into_iter()
        .map(|(file, (pid, version_id))| {
            let (title, icon_url) = info
                .get(&pid)
                .cloned()
                .unwrap_or_else(|| (file.clone(), None));
            (
                file,
                Known {
                    project_id: pid,
                    version_id,
                    title,
                    icon_url,
                },
            )
        })
        .collect())
}

fn find(game_dir: &Path, kind: Kind, file: &str) -> Result<(PathBuf, bool), McError> {
    let name = safe_name(file, kind)
        .ok_or_else(|| McError::new(McErrorCode::Rejected, "Nombre de archivo no válido."))?;
    let dir = game_dir.join(kind.folder());
    let on = dir.join(name);
    let off = dir.join(format!("{name}{DISABLED}"));
    if on.is_file() {
        Ok((on, true))
    } else if off.is_file() {
        Ok((off, false))
    } else {
        Err(McError::new(
            McErrorCode::ProfileNotFound,
            "Ese archivo ya no está.",
        ))
    }
}

/// Activa o desactiva (añade o quita `.disabled`).
pub fn set_enabled(game_dir: &Path, kind: Kind, file: &str, enabled: bool) -> Result<(), McError> {
    let (path, now) = find(game_dir, kind, file)?;
    if now == enabled {
        return Ok(());
    }
    let dir = game_dir.join(kind.folder());
    let to = if enabled {
        dir.join(file)
    } else {
        dir.join(format!("{file}{DISABLED}"))
    };
    fs::rename(path, to).map_err(|e| McError::io("No se pudo cambiar el archivo", &e))
}

/// Versión a la que actualizar `installed`: la mejor de `list` (la más nueva primero), si no es la
/// que hay ni es más vieja (p. ej. una beta instalada más nueva que la última estable).
pub fn update_for<'a>(list: &'a [Version], installed: &str) -> Option<&'a Version> {
    let best = choose(list)?;
    let at = |id: &str| list.iter().position(|v| v.version_id == id);
    match (at(installed), at(&best.version_id)) {
        (Some(now), Some(new)) if now <= new => None,
        _ => (best.version_id != installed).then_some(best),
    }
}

/// Quita el archivo viejo tras instalar su actualización. Si no se puede (Minecraft abierto lo
/// tiene en uso), quita el nuevo: con los dos a la vez el juego no abre.
pub fn replace_old(
    game_dir: &Path,
    kind: Kind,
    old: &str,
    report: &InstallReport,
) -> Result<(), McError> {
    if report.base_file == old {
        return Ok(());
    }
    remove(game_dir, kind, old).map_err(|e| {
        if report.installed.contains(&report.base_file) {
            let _ = remove(game_dir, kind, &report.base_file);
        }
        e
    })
}

/// Borra el archivo (activo o desactivado).
pub fn remove(game_dir: &Path, kind: Kind, file: &str) -> Result<(), McError> {
    let (path, _) = find(game_dir, kind, file)?;
    fs::remove_file(path).map_err(|e| McError::io("No se pudo borrar", &e))
}
