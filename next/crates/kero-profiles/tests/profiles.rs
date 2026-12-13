//! Crear y editar perfiles sobre `Data/perfiles.json` y `Data/config.json` del WPF, en carpetas
//! temporales. Se parte del fixture `stj_escapes` de `kero-legacy`, generado con
//! `System.Text.Json` y las mismas opciones que el WPF.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use kero_legacy::wpf::to_wpf_bytes;
use kero_profiles::{delete_profile, 
    create_profile, set_offline_name, update_profile, Field, GameInput, IconInput, LoaderChoice,
    ProfileErrorCode, ProfileInput, SaveOptions,
};
use serde_json::{json, Value};

static N: AtomicU32 = AtomicU32::new(0);

struct Root(PathBuf);

impl Root {
    /// `.TecniLauncher` temporal con `Data/` copiado del fixture y sus instancias creadas.
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "kero-profiles-{tag}-{}-{nanos}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let data = root.join("Data");
        fs::create_dir_all(&data).unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../kero-legacy/tests/fixtures/stj_escapes/Data");
        for f in ["perfiles.json", "config.json"] {
            let mut v: Value = serde_json::from_slice(&fs::read(fixture.join(f)).unwrap()).unwrap();
            // Las rutas del fixture son ficticias: se cambian por las temporales.
            if let Some(list) = v.as_array_mut() {
                for p in list {
                    let name = p["Nombre"].as_str().unwrap().to_owned();
                    // Un nombre que Windows no admite como carpeta usa otra (no se renombra).
                    let folder = if name.chars().any(|c| "<>:\"/\\|?*".contains(c)) {
                        "Especial".to_owned()
                    } else {
                        name
                    };
                    let dir = root.join("Instances").join(folder);
                    fs::create_dir_all(dir.join("saves")).unwrap();
                    p["RutaCarpeta"] = json!(dir.to_str().unwrap());
                }
            }
            fs::write(data.join(f), to_wpf_bytes(&v)).unwrap();
        }
        Self(root)
    }
    fn data(&self, f: &str) -> PathBuf {
        self.0.join("Data").join(f)
    }
    fn json(&self, f: &str) -> Value {
        serde_json::from_slice(&fs::read(self.data(f)).unwrap()).unwrap()
    }
    fn put(&self, f: &str, v: &Value) {
        fs::write(self.data(f), to_wpf_bytes(v)).unwrap();
    }
    fn revision(&self) -> u64 {
        kero_view::library_view(&self.0).unwrap().revision
    }
    /// Nombre del perfil `i` del fixture.
    fn name(&self, i: usize) -> String {
        self.json("perfiles.json")[i]["Nombre"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn input(name: &str) -> ProfileInput {
    ProfileInput {
        name: name.into(),
        game: Some(GameInput {
            minecraft_version: "1.21.1".into(),
            loader: LoaderChoice::Vanilla,
            loader_version: None,
        }),
        memory_mb: Some(6144),
        icon: IconInput::Builtin { index: 4 },
    }
}

/// Entrada para editar `name` sin tocar juego ni icono.
fn edit(name: &str, memory_mb: u32) -> ProfileInput {
    ProfileInput {
        name: name.into(),
        game: None,
        memory_mb: Some(memory_mb),
        icon: IconInput::Keep,
    }
}

fn opts() -> SaveOptions {
    SaveOptions::default()
}

#[test]
fn creating_adds_a_wpf_profile_and_its_folder() {
    let r = Root::new("create");
    let before = r.json("perfiles.json");
    let before_bytes = fs::read(r.data("perfiles.json")).unwrap();
    let n = before.as_array().unwrap().len();
    let res = create_profile(&r.0, r.revision(), &input("Mundo nuevo"), &opts()).unwrap();
    assert!(res.written);
    assert_eq!(res.profile_id, "Mundo nuevo");
    assert!(res.library.profiles.iter().any(|p| p.id == "Mundo nuevo"));

    let list = r.json("perfiles.json");
    assert_eq!(list.as_array().unwrap().len(), n + 1);
    let p = &list[n];
    let keys: Vec<&str> = p.as_object().unwrap().keys().map(|k| k.as_str()).collect();
    assert_eq!(
        keys,
        [
            "Nombre",
            "Version",
            "TipoLoader",
            "RutaCarpeta",
            "SegundosJugados",
            "ModoRendimientoActivado",
            "MemoriaRam",
            "VersionLoaderExacta",
            "IconoPath",
            "TiempoJugadoFormateado",
            "DetallesVisuales"
        ],
        "mismos campos y orden que el WPF"
    );
    assert_eq!(p["TipoLoader"], json!("Vanilla"));
    assert_eq!(p["Version"], json!("1.21.1"));
    assert_eq!(p["MemoriaRam"], json!(6144));
    assert_eq!(p["SegundosJugados"], json!(0));
    assert_eq!(p["IconoPath"], json!("/Resources/Icons/icon4.png"));
    assert_eq!(p["VersionLoaderExacta"], json!(""));
    assert_eq!(p["TiempoJugadoFormateado"], json!("0h 0m"));
    assert_eq!(p["DetallesVisuales"], json!("Vanilla  \u{2022}  6 GB RAM"));
    let dir = r.0.join("Instances").join("Mundo nuevo");
    assert_eq!(p["RutaCarpeta"], json!(dir.to_str().unwrap()));
    assert!(dir.is_dir(), "la carpeta se crea, como en el WPF");
    // El archivo anterior queda como .bak y los otros perfiles no cambian.
    assert_eq!(fs::read(r.data("perfiles.json.bak")).unwrap(), before_bytes);
    for i in 0..n {
        assert_eq!(list[i], before[i]);
    }
}

#[test]
fn an_existing_instance_folder_is_never_reused() {
    let r = Root::new("existing-dir");
    fs::create_dir_all(r.0.join("Instances").join("Huérfana")).unwrap();
    let before = fs::read(r.data("perfiles.json")).unwrap();
    let e = create_profile(&r.0, r.revision(), &input("Huérfana"), &opts()).unwrap_err();
    assert_eq!(e.code, ProfileErrorCode::NameInUse);
    assert_eq!(fs::read(r.data("perfiles.json")).unwrap(), before);
}

#[test]
fn editing_changes_only_what_changed_and_keeps_the_rest() {
    let r = Root::new("edit");
    let name = r.name(1);
    // Un campo que Next no conoce se conserva.
    let mut v = r.json("perfiles.json");
    v[1]["CampoFuturo"] = json!([1, 2]);
    r.put("perfiles.json", &v);

    let res = update_profile(&r.0, r.revision(), &name, &edit(&name, 8192), &opts()).unwrap();
    assert!(res.written);
    assert_eq!(res.profile_id, name);
    let after = r.json("perfiles.json");
    assert_eq!(after[1]["MemoriaRam"], json!(8192));
    assert!(after[1]["DetallesVisuales"]
        .as_str()
        .unwrap()
        .ends_with("  8 GB RAM"));
    assert_eq!(after[1]["CampoFuturo"], json!([1, 2]));
    for k in [
        "IconoPath",
        "SegundosJugados",
        "Version",
        "TipoLoader",
        "RutaCarpeta",
    ] {
        assert_eq!(after[1][k], v[1][k], "{k}");
    }
    assert_eq!(after[0], v[0], "el otro perfil no cambia");

    // Sin cambios: no se escribe nada.
    let bytes = fs::read(r.data("perfiles.json")).unwrap();
    let res = update_profile(&r.0, r.revision(), &name, &edit(&name, 8192), &opts()).unwrap();
    assert!(!res.written);
    assert_eq!(fs::read(r.data("perfiles.json")).unwrap(), bytes);

    // Versión y loader no se cambian en un perfil existente.
    let mut g = input(&name);
    g.game.as_mut().unwrap().minecraft_version = "1.2.5".into();
    let e = update_profile(&r.0, r.revision(), &name, &g, &opts()).unwrap_err();
    assert_eq!(e.code, ProfileErrorCode::GameLocked);
    assert_eq!(fs::read(r.data("perfiles.json")).unwrap(), bytes);
}

#[test]
fn renaming_moves_the_folder_like_the_wpf_and_never_merges() {
    let r = Root::new("rename");
    let name = r.name(1);
    let old_dir = r.0.join("Instances").join(&name);
    fs::write(old_dir.join("saves").join("mundo.dat"), b"datos").unwrap();
    let mut c = r.json("config.json");
    c["UltimoPerfil"] = json!(name);
    r.put("config.json", &c);

    // Ya hay una carpeta con el nombre nuevo: error y nada cambia.
    fs::create_dir_all(r.0.join("Instances").join("Ocupado")).unwrap();
    let before = fs::read(r.data("perfiles.json")).unwrap();
    assert!(update_profile(&r.0, r.revision(), &name, &edit("Ocupado", 4096), &opts()).is_err());
    assert_eq!(fs::read(r.data("perfiles.json")).unwrap(), before);
    assert!(old_dir.join("saves").join("mundo.dat").exists());

    let res = update_profile(
        &r.0,
        r.revision(),
        &name,
        &edit("Supervivencia", 4096),
        &opts(),
    )
    .unwrap();
    assert_eq!(res.profile_id, "Supervivencia");
    let new_dir = r.0.join("Instances").join("Supervivencia");
    assert!(!old_dir.exists());
    assert_eq!(
        fs::read(new_dir.join("saves").join("mundo.dat")).unwrap(),
        b"datos"
    );
    let p = &r.json("perfiles.json")[1];
    assert_eq!(p["Nombre"], json!("Supervivencia"));
    assert_eq!(p["RutaCarpeta"], json!(new_dir.to_str().unwrap()));
    assert_eq!(
        r.json("config.json")["UltimoPerfil"],
        json!("Supervivencia")
    );
}

#[test]
fn invalid_input_is_rejected_and_nothing_is_written() {
    let r = Root::new("invalid");
    let before = fs::read(r.data("perfiles.json")).unwrap();
    let rev = r.revision();
    let long = "x".repeat(49);
    for name in ["", "a/b", "CON", "termina.", long.as_str()] {
        let e = create_profile(&r.0, rev, &input(name), &opts()).unwrap_err();
        assert_eq!(e.code, ProfileErrorCode::Invalid, "{name:?}");
        assert_eq!(e.fields[0].field, Field::Name, "{name:?}");
    }
    let mut i = input("Bien");
    i.memory_mb = Some(100);
    let e = create_profile(&r.0, rev, &i, &opts()).unwrap_err();
    assert_eq!(e.fields[0].field, Field::MemoryMb);
    // Nombre repetido, sin distinguir mayúsculas.
    let taken = r.name(1).to_uppercase();
    let e = create_profile(&r.0, rev, &input(&taken), &opts()).unwrap_err();
    assert_eq!(e.code, ProfileErrorCode::NameInUse);
    assert_eq!(fs::read(r.data("perfiles.json")).unwrap(), before);
}

#[test]
fn changed_files_are_never_overwritten() {
    let r = Root::new("changed");
    let rev = r.revision();
    // Otro programa cambia perfiles.json después de que el usuario abrió el formulario.
    let mut v = r.json("perfiles.json");
    v[0]["MemoriaRam"] = json!(2048);
    r.put("perfiles.json", &v);
    let e = create_profile(&r.0, rev, &input("Otro"), &opts()).unwrap_err();
    assert_eq!(e.code, ProfileErrorCode::Changed);
    assert_eq!(r.json("perfiles.json"), v);
}

#[test]
fn a_damaged_profiles_file_is_left_alone() {
    let r = Root::new("damaged");
    fs::write(r.data("perfiles.json"), b"[ {\"Nombre\": ").unwrap();
    assert!(kero_view::library_view(&r.0).is_err());
    let e = create_profile(&r.0, 0, &input("Otro"), &opts()).unwrap_err();
    assert_eq!(e.code, ProfileErrorCode::StoreCorrupt);
    assert_eq!(
        fs::read(r.data("perfiles.json")).unwrap(),
        b"[ {\"Nombre\": "
    );
}

#[test]
fn the_offline_name_goes_to_config_json() {
    let r = Root::new("offline");
    let before = r.json("config.json");
    let e = set_offline_name(&r.0, r.revision(), "no válido", &opts()).unwrap_err();
    assert_eq!(e.fields[0].field, Field::OfflineName);
    let res = set_offline_name(&r.0, r.revision(), " Otro_99 ", &opts()).unwrap();
    assert!(res.written);
    assert_eq!(
        r.json("config.json")["UltimoNombreOffline"],
        json!("Otro_99")
    );
    // El resto de ajustes y su orden se conservan.
    let after = r.json("config.json");
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&after), keys(&before));
    for k in keys(&before) {
        if k != "UltimoNombreOffline" {
            assert_eq!(after[&k], before[&k], "{k}");
        }
    }
    // Igual que antes: no se escribe.
    assert!(
        !set_offline_name(&r.0, r.revision(), "Otro_99", &opts())
            .unwrap()
            .written
    );
}

