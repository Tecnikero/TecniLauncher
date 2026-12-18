//! Instalación verificada de una versión Vanilla y del Java de Mojang que pide.
//!
//! Todo se guarda bajo una raíz de Minecraft: en la app, `Global/` de `.TecniLauncher` (la misma
//! carpeta compartida que usaba el launcher WPF con CmlLib, ver [`Layout::at`]):
//!
//! ```text
//! <raíz>/
//!   versions/<id>/<id>.json, <id>.jar
//!   libraries/…
//!   assets/indexes/<índice>.json, assets/objects/xx/<hash>, assets/log_configs/…
//!   runtime/<componente>/<sistema>/…  (+ <sistema>.manifest.json)
//!   natives/<id>/                      (LWJGL extrae aquí sus bibliotecas)
//!   kero-install.lock                  (mientras se instala)
//! ```
//!
//! - Cada archivo tiene tamaño y SHA-1 publicados por Mojang. Si ya existe y coincide, no se
//!   descarga. Si no, se descarga a `<archivo>.kero-part`, se comprueba y solo entonces se
//!   renombra: nunca queda un archivo a medias con su nombre final.
//! - Si los metadatos ya están en disco, repetir no hace ninguna petición de red.
//! - Un `Global/` del WPF se aprovecha tal cual: `versions`, `libraries` y `assets` tienen el
//!   formato de Mojang y pasan la comprobación sin descargar. Java no: CmlLib lo guarda en
//!   `runtime/<sistema>/<componente>/`, así que Next instala el suyo al lado sin tocar aquel.
//! - Cancelar es seguro en cualquier momento de la instalación.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

use serde::Serialize;
use sha1::{Digest, Sha1};

use crate::error::{McError, McErrorCode};
use crate::meta::{
    rules_allow, AssetIndex, JavaRuntimes, RuntimeFile, RuntimeManifest, VersionJson,
    VersionManifest, JAVA_RUNTIMES_URL, VERSION_MANIFEST_URL,
};
use crate::net::{check_url, short, Cancel, Fetcher};
use crate::platform::Platform;

/// Descargas a la vez.
const WORKERS: usize = 8;
const MAX_META_BYTES: u64 = 32 * 1024 * 1024;
pub const LOCK_FILE: &str = "kero-install.lock";
/// Intentos por archivo.
const DOWNLOAD_TRIES: u64 = 3;
const PART_SUFFIX: &str = ".kero-part";

/// Carpeta compartida de archivos del juego (`<datos>/minecraft`).
#[derive(Debug, Clone)]
pub struct Layout {
    root: PathBuf,
}

