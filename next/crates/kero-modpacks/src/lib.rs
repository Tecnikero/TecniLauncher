//! Modpacks de Modrinth (`.mrpack`) y CurseForge (`manifest.json`), como la pestaña Modpacks del
//! WPF (`ModpacksApi` y `CurseForgeAPI.PrepararInstalacionModpackAsync`), con dos mejoras:
//!
//! - Se comprueba el hash de **cada** archivo (sha1 y, si está, sha512). El WPF no lo hace.
//! - Todo se prepara en una carpeta temporal dentro de `Instances/`; solo al terminar se renombra a
//!   `Instances/<Nombre>` y se añade el perfil a `perfiles.json`. Si se cancela o falla, no queda
//!   nada a medias.
//!
//! Los mods que no se pudieron bajar (p. ej. CurseForge con descarga bloqueada por el autor) se
//! devuelven en la lista `manual`, con su página para bajarlos a mano.
//!
//! Cada perfil creado desde un modpack guarda de dónde viene en `.kero-modpack.json` (ver
//! [`PackOrigin`]). Con eso se puede cambiar de versión más tarde ([`update`]) sin tocar los
//! mundos, las opciones ni los mods que añadió el usuario.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use kero_addons::Api;
use kero_legacy::store::{DEFAULT_MEMORY_MB, INSTANCES_DIR};
use kero_play::game_options::{self, GameOptions};
use kero_minecraft::{Cancel, Fetcher, McError, McErrorCode};
use kero_storage::{StoredGameDir, StoredIcon, StoredLoader, StoredProfile};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use sha2::Sha512;

const MR: &str = "https://api.modrinth.com/v2";
const CF: &str = "https://api.curseforge.com/v1";
const CF_CLASS_MODPACK: u32 = 4471;
const MAX_PACK: u64 = 2 * 1024 * 1024 * 1024;
const MAX_FILE: u64 = 512 * 1024 * 1024;
const PARALLEL: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Modrinth,
    Curseforge,
}

// --- utilidades ---------------------------------------------------------------------------------

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn parse(b: &[u8]) -> Result<Value, McError> {
    serde_json::from_slice(b)
        .map_err(|_| McError::new(McErrorCode::Network, "Respuesta no válida del servidor."))
}

fn cf_data(b: &[u8]) -> Result<Value, McError> {
    Ok(parse(b)?.get("data").cloned().unwrap_or(Value::Null))
}

