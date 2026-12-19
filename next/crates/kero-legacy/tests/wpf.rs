//! Lectura y escritura en el sitio de `perfiles.json` y `config.json` del WPF. Los fixtures
//! `stj_escapes*` los generó `System.Text.Json` (.NET 10) con las mismas opciones que el WPF.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use kero_legacy::wpf::{played_text, to_wpf_bytes, WpfConfig, WpfError, WpfProfiles};
use serde_json::{json, Value};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
        .join("Data")
}

struct Temp(PathBuf);
/// En macOS el reloj va en microsegundos: dos pruebas en paralelo podían recibir la misma
/// carpeta y una borraba los archivos de la otra. El contador la hace única.
static NEXT: AtomicUsize = AtomicUsize::new(0);
impl Temp {
    fn copy_of(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let d = std::env::temp_dir().join(format!(
            "kero-wpf-{name}-{}-{nanos}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&d).unwrap();
        for e in fs::read_dir(fixture(name)).unwrap() {
            let e = e.unwrap();
            fs::copy(e.path(), d.join(e.file_name())).unwrap();
        }
        Self(d)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn unchanged_files_give_the_same_bytes() {
    for name in ["normal", "stj_escapes", "stj_escapes_edited"] {
        for file in ["perfiles.json", "config.json"] {
            let path = fixture(name).join(file);
            let raw = fs::read(&path).unwrap();
            let v: Value = serde_json::from_slice(&raw).unwrap();
            assert!(to_wpf_bytes(&v) == raw, "{name}/{file}");
        }
    }
}

#[test]
fn saving_without_changes_writes_nothing() {
    let t = Temp::copy_of("stj_escapes");
    let before = fs::metadata(t.0.join("perfiles.json"))
        .unwrap()
        .modified()
        .unwrap();
    let mut p = WpfProfiles::open(&t.0).unwrap();
    let mut c = WpfConfig::open(&t.0).unwrap();
    assert!(!p.save().unwrap());
    assert!(!c.save().unwrap());
    assert!(!t.0.join("perfiles.json.bak").exists());
    assert!(!t.0.join("perfiles.json.tmp").exists());
    assert_eq!(
        fs::metadata(t.0.join("perfiles.json"))
            .unwrap()
            .modified()
            .unwrap(),
        before
    );
}

#[test]
fn edits_match_what_the_wpf_would_write() {
    let t = Temp::copy_of("stj_escapes");
    let original = fs::read(t.0.join("perfiles.json")).unwrap();
    let mut p = WpfProfiles::open(&t.0).unwrap();
    let first = p.list()[0]["Nombre"].as_str().unwrap().to_owned();
    assert!(first.starts_with("Ñandú <A&B>"));
    assert!(p.update("Vanilla", |m| {
        m.insert("SegundosJugados".into(), json!(7200));
        m.insert("MemoriaRam".into(), json!(6144));
    }));
    assert!(p.update(&first, |m| {
        m.insert("VersionLoaderExacta".into(), json!(""));
        m.insert("SegundosJugados".into(), json!(59));
    }));
    assert!(!p.update("No existe", |_| {}));
    assert!(p.save().unwrap());
    let expected = fs::read(fixture("stj_escapes_edited").join("perfiles.json")).unwrap();
    assert!(fs::read(t.0.join("perfiles.json")).unwrap() == expected);
    // El anterior queda como .bak; no queda .tmp.
    assert!(fs::read(t.0.join("perfiles.json.bak")).unwrap() == original);
    assert!(!t.0.join("perfiles.json.tmp").exists());
}

#[test]
fn unknown_fields_and_config_keys_are_kept() {
    let t = Temp::copy_of("stj_escapes");
    let path = t.0.join("perfiles.json");
    let mut v: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    v[0]["CampoFuturo"] = json!({"a": [1, 2]});
    fs::write(&path, to_wpf_bytes(&v)).unwrap();

    let mut p = WpfProfiles::open(&t.0).unwrap();
    p.update("Vanilla", |m| {
        m.insert("MemoriaRam".into(), json!(8192));
    });
    p.save().unwrap();
    let after: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(after[0]["CampoFuturo"], json!({"a": [1, 2]}));
    assert_eq!(
        after[1]["DetallesVisuales"],
        json!("Vanilla  \u{2022}  8 GB RAM")
    );

    let mut c = WpfConfig::open(&t.0).unwrap();
    c.set("UltimoNombreOffline", json!("Otro_1"));
    c.save().unwrap();
    let cfg: Value = serde_json::from_slice(&fs::read(t.0.join("config.json")).unwrap()).unwrap();
    let keys: Vec<&String> = cfg.as_object().unwrap().keys().collect();
    assert_eq!(
        keys[0], "UltimoNombreOffline",
        "el orden de claves no cambia"
    );
    assert_eq!(cfg["UltimoNombreOffline"], json!("Otro_1"));
    assert_eq!(cfg["DiscordRpcActivado"], json!(true));
    assert_eq!(cfg.as_object().unwrap().len(), 13);
}

#[test]
fn new_profiles_go_last_and_names_stay_unique() {
    let t = Temp::copy_of("stj_escapes");
    let mut p = WpfProfiles::open(&t.0).unwrap();
    let base = p.list()[1].as_object().unwrap().clone();
    assert!(!p.push(base.clone()), "nombre repetido");
    let mut nuevo = base;
    nuevo.insert("Nombre".into(), json!("Nuevo"));
    nuevo.insert("SegundosJugados".into(), json!(0));
    assert!(p.push(nuevo));
    p.save().unwrap();
    let p = WpfProfiles::open(&t.0).unwrap();
    assert_eq!(p.list().len(), 3);
    assert_eq!(
        p.get("Nuevo").unwrap()["TiempoJugadoFormateado"],
        json!("0h 0m")
    );
}

#[test]
fn damaged_files_are_never_rewritten() {
    for name in ["corrupt_no_bak", "empty"] {
        let t = Temp::copy_of(name);
        let path = t.0.join("perfiles.json");
        let before = fs::read(&path).unwrap();
        assert!(
            matches!(WpfProfiles::open(&t.0), Err(WpfError::Damaged { .. })),
            "{name}"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
    }
    // config.json que es una lista: forma inesperada.
    let t = Temp::copy_of("stj_escapes");
    fs::write(t.0.join("config.json"), "[]").unwrap();
    assert!(matches!(
        WpfConfig::open(&t.0),
        Err(WpfError::Damaged { .. })
    ));
}

#[test]
fn missing_files_are_created_only_on_save() {
    let t = Temp::copy_of("stj_escapes");
    fs::remove_file(t.0.join("perfiles.json")).unwrap();
    let mut p = WpfProfiles::open(&t.0).unwrap();
    assert!(p.list().is_empty());
    assert!(!t.0.join("perfiles.json").exists());
    // Sin nada que guardar no se crea.
    assert!(!p.save().unwrap());
    assert!(!t.0.join("perfiles.json").exists());
    let a = serde_json::json!({ "Nombre": "A" });
    assert!(p.push(a.as_object().unwrap().clone()));
    assert!(p.save().unwrap());
    assert!(t.0.join("perfiles.json").exists());
}

#[test]
fn played_text_matches_perfil_cs() {
    assert_eq!(played_text(0), "0h 0m");
    assert_eq!(played_text(59), "0m ");
    assert_eq!(played_text(3725), "1h 2m");
    assert_eq!(played_text(90000), "25h 0m");
}