impl Layout {
    /// `data_folder` es una carpeta de datos con la raíz en `minecraft/` (absoluta).
    pub fn new(data_folder: &Path) -> Self {
        Self::at(&data_folder.join("minecraft"))
    }
    /// Raíz de Minecraft exacta (absoluta), p. ej. `%APPDATA%\.TecniLauncher\Global`.
    pub fn at(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn version_dir(&self, id: &str) -> PathBuf {
        self.root.join("versions").join(id)
    }
    pub fn version_json(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}.json"))
    }
    pub fn client_jar(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}.jar"))
    }
    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }
    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }
    pub fn natives(&self, id: &str) -> PathBuf {
        self.root.join("natives").join(id)
    }
    pub fn runtime_dir(&self, component: &str, key: &str) -> PathBuf {
        self.root.join("runtime").join(component).join(key)
    }
    fn runtime_manifest(&self, component: &str, key: &str) -> PathBuf {
        self.root
            .join("runtime")
            .join(component)
            .join(format!("{key}.manifest.json"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Datos de la versión, de Java y del índice de recursos.
    Metadata,
    /// Comprobando lo que ya hay en disco.
    Checking,
    /// Descargando lo que falta o está dañado.
    Downloading,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub stage: Stage,
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    /// Archivo en curso (solo el nombre), para mostrarlo.
    pub current: Option<String>,
}

/// Resultado de una instalación correcta.
#[derive(Debug, Clone)]
pub struct Installed {
    pub version: VersionJson,
    pub java: PathBuf,
    pub java_version: String,
    /// Archivos que hubo que descargar (0 si ya estaba todo).
    pub downloaded_files: usize,
    pub downloaded_bytes: u64,
    /// Peticiones de red hechas (metadatos incluidos).
    pub requests: usize,
}

/// Un archivo a tener: dónde, de dónde y cómo comprobarlo.
#[derive(Debug, Clone)]
struct Entry {
    url: String,
    sha1: String,
    size: u64,
    dest: PathBuf,
    executable: bool,
}

/// Une una ruta relativa de un manifiesto a una carpeta, sin dejar salir de ella.
pub fn safe_join(base: &Path, rel: &str) -> Result<PathBuf, McError> {
    let reject = || {
        McError::new(
            McErrorCode::Rejected,
            format!("Se rechazó una ruta no válida en los datos de Mojang: {rel}"),
        )
    };
    if rel.is_empty() || rel.contains('\\') || rel.contains(':') || rel.contains('\0') {
        return Err(reject());
    }
    let p = Path::new(rel);
    let mut out = base.to_path_buf();
    let mut any = false;
    for c in p.components() {
        match c {
            Component::Normal(s) => {
                out.push(s);
                any = true;
            }
            _ => return Err(reject()),
        }
    }
    if any {
        Ok(out)
    } else {
        Err(reject())
    }
}

fn is_sha1(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Bloqueo de la carpeta de Minecraft mientras se instala. Lo suelta el sistema si Next se cierra.
pub(crate) struct InstallLock(#[allow(dead_code)] kero_storage::FileLock);

impl InstallLock {
    pub(crate) fn acquire(layout: &Layout) -> Result<Self, McError> {
        fs::create_dir_all(layout.root())
            .map_err(|e| McError::io("No se pudo crear la carpeta minecraft", &e))?;
        let path = layout.root().join(LOCK_FILE);
        match kero_storage::FileLock::acquire(&path) {
            Ok(Some(lock)) => Ok(Self(lock)),
            Ok(None) => Err(McError::new(
                McErrorCode::InstallLocked,
                format!(
                    "Otra instalación está usando {} ({LOCK_FILE}).",
                    layout.root().display()
                ),
            )),
            Err(e) => Err(McError::io("No se pudo crear el bloqueo", &e)),
        }
    }
}

/// Contador de peticiones y acceso a la red, compartido entre hilos.
struct Net<'a> {
    fetcher: &'a dyn Fetcher,
    cancel: &'a Cancel,
    requests: AtomicUsize,
}

impl Net<'_> {
    fn get_bytes(&self, url: &str, max: u64) -> Result<Vec<u8>, McError> {
        check_url(url)?;
        self.requests.fetch_add(1, Ordering::Relaxed);
        let mut buf = Vec::new();
        self.fetcher.fetch(url, max, &mut buf, self.cancel)?;
        Ok(buf)
    }

    /// Descarga comprobando tamaño y hash; devuelve los bytes.
    fn get_verified(&self, url: &str, sha1: &str, size: u64) -> Result<Vec<u8>, McError> {
        let bytes = self.get_bytes(url, size)?;
        if bytes.len() as u64 != size || hex_sha1(&bytes) != sha1.to_ascii_lowercase() {
            return Err(corrupt(url));
        }
        Ok(bytes)
    }
}

fn corrupt(url: &str) -> McError {
    McError::new(
        McErrorCode::DownloadCorrupt,
        format!(
            "{} no coincide con lo publicado por Mojang (hash o tamaño).",
            short(url)
        ),
    )
}

pub(crate) fn hex_sha1(bytes: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(bytes);
    hex(&h.finalize())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-1 de un archivo, o `None` si no se puede leer.
pub(crate) fn file_sha1(path: &Path) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let mut h = Sha1::new();
    io::copy(&mut f, &mut h).ok()?;
    Some(hex(&h.finalize()))
}

/// ¿El archivo existe con el tamaño y el hash esperados?
fn file_ok(path: &Path, size: u64, sha1: &str) -> bool {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() && m.len() == size => {
            file_sha1(path).as_deref() == Some(&sha1.to_ascii_lowercase()[..])
        }
        _ => false,
    }
}

/// Escribe `bytes` en `dest` pasando por un temporal.
pub(crate) fn write_atomic(dest: &Path, bytes: &[u8]) -> Result<(), McError> {
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir).map_err(|e| McError::io("No se pudo crear la carpeta", &e))?;
    }
    let part = part_path(dest);
    let res = (|| -> io::Result<()> {
        let mut f = fs::File::create(&part)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&part, dest)
    })();
    res.map_err(|e| {
        let _ = fs::remove_file(&part);
        McError::io(&format!("No se pudo guardar {}", dest.display()), &e)
    })
}

