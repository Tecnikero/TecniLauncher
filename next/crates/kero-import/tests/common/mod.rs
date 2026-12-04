//! Utilidades de prueba: solo carpetas temporales y datos falsos. Nunca datos reales.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

use serde_json::{json, Value};

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("kero-legacy")
        .join("tests")
        .join("fixtures")
        .join(name)
}

/// Contenido, fecha de modificación y lista de todo lo que hay bajo `dir`.
pub type Snapshot = BTreeMap<PathBuf, (Vec<u8>, Option<SystemTime>)>;

pub fn snapshot(dir: &Path) -> Snapshot {
    let mut out = BTreeMap::new();
    walk(dir, &mut out);
    out
}

fn walk(dir: &Path, out: &mut Snapshot) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.insert(path.clone(), (Vec::new(), None));
            walk(&path, out);
        } else {
            let modified = fs::metadata(&path).unwrap().modified().ok();
            out.insert(path.clone(), (fs::read(&path).unwrap(), modified));
        }
    }
}

pub fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// Carpeta temporal que se borra al terminar la prueba.
pub struct TempDir(PathBuf);

static COUNTER: AtomicU32 = AtomicU32::new(0);

impl TempDir {
    pub fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "kero-import-{tag}-{}-{nanos}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        // Forma resuelta, para comparar rutas sin sorpresas (nombres cortos, enlaces de /tmp…).
        Self(kero_storage::canonical(&path).unwrap())
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn join(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Perfil con el formato del WPF.
pub fn wpf_profile(name: &str, dir: &str) -> Value {
    json!({
        "Nombre": name,
        "Version": "1.21.1",
        "TipoLoader": "Fabric",
        "RutaCarpeta": dir,
        "SegundosJugados": 10,
        "ModoRendimientoActivado": false,
        "MemoriaRam": 4096,
        "VersionLoaderExacta": "0.16.0",
        "IconoPath": "/Resources/Icons/icon2.png",
        "TiempoJugadoFormateado": "0h 0m",
        "DetallesVisuales": "x"
    })
}

pub fn wpf_config() -> Value {
    json!({
        "UltimoNombreOffline": "Prueba_01",
        "MostrarSnapshots": false,
        "JuegoAncho": 1280,
        "JuegoAlto": 720,
        "PantallaCompleta": false,
        "EsTecniStudio": false,
        "IdiomaActual": "es-ES",
        "DiscordRpcActivado": true,
        "FuentePreferida": "Modrinth",
        "ConsolaDepuracionActiva": false,
        "UltimasNovedadesVistas": "1.6.3",
        "UltimoPerfil": "",
        "PreferirUltimaVersion": false
    })
}

/// Crea un origen falso `<root>/Data/{perfiles,config}.json`.
pub fn write_source(root: &Path, profiles: &[Value], config: Option<&Value>) {
    let data = root.join("Data");
    fs::create_dir_all(&data).unwrap();
    fs::write(
        data.join("perfiles.json"),
        serde_json::to_vec_pretty(&Value::Array(profiles.to_vec())).unwrap(),
    )
    .unwrap();
    if let Some(c) = config {
        fs::write(
            data.join("config.json"),
            serde_json::to_vec_pretty(c).unwrap(),
        )
        .unwrap();
    }
}

/// Archivos del destino que empiezan por `prefix`.
pub fn files_with_prefix(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    rd.filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
        .map(|e| e.path())
        .collect()
}
