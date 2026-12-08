//! Pruebas de las vistas de solo lectura. Solo carpetas temporales con datos falsos.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use kero_view::{library_view, ErrorCode, IconView};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p =
            std::env::temp_dir().join(format!("kero-view-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Self(kero_storage::canonical(&p).unwrap())
    }
    fn join(&self, s: &str) -> PathBuf {
        self.0.join(s)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kero-legacy/tests/fixtures")
        .join(name)
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            fs::copy(e.path(), t).unwrap();
        }
    }
}

type Snapshot = BTreeMap<PathBuf, (Vec<u8>, Option<SystemTime>)>;

fn snapshot(dir: &Path) -> Snapshot {
    let mut out = BTreeMap::new();
    fn walk(dir: &Path, out: &mut Snapshot) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                out.insert(p.clone(), (Vec::new(), None));
                walk(&p, out);
            } else {
                let m = fs::metadata(&p).unwrap().modified().ok();
                out.insert(p.clone(), (fs::read(&p).unwrap(), m));
            }
        }
    }
    walk(dir, &mut out);
    out
}

/// Copia de `.TecniLauncher` con datos falsos (fixture `normal`).
fn fake_store(tmp: &TempDir) -> PathBuf {
    let root = tmp.join("tecni");
    copy_dir(&fixture("normal"), &root);
    root
}

#[test]
fn library_lists_profiles_without_writing() {
    let tmp = TempDir::new("lib");
    let dest = fake_store(&tmp);
    let before = snapshot(&dest);

    let v = library_view(&dest).unwrap();
    assert!(v.has_data);
    assert_ne!(v.revision, 0);
    assert_eq!(v.profiles.len(), 5);
    let pack = v.profiles.iter().find(|p| p.name == "Pack Ñandú").unwrap();
    assert_eq!(pack.loader, "Forge");
    assert_eq!(pack.icon, IconView::Remote);
    assert!(pack.imported);
    let neo = v.profiles.iter().find(|p| p.name == "Neo").unwrap();
    assert_eq!(neo.loader, "NeoForge");
    assert_eq!(neo.icon, IconView::Builtin { index: 1 });
    let expected = if cfg!(windows) {
        "pending"
    } else {
        "incompatible"
    };
    assert_eq!(neo.game_dir_status.group, expected);
    // Tiempo jugado y último jugado salen de los archivos del WPF; el ID es el nombre.
    assert!(v.profiles.iter().any(|p| p.seconds_played > 0));
    assert_eq!(v.last_played_id.as_deref(), Some("Fabric Mods"));
    assert!(v.profiles.iter().all(|p| p.id == p.name));

    // Sin URLs de iconos hacia la interfaz.
    let json = serde_json::to_string(&v).unwrap();
    assert!(!json.contains("https://"), "{json}");
    for key in [
        "\"minecraftVersion\"",
        "\"gameDirStatus\"",
        "\"hasData\"",
        "\"secondsPlayed\"",
        "\"lastPlayedId\"",
    ] {
        assert!(json.contains(key), "falta {key}");
    }
    // Nada nuevo: ni bloqueo, ni temporales, ni copias.
    assert_eq!(snapshot(&dest), before);
}

#[test]
fn empty_folder_is_empty_library_and_stays_empty() {
    let tmp = TempDir::new("empty");
    let dir = tmp.join("vacia");
    fs::create_dir(&dir).unwrap();
    let v = library_view(&dir).unwrap();
    assert!(!v.has_data);
    assert!(v.profiles.is_empty());
    assert!(fs::read_dir(&dir).unwrap().next().is_none(), "no crea nada");
}

#[test]
fn missing_or_bad_folders_are_errors_and_nothing_is_created() {
    let tmp = TempDir::new("missing");
    let missing = tmp.join("no-existe");
    assert_eq!(
        library_view(&missing).unwrap_err().code,
        ErrorCode::FolderNotFound
    );
    assert!(!missing.exists());

    let file = tmp.join("archivo.txt");
    fs::write(&file, b"x").unwrap();
    assert_eq!(library_view(&file).unwrap_err().code, ErrorCode::NotAFolder);

    assert_eq!(
        library_view(Path::new("relativa")).unwrap_err().code,
        ErrorCode::FolderNotFound
    );
}

#[test]
fn damaged_wpf_files_are_reported_and_untouched() {
    let tmp = TempDir::new("bad");
    for (name, file, bytes) in [
        ("perfiles", "perfiles.json", &b"[ { no es json"[..]),
        ("config", "config.json", &b"[]"[..]),
    ] {
        let code = ErrorCode::StoreCorrupt;
        let dir = tmp.join(name);
        fs::create_dir_all(dir.join("Data")).unwrap();
        fs::write(dir.join("Data").join(file), bytes).unwrap();
        let before = snapshot(&dir);
        let err = library_view(&dir).unwrap_err();
        assert_eq!(err.code, code, "{name}: {}", err.message);
        assert!(!err.message.is_empty());
        assert_eq!(snapshot(&dir), before, "{name}");
    }
}