fn part_path(dest: &Path) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(PART_SUFFIX);
    PathBuf::from(s)
}

pub(crate) fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Comprueba que esta entrega sabe instalar la versión. Se hace antes de descargar nada grande.
pub fn check_supported(v: &VersionJson) -> Result<(), McError> {
    let unsupported = |why: &str| {
        McError::new(
            McErrorCode::UnsupportedVersion,
            format!(
                "Next todavía no sabe instalar Minecraft {} ({why}).",
                v.id
            ),
        )
    };
    if v.arguments.is_none() && v.minecraft_arguments.is_none() {
        return Err(unsupported("no tiene argumentos de arranque"));
    }
    if v.java_version.is_none() {
        return Err(unsupported("no indica qué Java necesita"));
    }
    Ok(())
}

/// Instala (o comprueba) la versión `version_id` y su Java. Solo escribe bajo `layout`.
pub fn install(
    layout: &Layout,
    version_id: &str,
    platform: Platform,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
    on_progress: &(dyn Fn(&Progress) + Sync),
) -> Result<Installed, McError> {
    validate_version_id(version_id)?;
    let _lock = InstallLock::acquire(layout)?;
    let net = Net {
        fetcher,
        cancel,
        requests: AtomicUsize::new(0),
    };
    let report = |p: Progress| on_progress(&p);
    let meta_progress = |current: &str| {
        report(Progress {
            stage: Stage::Metadata,
            files_done: 0,
            files_total: 0,
            bytes_done: 0,
            bytes_total: 0,
            current: Some(current.to_owned()),
        })
    };

    // 1. Datos de la versión.
    meta_progress("datos de la versión");
    let version = load_version(layout, version_id, &net)?;
    check_supported(&version)?;
    let java = version.java_version.clone().expect("comprobado arriba");

    // 2. Java de Mojang (antes de bajar cientos de MB: si no hay Java para este sistema, se dice ya).
    meta_progress("Java de Mojang");
    let key = platform
        .runtime_key()
        .ok_or_else(|| no_java(&java.component, platform))?;
    let (runtime, java_version) = load_runtime(layout, &java.component, key, platform, &net)?;
    let runtime_dir = layout.runtime_dir(&java.component, key);

    // 3. Índice de recursos.
    meta_progress("índice de recursos");
    let index_path = layout
        .assets()
        .join("indexes")
        .join(format!("{}.json", safe_name(&version.asset_index.id)?));
    let ai = &version.asset_index;
    let assets: AssetIndex = if file_ok(&index_path, ai.size, &ai.sha1) {
        read_json(&index_path).ok_or_else(|| corrupt(&ai.url))?
    } else {
        let bytes = net.get_verified(&ai.url, &ai.sha1, ai.size)?;
        let parsed = serde_json::from_slice(&bytes).map_err(|_| corrupt(&ai.url))?;
        write_atomic(&index_path, &bytes)?;
        parsed
    };

    // 4. Lista completa de archivos.
    let mut entries = Vec::new();
    let mut natives: Vec<(PathBuf, Vec<String>)> = Vec::new();
    let client = &version.downloads.client;
    entries.push(entry(
        &client.url,
        &client.sha1,
        client.size,
        layout.client_jar(&version.id),
        false,
    )?);
    for lib in &version.libraries {
        if !rules_allow(&lib.rules, platform) {
            continue;
        }
        if let Some(a) = lib.downloads.as_ref().and_then(|d| d.artifact.as_ref()) {
            let rel = a.path.as_deref().ok_or_else(|| {
                McError::new(
                    McErrorCode::Rejected,
                    format!("La biblioteca {} no tiene ruta.", lib.name),
                )
            })?;
            entries.push(entry(
                &a.url,
                &a.sha1,
                a.size,
                safe_join(&layout.libraries(), rel)?,
                false,
            )?);
        }
        // Versiones antiguas: jar de natives que se extrae después.
        if let Some(n) = lib.native_download(platform) {
            let rel = n.path.as_deref().ok_or_else(|| {
                McError::new(
                    McErrorCode::Rejected,
                    format!("Los natives de {} no tienen ruta.", lib.name),
                )
            })?;
            let dest = safe_join(&layout.libraries(), rel)?;
            natives.push((
                dest.clone(),
                lib.extract.clone().unwrap_or_default().exclude,
            ));
            entries.push(entry(&n.url, &n.sha1, n.size, dest, false)?);
        }
    }
    if let Some(log) = version.logging.as_ref().and_then(|l| l.client.as_ref()) {
        let f = &log.file;
        let dest = layout.assets().join("log_configs").join(safe_name(&f.id)?);
        entries.push(entry(&f.url, &f.sha1, f.size, dest, false)?);
    }
    let mut seen = BTreeSet::new();
    for obj in assets.objects.values() {
        let h = obj.hash.to_ascii_lowercase();
        if !is_sha1(&h) {
            return Err(McError::new(
                McErrorCode::Rejected,
                "Índice de recursos con un hash no válido.",
            ));
        }
        if !seen.insert(h.clone()) {
            continue;
        }
        let url = format!("https://resources.download.minecraft.net/{}/{h}", &h[..2]);
        let dest = layout.assets().join("objects").join(&h[..2]).join(&h);
        entries.push(entry(&url, &h, obj.size, dest, false)?);
    }
    let mut links = Vec::new();
    let mut dirs = Vec::new();
    for (rel, f) in &runtime.files {
        let dest = safe_join(&runtime_dir, rel)?;
        match f {
            RuntimeFile::File {
                downloads,
                executable,
            } => {
                let d = &downloads.raw;
                entries.push(entry(&d.url, &d.sha1, d.size, dest, *executable)?);
            }
            RuntimeFile::Directory => dirs.push(dest),
            RuntimeFile::Link { target } => links.push((rel.clone(), dest, target.clone())),
        }
    }

    // Mojang repite bibliotecas (en 1.15.2, text2speech sale dos veces): dos descargas del mismo
    // archivo a la vez se pisarían el temporal.
    let mut dests = std::collections::HashSet::new();
    entries.retain(|e| dests.insert(e.dest.clone()));

    // 5. Comprobar lo que hay.
    let files_total = entries.len();
    let bytes_total: u64 = entries.iter().map(|e| e.size).sum();
    let checked = AtomicUsize::new(0);
    let missing = Mutex::new(Vec::new());
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..WORKERS {
            s.spawn(|| loop {
                if cancel.is_cancelled() {
                    return;
                }
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(e) = entries.get(i) else { return };
                if !file_ok(&e.dest, e.size, &e.sha1) {
                    missing.lock().unwrap().push(i);
                }
                let done = checked.fetch_add(1, Ordering::Relaxed) + 1;
                if done % 64 == 0 || done == files_total {
                    report(Progress {
                        stage: Stage::Checking,
                        files_done: done,
                        files_total,
                        bytes_done: 0,
                        bytes_total,
                        current: None,
                    });
                }
            });
        }
    });
    cancel.check()?;
    let mut missing = missing.into_inner().unwrap();
    missing.sort_unstable();

    // 6. Descargar lo que falta.
    let dl_total: u64 = missing.iter().map(|&i| entries[i].size).sum();
    let dl_bytes = AtomicU64::new(0);
    let dl_files = AtomicUsize::new(0);
    let first_error: Mutex<Option<McError>> = Mutex::new(None);
    let stop = Cancel::new();
    if !missing.is_empty() {
        let next = AtomicUsize::new(0);
        let finished = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..WORKERS {
                s.spawn(|| {
                    worker_loop(
                        &next,
                        &missing,
                        &entries,
                        &net,
                        &stop,
                        cancel,
                        &dl_bytes,
                        &dl_files,
                        dl_total,
                        &first_error,
                        &report,
                    );
                    finished.fetch_add(1, Ordering::SeqCst);
                });
            }
            // La cancelación del usuario se propaga a las descargas en curso.
            s.spawn(|| {
                while finished.load(Ordering::SeqCst) < WORKERS {
                    if cancel.is_cancelled() {
                        stop.cancel();
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            });
        });
    }
    cancel.check()?;
    if let Some(e) = first_error.into_inner().unwrap() {
        return Err(e);
    }

    // 7. Carpetas y enlaces del runtime.
    for d in &dirs {
        fs::create_dir_all(d)
            .map_err(|e| McError::io("No se pudo crear una carpeta de Java", &e))?;
    }
    for (rel, dest, target) in &links {
        make_link(&runtime_dir, rel, dest, target)?;
    }
    fs::create_dir_all(layout.natives(&version.id))
        .map_err(|e| McError::io("No se pudo crear la carpeta de natives", &e))?;
    for (jar, exclude) in &natives {
        extract_natives(jar, &exclude[..], &layout.natives(&version.id))?;
    }

    let java_path = safe_join(&runtime_dir, platform.java_relative_path())?;
    if !java_path.is_file() {
        return Err(McError::new(
            McErrorCode::JavaUnavailable,
            format!(
                "El Java de Mojang descargado no tiene {}.",
                platform.java_relative_path()
            ),
        ));
    }

    Ok(Installed {
        version,
        java: java_path,
        java_version,
        downloaded_files: dl_files.into_inner(),
        downloaded_bytes: dl_bytes.into_inner(),
        requests: net.requests.into_inner(),
    })
}

