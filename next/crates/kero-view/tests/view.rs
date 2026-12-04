//! Pruebas de las vistas de solo lectura. Solo carpetas temporales con datos falsos.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use kero_import::{apply, plan, ApplyOptions, ProfileSelection, Selection};
use kero_view::{legacy_preview_view, library_view, ErrorCode, IconView};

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

/// Crea un almacén de Next con datos falsos importados del fixture `normal`.
fn fake_store(tmp: &TempDir) -> (PathBuf, PathBuf) {
    let src = tmp.join("legacy");
    copy_dir(&fixture("normal"), &src);
    let dest = tmp.join("next");
    let p = plan(
        &src,
        &dest,
        &Selection {
            profiles: ProfileSelection::All,
            settings: true,
        },
    )
    .unwrap();
    apply(&p, &ApplyOptions::default()).unwrap();
    (src, dest)
}

#[test]
fn library_lists_profiles_without_writing() {
    let tmp = TempDir::new("lib");
    let (_, dest) = fake_store(&tmp);
    let before = snapshot(&dest);

    let v = library_view(&dest).unwrap();
    assert!(v.has_data);
    assert_eq!(v.revision, 1);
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
    // Tiempo jugado real del almacén; el último jugado aún no se guarda (esquema 1).
    assert!(v.profiles.iter().any(|p| p.seconds_played > 0));
    assert_eq!(v.last_played_id, None);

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
    assert_eq!(
        legacy_preview_view(&missing).unwrap_err().code,
        ErrorCode::FolderNotFound
    );
    assert!(!missing.exists());

    let file = tmp.join("archivo.txt");
    fs::write(&file, b"x").unwrap();
    assert_eq!(library_view(&file).unwrap_err().code, ErrorCode::NotAFolder);
    assert_eq!(
        legacy_preview_view(&file).unwrap_err().code,
        ErrorCode::NotAFolder
    );

    assert_eq!(
        library_view(Path::new("relativa")).unwrap_err().code,
        ErrorCode::FolderNotFound
    );
}

#[test]
fn damaged_or_newer_store_is_reported_and_untouched() {
    let tmp = TempDir::new("bad");
    for (name, bytes, code) in [
        ("roto", &b"{ no es json"[..], ErrorCode::StoreCorrupt),
        (
            "nuevo",
            &br#"{"schema_version":99,"revision":1}"#[..],
            ErrorCode::StoreNewerSchema,
        ),
    ] {
        let dir = tmp.join(name);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("state.json"), bytes).unwrap();
        let before = snapshot(&dir);
        let err = library_view(&dir).unwrap_err();
        assert_eq!(err.code, code, "{name}: {}", err.message);
        assert!(!err.message.is_empty());
        assert_eq!(snapshot(&dir), before, "{name}");
    }
}

#[test]
fn legacy_preview_reads_without_touching_the_source() {
    let tmp = TempDir::new("legacy");
    let src = tmp.join("legacy");
    copy_dir(&fixture("normal"), &src);
    // Archivos que nunca se deben leer ni mostrar.
    fs::write(src.join("Data").join("session.json"), b"SECRETO-SESION").unwrap();
    let before = snapshot(&src);

    let v = legacy_preview_view(&src).unwrap();
    assert_eq!(v.profiles.len(), 5);
    let s = v.settings.as_ref().unwrap();
    assert_eq!(s.offline_name, "Ñandú_07");
    assert_eq!(s.preferred_source, "CurseForge");
    assert_eq!(v.last_profile.as_deref(), Some("Fabric Mods"));
    assert!(!v.warnings.is_empty());
    let pack = v.profiles.iter().find(|p| p.name == "Pack Ñandú").unwrap();
    assert_eq!(pack.icon, IconView::Remote);

    // Mismos ID que el comando kero-import.
    let p = plan(
        &src,
        &tmp.join("next"),
        &Selection {
            profiles: ProfileSelection::None,
            settings: false,
        },
    )
    .unwrap();
    let ids: Vec<_> = v.profiles.iter().map(|x| x.id.clone()).collect();
    let plan_ids: Vec<_> = p.candidates.iter().map(|c| c.id.clone()).collect();
    assert_eq!(ids, plan_ids);

    let json = serde_json::to_string(&v).unwrap();
    for bad in ["https://", "SECRETO", "EsTecniStudio", "TecniStudio\""] {
        assert!(!json.contains(bad), "contiene {bad}");
    }
    assert_eq!(snapshot(&src), before, "origen intacto (bytes y fechas)");
    assert!(!tmp.join("next").exists());
}

#[test]
fn legacy_preview_errors_and_skipped_entries() {
    let tmp = TempDir::new("legacy-bad");
    let no_data = tmp.join("no_data");
    copy_dir(&fixture("no_data"), &no_data);
    assert_eq!(
        legacy_preview_view(&no_data).unwrap_err().code,
        ErrorCode::LegacyDataMissing
    );
    let corrupt = tmp.join("corrupt");
    copy_dir(&fixture("corrupt_no_bak"), &corrupt);
    assert_eq!(
        legacy_preview_view(&corrupt).unwrap_err().code,
        ErrorCode::LegacyNoValidData
    );

    let messy = tmp.join("messy");
    copy_dir(&fixture("messy"), &messy);
    let before = snapshot(&messy);
    let v = legacy_preview_view(&messy).unwrap();
    assert!(!v.skipped.is_empty());
    assert!(v
        .skipped
        .iter()
        .all(|s| s.position >= 1 && !s.reason.is_empty()));
    assert_eq!(snapshot(&messy), before);
}