#[test]
fn an_empty_tecnilauncher_folder_starts_empty_and_is_created_on_save() {
    let r = Root::new("empty");
    fs::remove_dir_all(r.0.join("Data")).unwrap();
    let v = kero_view::library_view(&r.0).unwrap();
    assert!(!v.has_data && v.profiles.is_empty());
    let res = create_profile(&r.0, v.revision, &input("Primero"), &opts()).unwrap();
    assert!(res.written);
    assert_eq!(r.json("perfiles.json").as_array().unwrap().len(), 1);
}

#[test]
fn deleting_removes_the_profile_and_only_its_instances_folder() {
    let r = Root::new("delete");
    let n = r.json("perfiles.json").as_array().unwrap().len();
    create_profile(&r.0, r.revision(), &input("Para borrar"), &opts()).unwrap();
    let dir = r.0.join("Instances").join("Para borrar");
    assert!(dir.is_dir());
    fs::write(dir.join("x.txt"), b"x").unwrap();
    let res = delete_profile(&r.0, r.revision(), "Para borrar", &opts()).unwrap();
    assert!(res.written && res.profile_id.is_empty());
    assert!(!dir.exists());
    assert_eq!(r.json("perfiles.json").as_array().unwrap().len(), n);
    assert!(delete_profile(&r.0, r.revision(), "Para borrar", &opts()).is_err());
}

#[test]
fn deleting_keeps_a_folder_that_another_profile_uses() {
    let r = Root::new("shared");
    create_profile(&r.0, r.revision(), &input("Uno"), &opts()).unwrap();
    create_profile(&r.0, r.revision(), &input("Dos"), &opts()).unwrap();
    let dir = r.0.join("Instances").join("Uno");
    let mut v = r.json("perfiles.json");
    for p in v.as_array_mut().unwrap() {
        if p["Nombre"] == "Dos" {
            p["RutaCarpeta"] = json!(dir.to_str().unwrap());
        }
    }
    r.put("perfiles.json", &v);
    delete_profile(&r.0, r.revision(), "Uno", &opts()).unwrap();
    assert!(dir.is_dir(), "la usa «Dos»");
    delete_profile(&r.0, r.revision(), "Dos", &opts()).unwrap();
    assert!(!dir.exists(), "ya no la usa nadie");
}