#[allow(clippy::too_many_arguments)]
/// Solo el Java de Mojang `component` (sin versión de Minecraft). Lo usa el instalador de Forge
/// 1.13.x, que con el Java 8 de su versión genera jars que no pasan su propia comprobación.
/// Quien llama ya tiene el bloqueo de instalación.
pub(crate) fn runtime_java(
    layout: &Layout,
    component: &str,
    platform: Platform,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
) -> Result<PathBuf, McError> {
    let net = Net {
        fetcher,
        cancel,
        requests: AtomicUsize::new(0),
    };
    let key = platform.runtime_key().ok_or_else(|| no_java(component, platform))?;
    let (runtime, _) = load_runtime(layout, component, key, platform, &net)?;
    let runtime_dir = layout.runtime_dir(component, key);
    let mut links = Vec::new();
    for (rel, f) in &runtime.files {
        let dest = safe_join(&runtime_dir, rel)?;
        match f {
            RuntimeFile::File { downloads, executable } => {
                let d = &downloads.raw;
                let e = entry(&d.url, &d.sha1, d.size, dest, *executable)?;
                if file_ok(&e.dest, e.size, &e.sha1) {
                    continue;
                }
                let mut tries = 1;
                loop {
                    cancel.check()?;
                    match download_entry(&net, &e, cancel, &|_| {}) {
                        Err(err)
                            if tries < DOWNLOAD_TRIES
                                && matches!(err.code, McErrorCode::Network | McErrorCode::DownloadCorrupt) =>
                        {
                            std::thread::sleep(std::time::Duration::from_millis(250 * tries));
                            tries += 1;
                        }
                        r => break r?,
                    }
                }
            }
            RuntimeFile::Directory => {
                fs::create_dir_all(&dest).map_err(|e| McError::io("No se pudo crear una carpeta de Java", &e))?
            }
            RuntimeFile::Link { target } => links.push((rel.clone(), dest, target.clone())),
        }
    }
    for (rel, dest, target) in &links {
        make_link(&runtime_dir, rel, dest, target)?;
    }
    let java = safe_join(&runtime_dir, platform.java_relative_path())?;
    if !java.is_file() {
        return Err(McError::new(
            McErrorCode::JavaUnavailable,
            format!("El Java de Mojang descargado no tiene {}.", platform.java_relative_path()),
        ));
    }
    Ok(java)
}

