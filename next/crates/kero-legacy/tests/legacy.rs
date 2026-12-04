//! Pruebas de lectura de datos del launcher WPF.
//!
//! `fixtures/normal` se generó serializando con `System.Text.Json` una copia de `Perfil.cs`
//! y la misma forma de objeto que `Core.GuardarConfiguracion` (TecniLauncher 1.6.3).
//! Los demás fixtures son casos dañados escritos a mano.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use kero_core::{offline_uuid, ContentSource, Language, Loader, ProfileIcon};
use kero_legacy::{read_legacy, ImportPreview, LegacyError, SkipReason, Warning};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name)
}

fn read(name: &str) -> ImportPreview {
    read_legacy(&fixture(name)).expect("debería leerse")
}

fn names(p: &ImportPreview) -> Vec<&str> {
    p.profiles.iter().map(|p| p.legacy_key.as_str()).collect()
}

fn has(p: &ImportPreview, pred: impl Fn(&Warning) -> bool) -> bool {
    p.warnings.iter().any(pred)
}

#[test]
fn normal_file_from_wpf() {
    let p = read("normal");

    assert_eq!(names(&p), ["Survival 1.21", "Fabric Mods", "Pack Ñandú", "Neo", "Quilt"]);
    assert!(p.skipped.is_empty(), "{:?}", p.skipped);

    let survival = &p.profiles[0].draft;
    assert_eq!(survival.minecraft_version, "1.21.1");
    assert_eq!(survival.loader, Loader::Vanilla);
    assert_eq!(survival.loader_version, None);
    assert_eq!(survival.memory_mb, Some(4096));
    assert_eq!(survival.seconds_played, 7265);
    assert!(!survival.performance_mode);
    assert_eq!(survival.icon, ProfileIcon::Builtin(3));
    assert_eq!(
        survival.game_dir,
        PathBuf::from(r"C:\Users\Test\AppData\Roaming\.TecniLauncher\Instances\Survival 1.21")
    );

    let fabric = &p.profiles[1].draft;
    assert_eq!(fabric.loader, Loader::Fabric);
    assert_eq!(fabric.loader_version.as_deref(), Some("0.15.11"));
    assert!(fabric.performance_mode);
    assert_eq!(fabric.icon, ProfileIcon::Builtin(1));

    let forge = &p.profiles[2].draft;
    assert_eq!(forge.loader, Loader::Forge);
    assert_eq!(forge.icon, ProfileIcon::Url("https://cdn.modrinth.com/data/abc/icon.png".to_owned()));

    assert_eq!(p.profiles[3].draft.loader, Loader::NeoForge);

    let quilt = &p.profiles[4].draft;
    assert_eq!(quilt.loader, Loader::Quilt);
    assert_eq!(quilt.memory_mb, None);
    assert_eq!(quilt.icon, ProfileIcon::Default);
    assert!(has(&p, |w| matches!(w, Warning::InvalidMemory { profile, value: 0 } if profile == "Quilt")));
    assert!(!has(&p, |w| matches!(w, Warning::UnknownIcon { .. })), "un icono nulo no es un aviso");

    let s = p.settings.as_ref().expect("config.json");
    assert_eq!(s.offline_name, "Ñandú_07");
    assert_eq!((s.game_width, s.game_height), (1280, 720));
    assert_eq!(s.language, Language::EsEs);
    assert_eq!(s.preferred_source, ContentSource::CurseForge);
    assert_eq!(s.last_news_seen, "1.6.3");
    assert!(s.discord_rpc && !s.fullscreen && !s.show_snapshots && !s.debug_console && !s.prefer_latest_version);
    assert_eq!(p.last_profile.as_deref(), Some("Fabric Mods"));

    // Las carpetas del fixture son de otro equipo: se avisa, pero el perfil se importa igual.
    let missing_dirs = p.warnings.iter().filter(|w| matches!(w, Warning::GameDirNotFound { .. })).count();
    assert_eq!(missing_dirs, 5);
    assert!(p.profiles.iter().all(|p| !p.game_dir_exists));
}