fn st(v: &Value, k: &str) -> String {
    v.get(k)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn num(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn bad(msg: impl Into<String>) -> McError {
    McError::new(McErrorCode::Rejected, msg)
}

/// Ruta relativa segura (sin `..`, sin raíz, sin unidad).
fn safe_rel(p: &str) -> Option<PathBuf> {
    let p = p.replace('\\', "/");
    if p.is_empty() || p.starts_with('/') || p.contains(':') {
        return None;
    }
    let path = PathBuf::from(&p);
    path.components()
        .all(|c| matches!(c, Component::Normal(_)))
        .then_some(path)
}

// --- búsqueda y versiones -----------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pack {
    pub id: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub icon_url: Option<String>,
    pub downloads: u64,
    /// Página web (para «Ver en …»).
    pub url: String,
}

/// Busca modpacks. Sin texto, los más descargados.
pub fn search(api: &dyn Api, src: Source, query: &str, offset: u32) -> Result<Vec<Pack>, McError> {
    let q = query.trim();
    match src {
        Source::Modrinth => {
            let url = format!(
                "{MR}/search?query={}&facets={}&index={}&limit=24&offset={offset}",
                enc(q),
                enc(r#"[["project_type:modpack"]]"#),
                if q.is_empty() {
                    "downloads"
                } else {
                    "relevance"
                }
            );
            Ok(parse(&api.get(&url)?)?
                .get("hits")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|h| Pack {
                    id: st(h, "project_id"),
                    title: st(h, "title"),
                    description: st(h, "description"),
                    author: st(h, "author"),
                    icon_url: Some(st(h, "icon_url")).filter(|u| u.starts_with("https://")),
                    downloads: num(h, "downloads"),
                    url: format!("https://modrinth.com/modpack/{}", st(h, "slug")),
                })
                .filter(|p| !p.id.is_empty())
                .collect())
        }
        Source::Curseforge => {
            let mut url = format!(
                "{CF}/mods/search?gameId=432&classId={CF_CLASS_MODPACK}&sortField=2&sortOrder=desc&index={offset}&pageSize=24"
            );
            if !q.is_empty() {
                url += &format!("&searchFilter={}", enc(q));
            }
            Ok(cf_data(&api.get(&url)?)?
                .as_array()
                .into_iter()
                .flatten()
                .map(|m| Pack {
                    id: num(m, "id").to_string(),
                    title: st(m, "name"),
                    description: st(m, "summary"),
                    author: m
                        .get("authors")
                        .and_then(|a| a.get(0))
                        .map(|a| st(a, "name"))
                        .unwrap_or_default(),
                    icon_url: m
                        .get("logo")
                        .map(|l| st(l, "thumbnailUrl"))
                        .filter(|u| u.starts_with("https://")),
                    downloads: num(m, "downloadCount"),
                    url: m
                        .get("links")
                        .map(|l| st(l, "websiteUrl"))
                        .unwrap_or_default(),
                })
                .filter(|p| p.id != "0")
                .collect())
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackVersion {
    pub id: String,
    pub name: String,
    pub game_versions: Vec<String>,
    /// `release`, `beta` o `alpha`.
    pub version_type: String,
}

/// Versiones de un modpack, la más nueva primero.
pub fn versions(api: &dyn Api, src: Source, pack_id: &str) -> Result<Vec<PackVersion>, McError> {
    match src {
        Source::Modrinth => Ok(parse(
            &api.get(&format!("{MR}/project/{}/version", enc(pack_id)))?,
        )?
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| PackVersion {
            id: st(v, "id"),
            name: Some(st(v, "version_number"))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| st(v, "name")),
            game_versions: strs(v.get("game_versions")),
            version_type: Some(st(v, "version_type"))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "release".into()),
        })
        .filter(|v| !v.id.is_empty())
        .collect()),
        Source::Curseforge => {
            let mut files: Vec<Value> =
                cf_data(&api.get(&format!("{CF}/mods/{}/files?pageSize=50", enc(pack_id)))?)?
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
            files.retain(|f| f.get("isServerPack").and_then(Value::as_bool) != Some(true));
            files.sort_by(|a, b| st(b, "fileDate").cmp(&st(a, "fileDate")));
            Ok(files
                .iter()
                .map(|f| PackVersion {
                    id: num(f, "id").to_string(),
                    name: Some(st(f, "displayName"))
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| st(f, "fileName")),
                    game_versions: strs(f.get("gameVersions"))
                        .into_iter()
                        .filter(|g| g.starts_with(|c: char| c.is_ascii_digit()))
                        .collect(),
                    version_type: match num(f, "releaseType") {
                        2 => "beta",
                        3 => "alpha",
                        _ => "release",
                    }
                    .into(),
                })
                .collect())
        }
    }
}

fn strs(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect()
}

// --- estado de la instalación -------------------------------------------------------------------

/// Un archivo que hay que bajar a mano.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manual {
    pub name: String,
    /// Página donde bajarlo, si se conoce.
    pub url: Option<String>,
    /// Carpeta del perfil donde ponerlo (`mods`, `resourcepacks`…).
    pub folder: String,
    /// sha1 del modpack: solo se copia el archivo que coincide.
    #[serde(default)]
    pub sha1: String,
}

pub mod details;
pub mod manual;
pub mod update;

pub use update::{installed, origin_of, profile_title, update, InstalledPack, PackOrigin, ORIGIN_FILE};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum PackStatus {
    Idle,
    #[serde(rename_all = "camelCase")]
    Working {
        title: String,
        /// `pack` (bajando el paquete), `files` (bajando sus archivos), `finishing`.
        step: String,
        done: u64,
        total: u64,
        cancelling: bool,
        /// `true` si se está cambiando de versión un perfil (no instalando uno nuevo).
        updating: bool,
    },
    #[serde(rename_all = "camelCase")]
    Done {
        title: String,
        profile_id: String,
        profile_name: String,
        manual: Vec<Manual>,
        /// `true` si se cambió de versión un perfil que ya existía (no se creó uno nuevo).
        updated: bool,
    },
    #[serde(rename_all = "camelCase")]
    Failed {
        title: String,
        error: McError,
    },
    #[serde(rename_all = "camelCase")]
    Cancelled {
        title: String,
    },
}

impl PackStatus {
    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Working { .. })
    }
}

