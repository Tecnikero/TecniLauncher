//! KeroClient: clientes oficiales (PvP y eventos) con todo ya decidido: versión de Minecraft,
//! loader y paquete de mods. Igual que el WPF (`TecniClientModel` y `BtnInstalarTecniClient_Click`):
//!
//! - La lista sale de [`LIST_URL`]. Se descartan los clientes con un id que no sirve de carpeta.
//! - Un cliente con `Permitidos` solo lo ven esos nicks, y solo con cuenta verificada (Microsoft o
//!   TecniStudio), salvo `PermitirOffline` ([`Client::visible_to`]).
//! - Se instala en `<.TecniLauncher>/Instances/<id>`: los mods sueltos ([`Client::archivos`]) o, si
//!   no hay, el zip. Solo de hosts permitidos y con su sha256 obligatorio. Van a `mods.new`, que
//!   sustituye a `mods`; después se escribe `version.txt`. Si algo falla, `mods` queda como estaba.
//! - La RAM elegida por cliente se guarda en `Data/tecniclient_ram.json` (GB), como el WPF.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use kero_minecraft::{Cancel, Fetcher, McError, McErrorCode, Progress, Stage};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const LIST_URL: &str = "https://raw.githubusercontent.com/Tecnikero/TecniLauncher-Data/refs/heads/main/tecniclient/tecniclients.json";
/// Carpeta de las instancias dentro de `.TecniLauncher`.
pub const INSTANCES_DIR: &str = "Instances";
const RAM_FILE: &str = "tecniclient_ram.json";
/// Versión PvP elegida (id del cliente), como el WPF.
const PVP_FILE: &str = "tecniclient_pvp.txt";
const MAX_LIST: u64 = 2 * 1024 * 1024;
const MAX_ZIP: u64 = 2 * 1024 * 1024 * 1024;
const MAX_FILE: u64 = 256 * 1024 * 1024;
const MAX_FILES: usize = 300;
const PARALLEL: usize = 6;
/// Versión instalada desde la lista de mods. Un launcher viejo escribe la misma versión en
/// `version.txt` con los mods del zip: sin esta marca se darían por buenos.
const FILES_MARK: &str = "version-archivos.txt";

/// Un cliente de la lista oficial (los nombres de campo son los del JSON del WPF).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Client {
    pub id: String,
    pub name: String,
    pub version: String,
    pub loader: String,
    pub minecraft_version: String,
    #[serde(default)]
    pub loader_version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_icon")]
    pub icon: String,
    #[serde(default)]
    pub mods: Vec<String>,
    #[serde(default = "default_category")]
    pub categoria: String,
    #[serde(default)]
    pub permitidos: Option<Vec<String>>,
    #[serde(default)]
    pub permitir_offline: bool,
    #[serde(default)]
    pub modpack_url: String,
    #[serde(default)]
    pub sha256: String,
    /// Mods sueltos, cada uno de su sitio (Modrinth, CurseForge o R2). Si hay, no se usa el zip:
    /// `ModpackUrl` y `Sha256` quedan para el WPF y Next 0.1.8 y anteriores. Los genera
    /// `next/tools/keroclient/armar.mjs`.
    #[serde(default)]
    pub archivos: Vec<ModFile>,
}

/// Un mod de la lista de un cliente.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ModFile {
    pub nombre: String,
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub tamano: u64,
}

fn default_icon() -> String {
    "⚡".into()
}
fn default_category() -> String {
    "pvp".into()
}

/// El id se usa como nombre de carpeta: sin puntos ni separadores (`^[A-Za-z0-9][A-Za-z0-9_-]{0,47}$`).
pub fn valid_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty()
        && b.len() <= 48
        && b[0].is_ascii_alphanumeric()
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-')
}

impl Client {
    pub fn is_event(&self) -> bool {
        let c = self.categoria.trim();
        c.eq_ignore_ascii_case("evento") || c.eq_ignore_ascii_case("eventos")
    }

    fn restricted(&self) -> bool {
        self.permitidos
            .as_ref()
            .map_or(false, |l| l.iter().any(|n| !n.trim().is_empty()))
    }

    /// ¿Lo puede ver este jugador? `verified`: cuenta Microsoft o TecniStudio.
    pub fn visible_to(&self, nick: &str, verified: bool) -> bool {
        if !self.restricted() {
            return true;
        }
        let nick = nick.trim();
        if nick.is_empty() || (!verified && !self.permitir_offline) {
            return false;
        }
        self.permitidos
            .iter()
            .flatten()
            .any(|p| p.trim().eq_ignore_ascii_case(nick))
    }
}

