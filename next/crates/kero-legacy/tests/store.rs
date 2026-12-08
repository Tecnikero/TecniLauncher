//! `load_wpf` + `commit_wpf`: lo que Next no toca queda igual. Solo copias temporales.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use kero_legacy::store::{commit_wpf, load_wpf};
use serde_json::Value;

struct Temp(PathBuf);

impl Temp {
    fn copy_of(fixture: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "kero-legacy-store-{fixture}-{}-{nanos}",
            std::process::id()
        ));
        let from = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(fixture)
            .join("Data");
        fs::create_dir_all(root.join("Data")).unwrap();
        for e in fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            fs::copy(e.path(), root.join("Data").join(e.file_name())).unwrap();
        }
        Self(root)
    }
    fn read(&self, f: &str) -> Vec<u8> {
        fs::read(self.0.join("Data").join(f)).unwrap()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn json(bytes: &[u8]) -> Value {
    let text = String::from_utf8_lossy(bytes);
    serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap()
}

#[test]
fn saving_without_changes_writes_nothing() {
    for fixture in ["normal", "messy", "stj_escapes"] {
        let t = Temp::copy_of(fixture);
        let (p, c) = (t.read("perfiles.json"), t.read("config.json"));
        let base = load_wpf(&t.0).unwrap();
        let rev = commit_wpf(&base, &base.state.clone()).unwrap();
        assert_eq!(rev, base.state.revision, "{fixture}");
        assert_eq!(t.read("perfiles.json"), p, "{fixture}");
        assert_eq!(t.read("config.json"), c, "{fixture}");
        assert!(!t.0.join("Data").join("perfiles.json.bak").exists());
    }
}

#[test]
fn one_edit_keeps_skipped_profiles_and_unknown_fields() {
    let t = Temp::copy_of("messy");
    let before = json(&t.read("perfiles.json"));
    let base = load_wpf(&t.0).unwrap();
    let mut next = base.state.clone();
    let p = next
        .profiles
        .iter_mut()
        .find(|p| p.name == "Bueno")
        .unwrap();
    p.seconds_played += 30;
    commit_wpf(&base, &next).unwrap();

    let after = json(&t.read("perfiles.json"));
    let (b, a) = (before.as_array().unwrap(), after.as_array().unwrap());
    assert_eq!(a.len(), b.len(), "nada se borra, ni lo que Next omitió");
    assert_eq!(a[0]["SegundosJugados"], 90);
    assert_eq!(a[0]["CampoFuturo"], b[0]["CampoFuturo"]);
    assert_eq!(a[0]["VersionLoaderExacta"], b[0]["VersionLoaderExacta"]);
    for i in 1..b.len() {
        assert_eq!(a[i], b[i], "posición {i}");
    }
}

#[test]
fn a_rename_onto_an_existing_folder_is_refused() {
    let t = Temp::copy_of("stj_escapes");
    let inst = t.0.join("Instances");
    let mut v = json(&t.read("perfiles.json"));
    v[1]["RutaCarpeta"] = Value::from(inst.join("Vanilla").to_str().unwrap());
    fs::write(
        t.0.join("Data").join("perfiles.json"),
        kero_legacy::wpf::to_wpf_bytes(&v),
    )
    .unwrap();
    fs::create_dir_all(inst.join("Vanilla")).unwrap();
    fs::create_dir_all(inst.join("Otro")).unwrap();
    let bytes = t.read("perfiles.json");

    let base = load_wpf(&t.0).unwrap();
    let mut next = base.state.clone();
    next.profiles
        .iter_mut()
        .find(|p| p.name == "Vanilla")
        .unwrap()
        .name = "Otro".into();
    assert!(commit_wpf(&base, &next).is_err());
    assert_eq!(t.read("perfiles.json"), bytes);
    assert!(inst.join("Vanilla").is_dir());
}

#[test]
fn changed_settings_use_wpf_keys_and_keep_the_rest() {
    let t = Temp::copy_of("normal");
    let before = json(&t.read("config.json"));
    let base = load_wpf(&t.0).unwrap();
    let mut next = base.state.clone();
    let s = next.settings.as_mut().expect("ajustes");
    s.game_width = 1280;
    s.fullscreen = !s.fullscreen;
    s.preferred_source = "curseforge".into();
    s.prefer_latest_version = true;
    commit_wpf(&base, &next).unwrap();
    let after = json(&t.read("config.json"));
    assert_eq!(after["JuegoAncho"], 1280);
    assert_eq!(
        after["PantallaCompleta"],
        !before["PantallaCompleta"].as_bool().unwrap_or(false)
    );
    assert_eq!(after["FuentePreferida"], "CurseForge");
    assert_eq!(after["PreferirUltimaVersion"], true);
    // Lo no tocado queda igual.
    for (k, v) in before.as_object().unwrap() {
        if ![
            "JuegoAncho",
            "PantallaCompleta",
            "FuentePreferida",
            "PreferirUltimaVersion",
        ]
        .contains(&k.as_str())
        {
            assert_eq!(&after[k], v, "{k}");
        }
    }
}