/// Qué instalar.
pub struct InstallRequest {
    pub source: Source,
    pub pack_id: String,
    pub version_id: String,
    /// Nombre de la versión elegida (para mostrar luego qué versión tiene el perfil).
    pub version_name: String,
    pub title: String,
    pub icon_url: Option<String>,
    /// RAM del perfil nuevo (Ajustes › RAM predeterminada). `None` = 4 GB.
    pub memory_mb: Option<u32>,
    /// Ajustes › Minecraft. Solo si el modpack no trae las suyas.
    pub game_options: GameOptions,
}

/// Cambiar de versión un perfil que se creó desde un modpack.
pub struct UpdateRequest {
    pub profile_id: String,
    pub version_id: String,
    pub version_name: String,
}

/// Instalación o cambio de versión en segundo plano (una cosa a la vez).
#[derive(Default)]
pub struct PackSession {
    status: Arc<Mutex<PackStatus>>,
    cancel: Mutex<Option<Cancel>>,
    /// Perfil que se está cambiando de versión: no se puede jugar con él mientras tanto.
    updating: Arc<Mutex<Option<String>>>,
}

impl Default for PackStatus {
    fn default() -> Self {
        Self::Idle
    }
}

impl PackSession {
    pub fn status(&self) -> PackStatus {
        self.status.lock().unwrap().clone()
    }

    /// Perfil que se está cambiando de versión ahora mismo, si hay uno.
    pub fn busy_profile(&self) -> Option<String> {
        self.updating.lock().unwrap().clone()
    }

    pub fn cancel(&self) -> PackStatus {
        let mut st = self.status.lock().unwrap();
        if let PackStatus::Working { cancelling, .. } = &mut *st {
            *cancelling = true;
            if let Some(c) = self.cancel.lock().unwrap().as_ref() {
                c.cancel();
            }
        }
        st.clone()
    }

    /// Empieza a instalar en un hilo. `api` es la de la fuente; `data_folder`, `.TecniLauncher`.
    pub fn start(
        &self,
        data_folder: PathBuf,
        req: InstallRequest,
        api: Box<dyn Api>,
        fetcher: Arc<dyn Fetcher>,
    ) -> Result<PackStatus, McError> {
        let title = req.title.clone();
        self.begin(title, None, move |cancel, status| {
            install(&data_folder, &req, api.as_ref(), fetcher.as_ref(), cancel, status)
                .map(|(id, name, manual)| (id, name, manual, false))
        })
    }

    /// Cambia de versión, en un hilo, un perfil creado desde un modpack. `profile_busy` dice si
    /// Jugar lo está usando (partida o descarga): entonces no se empieza.
    pub fn start_update(
        &self,
        data_folder: PathBuf,
        req: UpdateRequest,
        api: Box<dyn Api>,
        fetcher: Arc<dyn Fetcher>,
        profile_busy: bool,
    ) -> Result<PackStatus, McError> {
        if profile_busy {
            return Err(McError::new(
                McErrorCode::Busy,
                "Este perfil está en uso. Cierra Minecraft o cancela la descarga y vuelve a intentarlo.",
            ));
        }
        let title = profile_title(&data_folder, &req.profile_id)?;
        let pid = req.profile_id.clone();
        self.begin(title, Some(pid), move |cancel, status| {
            update(&data_folder, &req, api.as_ref(), fetcher.as_ref(), cancel, status)
                .map(|(id, name, manual)| (id, name, manual, true))
        })
    }

    fn begin(
        &self,
        title: String,
        updating: Option<String>,
        job: impl FnOnce(&Cancel, &Mutex<PackStatus>) -> Result<(String, String, Vec<Manual>, bool), McError>
            + Send
            + 'static,
    ) -> Result<PackStatus, McError> {
        let mut st = self.status.lock().unwrap();
        if st.is_busy() {
            return Err(McError::new(
                McErrorCode::Busy,
                "Ya se está instalando un modpack.",
            ));
        }
        let cancel = Cancel::new();
        *self.cancel.lock().unwrap() = Some(cancel.clone());
        *st = PackStatus::Working {
            title: title.clone(),
            step: "pack".into(),
            done: 0,
            total: 0,
            cancelling: false,
            updating: updating.is_some(),
        };
        *self.updating.lock().unwrap() = updating;
        let first = st.clone();
        drop(st);
        let status = self.status.clone();
        let busy = self.updating.clone();
        std::thread::spawn(move || {
            let end = match job(&cancel, &status) {
                Ok((profile_id, profile_name, manual, updated)) => PackStatus::Done {
                    title,
                    profile_id,
                    profile_name,
                    manual,
                    updated,
                },
                Err(e) if e.code == McErrorCode::Cancelled => PackStatus::Cancelled { title },
                Err(error) => PackStatus::Failed { title, error },
            };
            *busy.lock().unwrap() = None;
            *status.lock().unwrap() = end;
        });
        Ok(first)
    }
}