fn worker_loop(
    next: &AtomicUsize,
    missing: &[usize],
    entries: &[Entry],
    net: &Net<'_>,
    stop: &Cancel,
    cancel: &Cancel,
    dl_bytes: &AtomicU64,
    dl_files: &AtomicUsize,
    dl_total: u64,
    first_error: &Mutex<Option<McError>>,
    report: &(dyn Fn(Progress) + Sync),
) {
    loop {
        if cancel.is_cancelled() || stop.is_cancelled() {
            return;
        }
        let k = next.fetch_add(1, Ordering::Relaxed);
        let Some(&i) = missing.get(k) else { return };
        let e = &entries[i];
        let attempt = std::cell::Cell::new(0u64);
        let progress = |bytes: u64| {
            attempt.set(attempt.get() + bytes);
            let b = dl_bytes.fetch_add(bytes, Ordering::Relaxed) + bytes;
            report(Progress {
                stage: Stage::Downloading,
                files_done: dl_files.load(Ordering::Relaxed),
                files_total: missing.len(),
                bytes_done: b,
                bytes_total: dl_total,
                current: Some(short(&e.url).to_owned()),
            });
        };
        // Un corte o un archivo que llega dañado se repite antes de dar la instalación por mala.
        let mut tries = 1;
        let result = loop {
            attempt.set(0);
            match download_entry(net, e, stop, &progress) {
                Err(err)
                    if tries < DOWNLOAD_TRIES
                        && !stop.is_cancelled()
                        && matches!(
                            err.code,
                            McErrorCode::Network | McErrorCode::DownloadCorrupt
                        ) =>
                {
                    dl_bytes.fetch_sub(attempt.get(), Ordering::Relaxed);
                    std::thread::sleep(std::time::Duration::from_millis(250 * tries));
                    tries += 1;
                }
                r => break r,
            }
        };
        match result {
            Ok(()) => {
                dl_files.fetch_add(1, Ordering::Relaxed);
            }
            Err(err) => {
                let mut slot = first_error.lock().unwrap();
                // La parada causada por otro error (o por cancelar) no tapa el error real.
                if slot.is_none() && (err.code != McErrorCode::Cancelled || cancel.is_cancelled()) {
                    *slot = Some(err);
                }
                stop.cancel();
                return;
            }
        }
    }
}