/// Lee la lista (JSON) y descarta los clientes con id no válido.
pub fn parse_list(bytes: &[u8]) -> Result<Vec<Client>, McError> {
    let list: Vec<Option<Client>> = serde_json::from_slice(bytes).map_err(|e| {
        McError::new(
            McErrorCode::Network,
            format!("La lista de KeroClient no es válida: {e}"),
        )
    })?;
    Ok(list
        .into_iter()
        .flatten()
        .filter(|c| valid_id(&c.id))
        .collect())
}

/// Descarga la lista oficial.
pub fn fetch_list(fetcher: &dyn Fetcher, cancel: &Cancel) -> Result<Vec<Client>, McError> {
    let mut buf = Vec::new();
    fetcher.fetch(LIST_URL, MAX_LIST, &mut buf, cancel)?;
    parse_list(&buf)
}

/// Carpeta del cliente.
pub fn instance_dir(data_folder: &Path, id: &str) -> Result<PathBuf, McError> {
    if !valid_id(id) {
        return Err(McError::new(
            McErrorCode::Rejected,
            "Id de cliente no válido.",
        ));
    }
    Ok(data_folder.join(INSTANCES_DIR).join(id))
}

/// Versión instalada (`version.txt`), o `""`.
pub fn installed_version(data_folder: &Path, id: &str) -> String {
    instance_dir(data_folder, id)
        .ok()
        .and_then(|d| fs::read_to_string(d.join("version.txt")).ok())
        .map(|s| s.trim().to_owned())
        .unwrap_or_default()
}