fn progress(status: &Mutex<PackStatus>, step: &str, done: u64, total: u64) {
    if let PackStatus::Working {
        step: s,
        done: d,
        total: t,
        ..
    } = &mut *status.lock().unwrap()
    {
        *s = step.into();
        *d = done;
        *t = total;
    }
}

// --- instalación --------------------------------------------------------------------------------

/// Un archivo del paquete que hay que bajar.
struct Entry {
    path: PathBuf,
    urls: Vec<String>,
    sha1: String,
    sha512: Option<String>,
    /// Si no se puede bajar: página para hacerlo a mano.
    manual_page: Option<String>,
}

struct Recipe {
    minecraft: String,
    loader: StoredLoader,
    loader_version: Option<String>,
    files: Vec<Entry>,
    /// Prefijos de overrides dentro del zip, en orden.
    overrides: Vec<String>,
}

/// Instala y devuelve (id del perfil, nombre, archivos a mano).
pub fn install(
    data_folder: &Path,
    req: &InstallRequest,
    api: &dyn Api,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
    status: &Mutex<PackStatus>,
) -> Result<(String, String, Vec<Manual>), McError> {
    let instances = data_folder.join(INSTANCES_DIR);
    fs::create_dir_all(&instances).map_err(|e| McError::io("No se pudo crear Instances", &e))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let staging = instances.join(format!(".kero-modpack-{stamp}"));
    let zip_path = instances.join(format!(".kero-modpack-{stamp}.zip"));
    let result = (|| {
        // 1. El paquete.
        let mut zip = download_pack(
            api,
            req.source,
            &req.pack_id,
            &req.version_id,
            &zip_path,
            fetcher,
            cancel,
            status,
        )?;

        // 2. La receta.
        let recipe = match req.source {
            Source::Modrinth => mrpack_recipe(&mut zip)?,
            Source::Curseforge => cf_recipe(api, &mut zip)?,
        };
        fs::create_dir_all(&staging).map_err(|e| McError::io("No se pudo crear la carpeta", &e))?;

        // 3. Overrides (configuración del modpack).
        let mut extracted = Vec::new();
        for prefix in &recipe.overrides {
            extracted.extend(extract_prefix(&mut zip, prefix, &staging)?);
        }
        // Sin ellas el modpack funciona igual: un fallo aquí no para la instalación.
        let _ = game_options::write_new(&staging, &recipe.minecraft, &req.game_options);
        cancel.check()?;

        // 4. Archivos, en paralelo, con hash.
        let manual = download_all(&recipe.files, &staging, None, fetcher, cancel, status)?;
        cancel.check()?;

        // 5. Carpeta definitiva y perfil.
        progress(status, "finishing", 0, 0);
        let name = unique_name(data_folder, &req.title)?;
        let dest = instances.join(&name);
        // Lo que falta queda anotado en la carpeta: se puede completar después (ver `manual`).
        manual::save(&staging, &manual)?;
        // De dónde viene: sin esto no se podrá cambiar de versión, pero el perfil sirve igual.
        let _ = PackOrigin::new(
            req.source,
            &req.pack_id,
            &req.version_id,
            &req.version_name,
            &req.title,
            req.icon_url.clone(),
            &recipe,
            extracted,
        )
        .save(&staging);
        fs::rename(&staging, &dest)
            .map_err(|e| McError::io("No se pudo mover la carpeta del modpack", &e))?;
        let profile = StoredProfile {
            id: name.clone(),
            name: name.clone(),
            minecraft_version: recipe.minecraft.clone(),
            loader: recipe.loader.clone(),
            loader_version: recipe.loader_version.clone(),
            game_dir: StoredGameDir {
                path: dest.to_string_lossy().into_owned(),
                external: false,
            },
            memory_mb: Some(req.memory_mb.unwrap_or(DEFAULT_MEMORY_MB)),
            performance_mode: false,
            seconds_played: 0,
            icon: req
                .icon_url
                .clone()
                .map(StoredIcon::Url)
                .unwrap_or(StoredIcon::Default),
            origin: None,
        };
        let pid = profile.id.clone();
        let _ = fs::create_dir_all(data_folder.join(kero_legacy::store::DATA_DIR));
        kero_play::update_store(data_folder, |s| {
            if s.profiles.iter().any(|p| p.id == pid) {
                return false;
            }
            s.profiles.push(profile.clone());
            true
        })
        .map_err(|e| {
            // Sin perfil no se deja la carpeta: no queda nada a medias.
            let _ = fs::remove_dir_all(&dest);
            McError::new(
                McErrorCode::Io,
                format!("No se pudo crear el perfil del modpack: {e}"),
            )
        })?;
        Ok((name.clone(), name, manual))
    })();
    let _ = fs::remove_file(&zip_path);
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

/// Baja el archivo del modpack a `zip_path`, comprueba su hash y lo abre.
#[allow(clippy::too_many_arguments)]
fn download_pack(
    api: &dyn Api,
    source: Source,
    pack_id: &str,
    version_id: &str,
    zip_path: &Path,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
    status: &Mutex<PackStatus>,
) -> Result<zip::ZipArchive<fs::File>, McError> {
    let (url, sha1) = pack_file(api, source, pack_id, version_id)?;
    let mut file =
        fs::File::create(zip_path).map_err(|e| McError::io("No se pudo crear el archivo", &e))?;
    {
        let mut w = HashWriter {
            inner: &mut file,
            sha1: Sha1::new(),
            sha512: None,
            done: 0,
            on: &|d| progress(status, "pack", d, 0),
        };
        fetcher.fetch(&url, MAX_PACK, &mut w, cancel)?;
        if hex(&w.sha1.clone().finalize()) != sha1 {
            return Err(McError::new(
                McErrorCode::DownloadCorrupt,
                "El modpack descargado no coincide con su hash.",
            ));
        }
    }
    drop(file);
    cancel.check()?;
    zip::ZipArchive::new(
        fs::File::open(zip_path).map_err(|e| McError::io("No se pudo abrir", &e))?,
    )
    .map_err(|e| {
        McError::new(
            McErrorCode::DownloadCorrupt,
            format!("El modpack no es un zip válido: {e}"),
        )
    })
}

/// URL y sha1 del archivo del modpack.
fn pack_file(
    api: &dyn Api,
    source: Source,
    pack_id: &str,
    version_id: &str,
) -> Result<(String, String), McError> {
    match source {
        Source::Modrinth => {
            let v = parse(&api.get(&format!("{MR}/version/{}", enc(version_id)))?)?;
            let files = v
                .get("files")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let f = files
                .iter()
                .find(|f| f.get("primary").and_then(Value::as_bool) == Some(true))
                .or_else(|| files.first())
                .ok_or_else(|| bad("Esa versión del modpack no tiene archivo."))?;
            Ok((
                st(f, "url"),
                f.get("hashes")
                    .map(|h| st(h, "sha1").to_ascii_lowercase())
                    .unwrap_or_default(),
            ))
        }
        Source::Curseforge => {
            let f = cf_data(&api.get(&format!(
                "{CF}/mods/{}/files/{}",
                enc(pack_id),
                enc(version_id)
            ))?)?;
            let url = st(&f, "downloadUrl");
            if url.is_empty() {
                return Err(McError::new(
                    McErrorCode::NotPlayable,
                    "El autor no permite descargar este modpack desde launchers.",
                ));
            }
            Ok((url, cf_sha1(&f)))
        }
    }
    .and_then(|(u, s)| {
        if s.len() != 40 {
            Err(bad("El modpack no publica su hash: no se instala."))
        } else {
            Ok((u, s))
        }
    })
}

fn cf_sha1(f: &Value) -> String {
    f.get("hashes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|h| num(h, "algo") == 1)
        .map(|h| st(h, "value").to_ascii_lowercase())
        .unwrap_or_default()
}

fn read_entry(zip: &mut zip::ZipArchive<fs::File>, name: &str) -> Result<Vec<u8>, McError> {
    let mut e = zip.by_name(name).map_err(|_| {
        McError::new(
            McErrorCode::DownloadCorrupt,
            format!("Al modpack le falta {name}."),
        )
    })?;
    let mut b = Vec::new();
    e.by_ref()
        .take(16 * 1024 * 1024)
        .read_to_end(&mut b)
        .map_err(|e| McError::new(McErrorCode::DownloadCorrupt, e.to_string()))?;
    Ok(b)
}

fn loader_of(deps: &BTreeMap<String, String>) -> (StoredLoader, Option<String>) {
    for (k, l) in [
        ("quilt-loader", StoredLoader::Quilt),
        ("fabric-loader", StoredLoader::Fabric),
        ("neoforge", StoredLoader::NeoForge),
        ("forge", StoredLoader::Forge),
    ] {
        if let Some(v) = deps.get(k) {
            return (l, Some(v.clone()));
        }
    }
    (StoredLoader::Vanilla, None)
}

fn mrpack_recipe(zip: &mut zip::ZipArchive<fs::File>) -> Result<Recipe, McError> {
    let idx = parse(&read_entry(zip, "modrinth.index.json")?)?;
    let deps: BTreeMap<String, String> =
        serde_json::from_value(idx.get("dependencies").cloned().unwrap_or(json!({})))
            .unwrap_or_default();
    let minecraft = deps.get("minecraft").cloned().unwrap_or_default();
    if minecraft.is_empty() {
        return Err(bad("El modpack no dice su versión de Minecraft."));
    }
    let (loader, loader_version) = loader_of(&deps);
    let mut files = vec![];
    for f in idx
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if f.pointer("/env/client").and_then(Value::as_str) == Some("unsupported") {
            continue;
        }
        let path = safe_rel(&st(f, "path")).ok_or_else(|| {
            bad(format!(
                "Ruta no permitida en el modpack: {}",
                st(f, "path")
            ))
        })?;
        let h = f.get("hashes").cloned().unwrap_or(Value::Null);
        let sha1 = st(&h, "sha1").to_ascii_lowercase();
        if sha1.len() != 40 {
            return Err(bad(format!("{} no tiene hash.", path.display())));
        }
        let urls = strs(f.get("downloads"));
        files.push(Entry {
            path,
            manual_page: urls.iter().find(|u| u.starts_with("https://")).cloned(),
            urls,
            sha1,
            sha512: Some(st(&h, "sha512").to_ascii_lowercase()).filter(|s| s.len() == 128),
        });
    }
    Ok(Recipe {
        minecraft,
        loader,
        loader_version,
        files,
        overrides: vec!["overrides/".into(), "client-overrides/".into()],
    })
}

fn cf_recipe(api: &dyn Api, zip: &mut zip::ZipArchive<fs::File>) -> Result<Recipe, McError> {
    let m = parse(&read_entry(zip, "manifest.json")?)?;
    let mc = m.get("minecraft").cloned().unwrap_or(Value::Null);
    let minecraft = st(&mc, "version");
    if minecraft.is_empty() {
        return Err(bad("El modpack no dice su versión de Minecraft."));
    }
    let loaders = mc
        .get("modLoaders")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let primary = loaders
        .iter()
        .find(|l| l.get("primary").and_then(Value::as_bool) == Some(true))
        .or_else(|| loaders.first());
    let mut deps = BTreeMap::new();
    if let Some((name, ver)) = primary
        .map(|l| st(l, "id"))
        .as_deref()
        .and_then(|id| id.split_once('-'))
    {
        let key = match name.to_ascii_lowercase().as_str() {
            "forge" => "forge",
            "neoforge" => "neoforge",
            "fabric" => "fabric-loader",
            "quilt" => "quilt-loader",
            _ => "",
        };
        if !key.is_empty() {
            deps.insert(key.to_owned(), ver.to_owned());
        }
    }
    let (loader, loader_version) = loader_of(&deps);

    let refs: Vec<(u64, u64)> = m
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|f| f.get("required").and_then(Value::as_bool) != Some(false))
        .map(|f| (num(f, "projectID"), num(f, "fileID")))
        .filter(|(p, f)| *p > 0 && *f > 0)
        .collect();
    let mut files_by_id = BTreeMap::new();
    let mut class = BTreeMap::new();
    let mut site = BTreeMap::new();
    for chunk in refs.chunks(200) {
        let ids: Vec<u64> = chunk.iter().map(|r| r.1).collect();
        for f in cf_data(&api.post_json(&format!("{CF}/mods/files"), &json!({ "fileIds": ids }))?)?
            .as_array()
            .into_iter()
            .flatten()
        {
            files_by_id.insert(num(f, "id"), f.clone());
        }
        let mut mids: Vec<u64> = chunk.iter().map(|r| r.0).collect();
        mids.sort_unstable();
        mids.dedup();
        for p in cf_data(&api.post_json(&format!("{CF}/mods"), &json!({ "modIds": mids }))?)?
            .as_array()
            .into_iter()
            .flatten()
        {
            class.insert(num(p, "id"), num(p, "classId"));
            if let Some(w) = p
                .get("links")
                .map(|l| st(l, "websiteUrl"))
                .filter(|w| w.starts_with("https://"))
            {
                site.insert(num(p, "id"), w.trim_end_matches('/').to_owned());
            }
        }
    }
    let mut files = vec![];
    for (pid, fid) in refs {
        let Some(f) = files_by_id.get(&fid) else {
            return Err(McError::new(
                McErrorCode::Network,
                format!("CurseForge no devolvió el archivo {fid}."),
            ));
        };
        let name = st(f, "fileName");
        let folder = match class.get(&pid).copied().unwrap_or(6) {
            12 => "resourcepacks",
            6552 => "shaderpacks",
            17 => "saves",
            _ => "mods",
        };
        let path = safe_rel(&format!("{folder}/{name}"))
            .filter(|_| !name.contains('/') && !name.contains('\\'))
            .ok_or_else(|| bad(format!("Nombre no permitido en el modpack: {name}")))?;
        let url = st(f, "downloadUrl");
        files.push(Entry {
            path,
            urls: if url.is_empty() { vec![] } else { vec![url] },
            sha1: cf_sha1(f),
            sha512: None,
            manual_page: site.get(&pid).map(|w| format!("{w}/files/{fid}")),
        });
    }
    // Descarga bloqueada por el autor: el mismo archivo (mismo sha1) puede estar en Modrinth.
    if let Some(mr) = api.rescue_api() {
        let blocked: Vec<String> = files
            .iter()
            .filter(|e| e.urls.is_empty())
            .map(|e| e.sha1.clone())
            .collect();
        let found = kero_addons::curseforge::modrinth_urls(mr.as_ref(), &blocked);
        for e in files.iter_mut().filter(|e| e.urls.is_empty()) {
            e.urls.extend(found.get(&e.sha1).cloned());
        }
    }
    let overrides = format!(
        "{}/",
        Some(st(&m, "overrides"))
            .filter(|o| !o.is_empty())
            .unwrap_or_else(|| "overrides".into())
            .trim_end_matches('/')
    );
    Ok(Recipe {
        minecraft,
        loader,
        loader_version,
        files,
        overrides: vec![overrides],
    })
}