#[test]
fn offline_identity_survives_import() {
    let p = read("normal");
    let name = p.settings.expect("config.json").offline_name;
    assert_eq!(offline_uuid(&name),"e136ffceba303412a11c39be0b9d9bb1");
}

#[test]
fn empty_files() {
    let p = read("empty");
    assert!(p.profiles.is_empty());
    assert!(p.settings.is_none());
    assert!(has(&p, |w| matches!(w, Warning::ProfilesFileUnreadable { .. })));
    assert!(has(&p, |w| matches!(w, Warning::ConfigFileUnreadable { .. })));
}

#[test]
fn corrupt_profiles_fall_back_to_wpf_backup() {
    let p = read("corrupt_with_bak");
    assert_eq!(names(&p).len(), 5);
    assert!(has(&p, |w| matches!(w, Warning::ProfilesReadFromBackup { .. })));
    assert!(has(&p, |w| matches!(w, Warning::ConfigFileUnreadable { .. })));
    assert!(p.settings.is_none());
}

#[test]
fn corrupt_profiles_without_backup() {
    let p = read("corrupt_no_bak");
    assert!(p.profiles.is_empty());
    assert!(has(&p, |w| matches!(w, Warning::ProfilesFileUnreadable { .. })));
    assert!(has(&p, |w| matches!(w, Warning::ConfigFileMissing)));
}

#[test]
fn messy_profiles() {
    let p = read("messy");
    assert_eq!(names(&p), ["Bueno", "Raro", "SinLoader"]);

    let skipped: Vec<(usize, Option<&str>, &SkipReason)> =
        p.skipped.iter().map(|s| (s.index, s.name.as_deref(), &s.reason)).collect();
    assert_eq!(skipped.len(), 6, "{skipped:?}");
    assert_eq!(skipped[0], (1, Some("Bueno"), &SkipReason::DuplicateName));
    assert_eq!(skipped[1], (2, Some("   "), &SkipReason::MissingName));
    assert_eq!(skipped[2], (3, None, &SkipReason::MissingName));
    assert!(matches!(skipped[3], (6, Some("TiposMalos"), SkipReason::InvalidFields { .. })));
    assert_eq!(skipped[4], (7, None, &SkipReason::NotAnObject));
    assert_eq!(skipped[5], (8, None, &SkipReason::NotAnObject));

    let bueno = &p.profiles[0].draft;
    assert_eq!(bueno.loader_version, None, "una versión en blanco es «la última»");
    assert_eq!(bueno.icon, ProfileIcon::Builtin(10));
    assert_eq!(bueno.minecraft_version, "1.21.1", "gana el primero de los duplicados");

    let raro = &p.profiles[1].draft;
    assert_eq!(raro.loader, Loader::Unknown("LiteLoader".to_owned()));
    assert_eq!(raro.memory_mb, None);
    assert_eq!(raro.seconds_played, 0);
    assert_eq!(raro.icon, ProfileIcon::Default);
    assert_eq!(raro.game_dir, fixture("messy").join("Instances").join("Raro"));
    for expected in [
        Warning::MissingVersion { profile: "Raro".into() },
        Warning::UnknownLoader { profile: "Raro".into(), value: "LiteLoader".into() },
        Warning::InvalidMemory { profile: "Raro".into(), value: -1 },
        Warning::NegativePlayTime { profile: "Raro".into(), value: -5 },
        Warning::UnknownIcon { profile: "Raro".into(), value: r"C:\Users\Test\icono.png".into() },
        Warning::GameDirMissingFromFile {
            profile: "Raro".into(),
            assumed: fixture("messy").join("Instances").join("Raro"),
        },
        Warning::UnknownLoader { profile: "SinLoader".into(), value: String::new() },
        Warning::InvalidMemory { profile: "SinLoader".into(), value: 99_999_999 },
        Warning::UnknownIcon { profile: "SinLoader".into(), value: "/Resources/Icons/icon11.png".into() },
    ] {
        assert!(p.warnings.contains(&expected), "falta {expected:?} en {:#?}", p.warnings);
    }
}