/// RAM guardada por cliente, en GB.
pub fn load_ram(data_folder: &Path) -> BTreeMap<String, f64> {
    fs::read(data_folder.join("Data").join(RAM_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Versión PvP elegida la última vez (`Data/tecniclient_pvp.txt`).
pub fn load_pvp(data_folder: &Path) -> Option<String> {
    let id = fs::read_to_string(data_folder.join("Data").join(PVP_FILE)).ok()?;
    let id = id.trim();
    valid_id(id).then(|| id.to_owned())
}

/// Recuerda la versión PvP elegida.
pub fn save_pvp(data_folder: &Path, id: &str) -> Result<(), McError> {
    if !valid_id(id) {
        return Err(McError::new(McErrorCode::Rejected, "Datos no válidos."));
    }
    let dir = data_folder.join("Data");
    fs::create_dir_all(&dir).map_err(|e| McError::io("No se pudo guardar la versión PvP", &e))?;
    fs::write(dir.join(PVP_FILE), id).map_err(|e| McError::io("No se pudo guardar la versión PvP", &e))
}

/// Guarda la RAM (GB, 1–16) de un cliente.
pub fn save_ram(data_folder: &Path, id: &str, gb: f64) -> Result<(), McError> {
    if !valid_id(id) || !gb.is_finite() {
        return Err(McError::new(McErrorCode::Rejected, "Datos no válidos."));
    }
    let mut map = load_ram(data_folder);
    map.insert(id.to_owned(), gb.clamp(1.0, 16.0));
    let dir = data_folder.join("Data");
    fs::create_dir_all(&dir).map_err(|e| McError::io("No se pudo guardar la RAM", &e))?;
    let json = serde_json::to_vec(&map).expect("mapa serializable");
    fs::write(dir.join(RAM_FILE), json).map_err(|e| McError::io("No se pudo guardar la RAM", &e))
}

/// Deja el cliente en su versión publicada: si `version.txt` ya coincide no hace nada. Devuelve
/// `true` si descargó.
pub fn ensure_installed(
    data_folder: &Path,
    client: &Client,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
    on_progress: &dyn Fn(&Progress),
) -> Result<bool, McError> {
    let dir = instance_dir(data_folder, &client.id)?;
    let from_list = |d: &Path| {
        fs::read_to_string(d.join(FILES_MARK)).map_or(false, |s| s.trim() == client.version.trim())
    };
    if installed_version(data_folder, &client.id) == client.version.trim()
        && (client.archivos.is_empty() || from_list(&dir))
    {
        return Ok(false);
    }
    if client.archivos.is_empty() {
        let expected = sha256_ok(&client.sha256)?;
        kero_minecraft::net::check_url(&client.modpack_url)?;
        replace_mods(&dir, client, |new| {
            let zip = dir.join("modpack_temp.zip");
            let got = download_zip(&client.modpack_url, &zip, fetcher, cancel, on_progress).and_then(|got| {
                if got != expected {
                    return Err(McError::new(
                        McErrorCode::DownloadCorrupt,
                        "El paquete descargado no coincide con el hash publicado. Instalación bloqueada.",
                    ));
                }
                cancel.check()?;
                extract(&zip, new)
            });
            let _ = fs::remove_file(&zip);
            got?;
            cancel.check()
        })?;
    } else {
        let files = check_files(&client.archivos)?;
        replace_mods(&dir, client, |new| {
            download_files(&files, &dir.join("mods"), new, fetcher, cancel, on_progress)
        })?;
        fs::write(dir.join(FILES_MARK), client.version.trim())
            .map_err(|e| McError::io("No se pudo guardar la versión", &e))?;
    }
    Ok(true)
}

/// El sha256 en minúsculas, o error si falta o no lo es.
fn sha256_ok(s: &str) -> Result<String, McError> {
    let s = s.trim().to_ascii_lowercase();
    if s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(McError::new(
            McErrorCode::Rejected,
            "El cliente no tiene hash de verificación publicado. Instalación bloqueada.",
        ));
    }
    Ok(s)
}

/// Llena `mods.new` con `fill`, lo pone en lugar de `mods` y escribe `version.txt`. Si algo falla,
/// `mods` queda como estaba.
fn replace_mods(
    dir: &Path,
    client: &Client,
    fill: impl FnOnce(&Path) -> Result<(), McError>,
) -> Result<(), McError> {
    fs::create_dir_all(dir).map_err(|e| McError::io("No se pudo crear la carpeta", &e))?;
    let mods = dir.join("mods");
    let mods_new = dir.join("mods.new");
    let mods_old = dir.join("mods.old");
    let _ = fs::remove_dir_all(&mods_new);
    let result = fill(&mods_new).and_then(|()| {
        let _ = fs::remove_dir_all(&mods_old);
        if mods.exists() {
            fs::rename(&mods, &mods_old)
                .map_err(|e| McError::io("No se pudo cambiar la carpeta mods", &e))?;
        }
        if let Err(e) = fs::rename(&mods_new, &mods) {
            if !mods.exists() && mods_old.exists() {
                let _ = fs::rename(&mods_old, &mods);
            }
            return Err(McError::io("No se pudo cambiar la carpeta mods", &e));
        }
        let _ = fs::remove_dir_all(&mods_old);
        fs::write(dir.join("version.txt"), client.version.trim())
            .map_err(|e| McError::io("No se pudo guardar la versión", &e))
    });
    if result.is_err() {
        let _ = fs::remove_dir_all(&mods_new);
    }
    result
}

/// Descarga el zip y devuelve su sha256.
fn download_zip(
    url: &str,
    out: &Path,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
    on_progress: &dyn Fn(&Progress),
) -> Result<String, McError> {
    let progress = |done: u64| {
        on_progress(&Progress {
            stage: Stage::Downloading,
            files_done: 0,
            files_total: 1,
            bytes_done: done,
            bytes_total: 0,
            current: Some(kero_minecraft::net::short(url).to_owned()),
        })
    };
    progress(0);
    let file = fs::File::create(out).map_err(|e| McError::io("No se pudo crear el zip", &e))?;
    let mut sink = HashingWriter {
        inner: io::BufWriter::new(file),
        hash: Sha256::new(),
        done: 0,
        report: &progress,
    };
    fetcher.fetch(url, MAX_ZIP, &mut sink, cancel)?;
    sink.inner
        .flush()
        .map_err(|e| McError::io("No se pudo guardar el zip", &e))?;
    Ok(hex(&sink.hash.finalize()))
}

/// Revisa la lista antes de descargar nada: nombres que no salen de `mods`, sin repetir, hash y
/// servidor permitido.
fn check_files(files: &[ModFile]) -> Result<Vec<ModFile>, McError> {
    let bad = |m: String| McError::new(McErrorCode::Rejected, m);
    if files.len() > MAX_FILES {
        return Err(bad("El cliente tiene demasiados archivos.".into()));
    }
    let mut seen = std::collections::BTreeSet::new();
    files
        .iter()
        .map(|f| {
            let n = f.nombre.as_str();
            let ok = n.len() <= 200
                && n.to_ascii_lowercase().ends_with(".jar")
                && !n.starts_with('.')
                && !n.chars().any(|c| c.is_control() || "/\\:*?\"<>|".contains(c));
            if !ok || !seen.insert(n.to_ascii_lowercase()) {
                return Err(bad(format!("Nombre de archivo no permitido en el cliente: {n}")));
            }
            kero_minecraft::net::check_url(&f.url)?;
            Ok(ModFile { sha256: sha256_ok(&f.sha256)?, ..f.clone() })
        })
        .collect()
}

/// Deja en `new` todos los archivos: los que ya estén en `old` con el mismo hash se copian y el
/// resto se descarga (varios a la vez).
fn download_files(
    files: &[ModFile],
    old: &Path,
    new: &Path,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
    on_progress: &dyn Fn(&Progress),
) -> Result<(), McError> {
    fs::create_dir_all(new).map_err(|e| McError::io("No se pudo crear la carpeta", &e))?;
    let bytes_total = files.iter().map(|f| f.tamano).sum();
    let next = AtomicUsize::new(0);
    let (tx, rx) = mpsc::channel();
    std::thread::scope(|s| {
        for _ in 0..PARALLEL.min(files.len()) {
            let (tx, next) = (tx.clone(), &next);
            s.spawn(move || {
                while let Some(f) = files.get(next.fetch_add(1, Ordering::SeqCst)) {
                    let r = cancel.check().and_then(|()| get_file(f, old, new, fetcher, cancel));
                    let stop = r.is_err();
                    if tx.send((f, r)).is_err() || stop {
                        break;
                    }
                }
            });
        }
        drop(tx);
        // El aviso de progreso se da desde este hilo.
        let mut p = Progress {
            stage: Stage::Downloading,
            files_done: 0,
            files_total: files.len(),
            bytes_done: 0,
            bytes_total,
            current: None,
        };
        on_progress(&p);
        for (f, r) in rx {
            if let Err(e) = r {
                // Que los demás hilos no empiecen otro archivo.
                next.store(files.len(), Ordering::SeqCst);
                return Err(e);
            }
            p.files_done += 1;
            p.bytes_done += f.tamano;
            p.current = Some(f.nombre.clone());
            on_progress(&p);
        }
        cancel.check()
    })
}

fn get_file(
    f: &ModFile,
    old: &Path,
    new: &Path,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
) -> Result<(), McError> {
    let have = fs::read(old.join(&f.nombre)).ok().filter(|b| hex(&Sha256::digest(b)) == f.sha256);
    let bytes = match have {
        Some(b) => b,
        None => {
            let mut b = Vec::new();
            fetcher.fetch(&f.url, MAX_FILE, &mut b, cancel)?;
            if hex(&Sha256::digest(&b)) != f.sha256 {
                return Err(McError::new(
                    McErrorCode::DownloadCorrupt,
                    format!("{} no coincide con el hash publicado. Instalación bloqueada.", f.nombre),
                ));
            }
            b
        }
    };
    fs::write(new.join(&f.nombre), bytes).map_err(|e| McError::io("No se pudo guardar el mod", &e))
}

struct HashingWriter<'a, W: Write> {
    inner: W,
    hash: Sha256,
    done: u64,
    report: &'a dyn Fn(u64),
}

impl<W: Write> Write for HashingWriter<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hash.update(&buf[..n]);
        let before = self.done / (1 << 20);
        self.done += n as u64;
        if self.done / (1 << 20) != before {
            (self.report)(self.done);
        }
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Extrae el zip en `dest`. Rechaza rutas que salgan de `dest`.
fn extract(zip_path: &Path, dest: &Path) -> Result<(), McError> {
    let bad = |m: String| McError::new(McErrorCode::DownloadCorrupt, m);
    let file = fs::File::open(zip_path).map_err(|e| McError::io("No se pudo abrir el zip", &e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| bad(format!("Zip no válido: {e}")))?;
    fs::create_dir_all(dest).map_err(|e| McError::io("No se pudo crear la carpeta", &e))?;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| bad(format!("Zip no válido: {e}")))?;
        let rel = entry
            .enclosed_name()
            .map(Path::to_path_buf)
            .ok_or_else(|| {
                McError::new(McErrorCode::Rejected, "El zip tiene una ruta no permitida.")
            })?;
        let out = dest.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out).map_err(|e| McError::io("No se pudo extraer", &e))?;
            continue;
        }
        if let Some(p) = out.parent() {
            fs::create_dir_all(p).map_err(|e| McError::io("No se pudo extraer", &e))?;
        }
        let mut f = fs::File::create(&out).map_err(|e| McError::io("No se pudo extraer", &e))?;
        io::copy(&mut entry, &mut f).map_err(|e| McError::io("No se pudo extraer", &e))?;
    }
    Ok(())
}