/// Extrae las entradas bajo `prefix` en `dest`, sin salir de `dest`. Devuelve las rutas
/// relativas (con `/`) de los archivos extraídos.
fn extract_prefix(
    zip: &mut zip::ZipArchive<fs::File>,
    prefix: &str,
    dest: &Path,
) -> Result<Vec<String>, McError> {
    let mut written = Vec::new();
    for i in 0..zip.len() {
        let mut e = zip
            .by_index(i)
            .map_err(|e| McError::new(McErrorCode::DownloadCorrupt, e.to_string()))?;
        let name = e.name().replace('\\', "/");
        let Some(rel) = name.strip_prefix(prefix) else {
            continue;
        };
        if rel.is_empty() {
            continue;
        }
        let rel_text = rel.trim_end_matches('/').to_owned();
        let rel = safe_rel(&rel_text)
            .ok_or_else(|| bad(format!("Ruta no permitida en el modpack: {name}")))?;
        let out = dest.join(rel);
        if e.is_dir() {
            fs::create_dir_all(&out).map_err(|e| McError::io("No se pudo extraer", &e))?;
            continue;
        }
        if let Some(p) = out.parent() {
            fs::create_dir_all(p).map_err(|e| McError::io("No se pudo extraer", &e))?;
        }
        let mut f = fs::File::create(&out).map_err(|e| McError::io("No se pudo extraer", &e))?;
        io::copy(&mut e, &mut f).map_err(|e| McError::io("No se pudo extraer", &e))?;
        if !written.contains(&rel_text) {
            written.push(rel_text);
        }
    }
    Ok(written)
}