#[test]
fn messy_config_keeps_valid_fields() {
    let p = read("messy");
    let s = p.settings.as_ref().expect("config.json");

    assert_eq!(s.offline_name, "Player", "nombre vacío → valor por defecto");
    assert!(!s.show_snapshots);
    assert_eq!(s.game_width, 1920);
    assert_eq!(s.game_height, 480);
    assert_eq!(s.language, Language::EnUs);
    assert_eq!(s.preferred_source, ContentSource::Modrinth, "el WPF solo acepta «CurseForge» exacto");
    assert!(!s.prefer_latest_version);
    assert_eq!(p.last_profile, None);

    for field in ["UltimoNombreOffline", "MostrarSnapshots", "JuegoAlto"] {
        assert!(
            has(&p, |w| matches!(w, Warning::ConfigFieldIgnored { field: f, .. } if f == field)),
            "falta aviso de {field}"
        );
    }
    assert!(!has(&p, |w| matches!(w, Warning::ConfigFieldIgnored { field, .. } if field == "PreferirUltimaVersion")));
    assert!(p.warnings.contains(&Warning::UnknownLanguage { value: "fr-FR".into() }));
    assert!(p.warnings.contains(&Warning::LastProfileNotFound { name: "NoEsta".into() }));
}

#[test]
fn missing_root_or_data_dir() {
    assert!(matches!(read_legacy(&fixture("no_data")), Err(LegacyError::NotFound(_))));
    assert!(matches!(read_legacy(&fixture("no_existe")), Err(LegacyError::NotFound(_))));
}

#[test]
fn existing_game_dirs_are_detected() {
    let root = TempDir::new("existing_dirs");
    let data = root.path().join("Data");
    let explicit = root.path().join("otra carpeta").join("Mi perfil");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&explicit).unwrap();
    fs::create_dir_all(root.path().join("Instances").join("Implícito")).unwrap();

    let json = serde_json::json!([
        { "Nombre": "Mi perfil", "Version": "1.21.1", "TipoLoader": "Vanilla", "MemoriaRam": 4096,
          "RutaCarpeta": explicit.to_str().unwrap() },
        { "Nombre": "Implícito", "Version": "1.21.1", "TipoLoader": "Vanilla", "MemoriaRam": 4096 }
    ]);
    fs::write(data.join("perfiles.json"), json.to_string()).unwrap();

    let p = read_legacy(root.path()).unwrap();
    assert_eq!(p.profiles.len(), 2);
    assert!(p.profiles.iter().all(|p| p.game_dir_exists), "{:#?}", p.profiles);
    assert!(!has(&p, |w| matches!(w, Warning::GameDirNotFound { .. })));
    assert!(has(&p, |w| matches!(w, Warning::ConfigFileMissing)));
}

#[test]
fn reading_is_repeatable() {
    for name in ["normal", "messy", "corrupt_with_bak"] {
        assert_eq!(read(name), read(name), "fixture {name}");
    }
}

/// La regla más importante: leer no cambia nada en la carpeta de origen.
#[test]
fn never_writes_to_source() {
    let root = fixture("");
    let before = snapshot(&root);
    for name in ["normal", "empty", "corrupt_with_bak", "corrupt_no_bak", "messy", "no_data"] {
        let _ = read_legacy(&fixture(name));
    }
    assert_eq!(before, snapshot(&root));
}

// ---------------------------------------------------------------- utilidades

type Snapshot = BTreeMap<PathBuf, (Vec<u8>, Option<SystemTime>)>;

fn snapshot(dir: &Path) -> Snapshot {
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

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("kero-legacy-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