fn entry(
    url: &str,
    sha1: &str,
    size: u64,
    dest: PathBuf,
    executable: bool,
) -> Result<Entry, McError> {
    check_url(url)?;
    if !is_sha1(sha1) {
        return Err(McError::new(
            McErrorCode::Rejected,
            format!("{} no tiene un hash válido.", short(url)),
        ));
    }
    Ok(Entry {
        url: url.to_owned(),
        sha1: sha1.to_ascii_lowercase(),
        size,
        dest,
        executable,
    })
}

/// Nombre de archivo sin carpetas (IDs de índice y de logging).
pub(crate) fn safe_name(s: &str) -> Result<&str, McError> {
    let ok = !s.is_empty()
        && s.len() <= 64
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    if ok {
        Ok(s)
    } else {
        Err(McError::new(
            McErrorCode::Rejected,
            format!("Nombre no válido en los datos de Mojang: {s}"),
        ))
    }
}

/// Las versiones válidas en el manifiesto son cortas y sin rutas.
pub fn validate_version_id(id: &str) -> Result<(), McError> {
    let ok = !id.is_empty()
        && id.len() <= 48
        && id != "."
        && id != ".."
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+ ".contains(&b))
        && !id.starts_with(' ')
        && !id.ends_with(' ');
    if ok {
        Ok(())
    } else {
        Err(McError::new(
            McErrorCode::VersionNotFound,
            format!("«{id}» no es una versión de Minecraft válida."),
        ))
    }
}

fn load_version(layout: &Layout, id: &str, net: &Net<'_>) -> Result<VersionJson, McError> {
    let path = layout.version_json(id);
    if let Some(v) = read_json::<VersionJson>(&path) {
        if v.id == id {
            return Ok(v);
        }
    }
    let manifest: VersionManifest =
        serde_json::from_slice(&net.get_bytes(VERSION_MANIFEST_URL, MAX_META_BYTES)?)
            .map_err(|_| corrupt(VERSION_MANIFEST_URL))?;
    let entry = manifest
        .versions
        .iter()
        .find(|v| v.id == id)
        .ok_or_else(|| {
            McError::new(
                McErrorCode::VersionNotFound,
                format!("Mojang no tiene ninguna versión llamada «{id}»."),
            )
        })?;
    let bytes = net.get_bytes(&entry.url, MAX_META_BYTES)?;
    if hex_sha1(&bytes) != entry.sha1.to_ascii_lowercase() {
        return Err(corrupt(&entry.url));
    }
    let v: VersionJson = serde_json::from_slice(&bytes).map_err(|_| corrupt(&entry.url))?;
    if v.id != id {
        return Err(corrupt(&entry.url));
    }
    // Se comprueba antes de guardar: una versión no soportada no deja archivos.
    check_supported(&v)?;
    write_atomic(&path, &bytes)?;
    Ok(v)
}