/// Baja todos los archivos a `dest`. Con `reuse` (la carpeta del perfil al cambiar de versión), un
/// archivo que ya está allí con el mismo sha1 se copia en vez de bajarse otra vez.
fn download_all(
    files: &[Entry],
    dest: &Path,
    reuse: Option<&Path>,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
    status: &Mutex<PackStatus>,
) -> Result<Vec<Manual>, McError> {
    let total = files.len() as u64;
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let manual = Mutex::new(Vec::new());
    let fatal: Mutex<Option<McError>> = Mutex::new(None);
    progress(status, "files", 0, total);
    std::thread::scope(|s| {
        for _ in 0..PARALLEL.min(files.len().max(1)) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(e) = files.get(i) else { break };
                if cancel.is_cancelled() || fatal.lock().unwrap().is_some() {
                    break;
                }
                match fetch_one(e, dest, reuse, fetcher, cancel) {
                    Ok(true) => {}
                    Ok(false) => manual.lock().unwrap().push(Manual {
                        name: e
                            .path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        url: e.manual_page.clone(),
                        folder: e
                            .path
                            .parent()
                            .map(|p| p.to_string_lossy().replace('\\', "/"))
                            .unwrap_or_default(),
                        sha1: e.sha1.clone(),
                    }),
                    Err(err) => {
                        fatal.lock().unwrap().get_or_insert(err);
                    }
                }
                let d = done.fetch_add(1, Ordering::SeqCst) + 1;
                progress(status, "files", d as u64, total);
            });
        }
    });
    cancel.check()?;
    if let Some(e) = fatal.into_inner().unwrap() {
        return Err(e);
    }
    Ok(manual.into_inner().unwrap())
}

