//! Pruebas de las preferencias, solo en carpetas temporales.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use kero_prefs::{load, remember_library_folder, save, Preferences, PrefsError, FILE_NAME};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p =
            std::env::temp_dir().join(format!("kero-prefs-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Self(p)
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

fn entries(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn first_start_has_no_preferences_and_creates_nothing() {
    let tmp = TempDir::new("first");
    let file = tmp.join("config").join(FILE_NAME);
    assert!(load(&file).unwrap().is_none());
    assert!(!tmp.join("config").exists(), "leer no crea la carpeta");
}

#[test]
fn remembers_and_changes_the_folder() {
    let tmp = TempDir::new("change");
    let file = tmp.join("config").join(FILE_NAME);
    let a = tmp.join("next-a");
    let b = tmp.join("next-b");

    remember_library_folder(&file, &a).unwrap();
    assert_eq!(load(&file).unwrap().unwrap().library_folder, Some(a));

    remember_library_folder(&file, &b).unwrap();
    assert_eq!(
        load(&file).unwrap().unwrap().library_folder,
        Some(b.clone())
    );

    // Solo el archivo final: ningún temporal suelto.
    assert_eq!(entries(&tmp.join("config")), vec![FILE_NAME.to_string()]);

    // Solo se guarda el formato y la ruta.
    let raw: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let mut keys: Vec<&String> = raw.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, vec!["libraryFolder", "schema"]);
    assert_eq!(raw["libraryFolder"], b.display().to_string());
}

#[test]
fn damaged_file_is_reported_and_replaced_by_a_new_choice() {
    let tmp = TempDir::new("corrupt");
    let file = tmp.join(FILE_NAME);
    for bad in [
        "{no es json",
        r#"{"libraryFolder":"C:/x"}"#,
        r#"{"schema":0}"#,
        r#"{"schema":1,"libraryFolder":"relativa/next"}"#,
        r#"{"schema":1,"libraryFolder":42}"#,
    ] {
        fs::write(&file, bad).unwrap();
        assert!(
            matches!(load(&file), Err(PrefsError::Corrupt { .. })),
            "{bad}"
        );
    }
    let folder = tmp.join("next");
    remember_library_folder(&file, &folder).unwrap();
    assert_eq!(load(&file).unwrap().unwrap().library_folder, Some(folder));
}

#[test]
fn oversized_file_is_not_read() {
    let tmp = TempDir::new("big");
    let file = tmp.join(FILE_NAME);
    fs::write(&file, vec![b' '; 70 * 1024]).unwrap();
    assert!(matches!(load(&file), Err(PrefsError::Corrupt { .. })));
}

#[test]
fn newer_schema_is_never_overwritten() {
    let tmp = TempDir::new("newer");
    let file = tmp.join(FILE_NAME);
    let future = r#"{"schema":2,"libraryFolder":"/futuro","otra":true}"#;
    fs::write(&file, future).unwrap();
    assert!(matches!(
        load(&file),
        Err(PrefsError::NewerSchema { found: 2, .. })
    ));
    assert!(matches!(
        remember_library_folder(&file, &tmp.join("next")),
        Err(PrefsError::NewerSchema { .. })
    ));
    assert_eq!(fs::read_to_string(&file).unwrap(), future);
}

#[test]
fn a_folder_in_place_of_the_file_is_refused() {
    let tmp = TempDir::new("dir");
    let file = tmp.join(FILE_NAME);
    fs::create_dir(&file).unwrap();
    assert!(matches!(
        load(&file),
        Err(PrefsError::UnexpectedLink { .. })
    ));
    assert!(remember_library_folder(&file, &tmp.join("next")).is_err());
    assert!(file.is_dir());
}

#[test]
fn relative_folders_are_not_saved() {
    let tmp = TempDir::new("relative");
    let file = tmp.join(FILE_NAME);
    let prefs = Preferences {
        library_folder: Some(PathBuf::from("relativa")),
        ..Preferences::default()
    };
    assert!(save(&file, &prefs).is_err());
    assert!(!file.exists());
}

#[cfg(unix)]
#[test]
fn a_link_is_not_followed_nor_replaced() {
    let tmp = TempDir::new("link");
    let target = tmp.join("otro.json");
    fs::write(&target, r#"{"schema":1}"#).unwrap();
    let file = tmp.join(FILE_NAME);
    std::os::unix::fs::symlink(&target, &file).unwrap();
    assert!(matches!(
        load(&file),
        Err(PrefsError::UnexpectedLink { .. })
    ));
    assert!(remember_library_folder(&file, &tmp.join("next")).is_err());
    assert_eq!(fs::read_to_string(&target).unwrap(), r#"{"schema":1}"#);
}