/// Extrae un jar de natives (versiones antiguas) a `dest`, como el launcher oficial: todo salvo
/// las rutas excluidas (`META-INF/`). Solo rutas relativas seguras; no sobrescribe lo que ya está
/// igual.
pub(crate) fn extract_natives(jar: &Path, exclude: &[String], dest: &Path) -> Result<(), McError> {
    let bad = || {
        McError::new(
            McErrorCode::DownloadCorrupt,
            format!("No se pudieron extraer los natives de {}.", jar.display()),
        )
    };
    let file = fs::File::open(jar).map_err(|e| McError::io("No se pudo abrir un jar de natives", &e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| bad())?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|_| bad())?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().replace('\\', "/");
        if exclude.iter().any(|x| name.starts_with(x.as_str())) {
            continue;
        }
        let Some(rel) = f.enclosed_name().map(Path::to_path_buf) else {
            return Err(bad());
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let out = safe_join(dest, &rel)?;
        if out.metadata().map_or(false, |m| m.len() == f.size()) {
            continue;
        }
        let mut bytes = Vec::with_capacity(f.size() as usize);
        std::io::Read::read_to_end(&mut f, &mut bytes).map_err(|_| bad())?;
        write_atomic(&out, &bytes)?;
    }
    Ok(())
}

fn no_java(component: &str, platform: Platform) -> McError {
    McError::new(
        McErrorCode::JavaUnavailable,
        format!(
            "Falta Java ({component}) y Mojang no lo publica para este sistema ({} {}).",
            platform.rule_os(),
            platform.rule_arch()
        ),
    )
}

fn load_runtime(
    layout: &Layout,
    component: &str,
    key: &str,
    platform: Platform,
    net: &Net<'_>,
) -> Result<(RuntimeManifest, String), McError> {
    safe_name(component)?;
    let path = layout.runtime_manifest(component, key);
    let ver_path = path.with_extension("version");
    if let Some(m) = read_json::<RuntimeManifest>(&path) {
        let v = fs::read_to_string(&ver_path).unwrap_or_default();
        return Ok((m, v.trim().to_owned()));
    }
    let java_net = |e: McError| {
        if e.code == McErrorCode::Network {
            McError::new(
                McErrorCode::Network,
                format!(
                    "Falta Java ({component}) y no se pudo descargar: {}",
                    e.message
                ),
            )
        } else {
            e
        }
    };
    let all: JavaRuntimes = serde_json::from_slice(
        &net.get_bytes(JAVA_RUNTIMES_URL, MAX_META_BYTES)
            .map_err(java_net)?,
    )
    .map_err(|_| corrupt(JAVA_RUNTIMES_URL))?;
    let found = all
        .get(key)
        .and_then(|c| c.get(component))
        .and_then(|l| l.first())
        .ok_or_else(|| no_java(component, platform))?;
    let m = &found.manifest;
    let bytes = net
        .get_verified(&m.url, &m.sha1, m.size)
        .map_err(java_net)?;
    let parsed: RuntimeManifest = serde_json::from_slice(&bytes).map_err(|_| corrupt(&m.url))?;
    write_atomic(&path, &bytes)?;
    write_atomic(&ver_path, found.version.name.as_bytes())?;
    Ok((parsed, found.version.name.clone()))
}

/// Escritor que calcula el SHA-1 y avisa del avance.
struct HashingWriter<'a, W: Write> {
    inner: W,
    hasher: Sha1,
    written: u64,
    pending: u64,
    progress: &'a dyn Fn(u64),
}