/// `Ok(false)` si no hay forma de bajarlo (descarga bloqueada o sin URL permitida que funcione).
/// Un hash que no coincide es un error: se para todo.
fn fetch_one(
    e: &Entry,
    dest: &Path,
    reuse: Option<&Path>,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
) -> Result<bool, McError> {
    let out = dest.join(&e.path);
    if e.sha1.len() == 40 {
        if let Some(old) = reuse.map(|r| r.join(&e.path)) {
            if old.is_file() && manual::sha1_of(&old).as_deref() == Some(e.sha1.as_str()) {
                if let Some(p) = out.parent() {
                    fs::create_dir_all(p).map_err(|e| McError::io("No se pudo crear la carpeta", &e))?;
                }
                fs::copy(&old, &out).map_err(|e| McError::io("No se pudo copiar", &e))?;
                return Ok(true);
            }
        }
    }
    if e.urls.is_empty() {
        return Ok(false);
    }
    if e.sha1.len() != 40 {
        return Err(bad(format!("{} no tiene hash.", e.path.display())));
    }
    for url in &e.urls {
        let mut buf = Vec::new();
        match fetcher.fetch(url, MAX_FILE, &mut buf, cancel) {
            Ok(()) => {}
            Err(err) if err.code == McErrorCode::Cancelled => return Err(err),
            Err(_) => continue,
        }
        if hex(&Sha1::digest(&buf)) != e.sha1
            || e.sha512
                .as_ref()
                .map_or(false, |h| hex(&Sha512::digest(&buf)) != *h)
        {
            return Err(McError::new(
                McErrorCode::DownloadCorrupt,
                format!(
                    "{} no coincide con el hash del modpack. Instalación cancelada.",
                    e.path.display()
                ),
            ));
        }
        if let Some(p) = out.parent() {
            fs::create_dir_all(p).map_err(|e| McError::io("No se pudo crear la carpeta", &e))?;
        }
        fs::write(&out, &buf).map_err(|e| McError::io("No se pudo guardar", &e))?;
        return Ok(true);
    }
    Ok(false)
}