impl<W: Write> Write for HashingWriter<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        self.written += n as u64;
        self.pending += n as u64;
        if self.pending >= 256 * 1024 {
            (self.progress)(self.pending);
            self.pending = 0;
        }
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn download_entry(
    net: &Net<'_>,
    e: &Entry,
    stop: &Cancel,
    progress: &dyn Fn(u64),
) -> Result<(), McError> {
    if let Some(dir) = e.dest.parent() {
        fs::create_dir_all(dir).map_err(|err| McError::io("No se pudo crear la carpeta", &err))?;
    }
    let part = part_path(&e.dest);
    let result = (|| -> Result<(), McError> {
        let file = fs::File::create(&part)
            .map_err(|err| McError::io(&format!("No se pudo crear {}", part.display()), &err))?;
        let mut w = HashingWriter {
            inner: io::BufWriter::new(file),
            hasher: Sha1::new(),
            written: 0,
            pending: 0,
            progress,
        };
        net.requests.fetch_add(1, Ordering::Relaxed);
        net.fetcher.fetch(&e.url, e.size, &mut w, stop)?;
        if w.pending > 0 {
            progress(w.pending);
        }
        let digest = hex(&w.hasher.finalize_reset());
        if w.written != e.size || digest != e.sha1 {
            return Err(corrupt(&e.url));
        }
        let file = w
            .inner
            .into_inner()
            .map_err(|err| McError::io("No se pudo escribir la descarga", err.error()))?;
        file.sync_all()
            .map_err(|err| McError::io("No se pudo escribir la descarga", &err))?;
        drop(file);
        set_executable(&part, e.executable)?;
        fs::rename(&part, &e.dest)
            .map_err(|err| McError::io(&format!("No se pudo guardar {}", e.dest.display()), &err))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

#[cfg(unix)]
fn set_executable(path: &Path, executable: bool) -> Result<(), McError> {
    use std::os::unix::fs::PermissionsExt;
    if executable {
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))
            .map_err(|e| McError::io("No se pudo marcar como ejecutable", &e))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn set_executable(_path: &Path, _executable: bool) -> Result<(), McError> {
    Ok(())
}

/// Enlace del runtime (solo macOS/Linux). El destino debe quedar dentro del runtime.
fn make_link(runtime_dir: &Path, rel: &str, dest: &Path, target: &str) -> Result<(), McError> {
    let reject = || {
        McError::new(
            McErrorCode::Rejected,
            format!("Se rechazó un enlace de Java que sale de su carpeta: {rel} → {target}"),
        )
    };
    if target.is_empty() || target.starts_with('/') || target.contains('\\') || target.contains(':')
    {
        return Err(reject());
    }
    // Resolver `target` relativo a la carpeta del enlace, sin tocar el disco.
    let mut parts: Vec<&str> = rel.split('/').collect();
    parts.pop();
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(reject());
                }
            }
            s => parts.push(s),
        }
    }
    let _resolved = safe_join(runtime_dir, &parts.join("/"))?;
    link_impl(dest, target)
}

#[cfg(unix)]
fn link_impl(dest: &Path, target: &str) -> Result<(), McError> {
    if let Ok(existing) = fs::read_link(dest) {
        if existing == Path::new(target) {
            return Ok(());
        }
    }
    if fs::symlink_metadata(dest).is_ok() {
        fs::remove_file(dest)
            .map_err(|e| McError::io("No se pudo sustituir un enlace de Java", &e))?;
    }
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir).map_err(|e| McError::io("No se pudo crear la carpeta", &e))?;
    }
    std::os::unix::fs::symlink(target, dest)
        .map_err(|e| McError::io("No se pudo crear un enlace de Java", &e))
}

#[cfg(not(unix))]
fn link_impl(_dest: &Path, _target: &str) -> Result<(), McError> {
    // Los runtimes de Windows no tienen enlaces.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_join_never_leaves_the_base() {
        let base = Path::new("/base");
        assert!(safe_join(base, "a/b/c.jar").is_ok());
        for bad in [
            "",
            "../x",
            "a/../../x",
            "/etc/passwd",
            "C:/x",
            "a\\b",
            "./",
            "a/./b/..",
        ] {
            assert!(safe_join(base, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn version_ids_are_plain() {
        assert!(validate_version_id("1.21.1").is_ok());
        assert!(validate_version_id("26.3").is_ok());
        for bad in ["", "..", "../1.21", "1.21/x", "a\\b"] {
            assert!(validate_version_id(bad).is_err(), "{bad}");
        }
    }
}