/// Nombre de perfil libre a partir del título (como el WPF: añade « (1) », « (2) »…).
pub fn unique_name(data_folder: &Path, title: &str) -> Result<String, McError> {
    let mut base: String = title
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    base = base
        .trim()
        .trim_end_matches('.')
        .chars()
        .take(40)
        .collect::<String>()
        .trim()
        .to_owned();
    if base.is_empty() {
        base = "Modpack".into();
    }
    let names: Vec<String> = kero_legacy::store::load_wpf(data_folder)
        .map(|l| {
            l.state
                .profiles
                .into_iter()
                .map(|p| p.name.to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let instances = data_folder.join(INSTANCES_DIR);
    for i in 0..1000 {
        let n = if i == 0 {
            base.clone()
        } else {
            format!("{base} ({i})")
        };
        if !names.contains(&n.to_lowercase()) && !instances.join(&n).exists() {
            return Ok(n);
        }
    }
    Err(McError::new(
        McErrorCode::Io,
        "No se encontró un nombre libre para el perfil.",
    ))
}

struct HashWriter<'a, W: Write> {
    inner: W,
    sha1: Sha1,
    sha512: Option<Sha512>,
    done: u64,
    on: &'a dyn Fn(u64),
}

impl<W: Write> Write for HashWriter<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.sha1.update(&buf[..n]);
        if let Some(h) = &mut self.sha512 {
            h.update(&buf[..n]);
        }
        let before = self.done >> 20;
        self.done += n as u64;
        if self.done >> 20 != before {
            (self.on)(self.done);
        }
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
