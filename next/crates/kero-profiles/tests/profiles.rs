//! Crear y editar perfiles. Solo carpetas temporales y datos ficticios.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use kero_import::{apply, plan, ApplyOptions, CandidateStatus, ProfileSelection, Selection};
use kero_profiles::{
    create_profile, update_profile, Field, GameInput, IconInput, LoaderChoice, ProfileErrorCode,
    ProfileInput, SaveOptions, INSTANCES_DIR,
};
use kero_storage::{load, FailPoint, StoredIcon, StoredLoader, BACKUP_DIR, LOCK_FILE, STATE_FILE};

static N: AtomicU32 = AtomicU32::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!(
            "kero-profiles-{tag}-{}-{nanos}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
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

/// Todos los archivos bajo `dir` con su contenido.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    fn walk(d: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.insert(p.clone(), fs::read(&p).unwrap());
            }
        }
    }
    if dir.exists() {
        walk(dir, &mut out);
    }
    out
}

fn input(name: &str) -> ProfileInput {
    ProfileInput {
        name: name.into(),
        game: Some(GameInput {
            minecraft_version: "1.21.1".into(),
            loader: LoaderChoice::Fabric,
            loader_version: Some("0.16.5".into()),
        }),
        memory_mb: Some(4096),
        icon: IconInput::Builtin { index: 3 },
    }
}

fn next_dir(tmp: &TempDir) -> PathBuf {
    let d = tmp.join("next");
    fs::create_dir_all(&d).unwrap();
    d
}

fn revision(dest: &Path) -> u64 {
    load(dest).unwrap().state.revision
}

#[test]
fn create_saves_only_state_json_and_keeps_the_new_profile_selected() {
    let tmp = TempDir::new("create");
    let dest = next_dir(&tmp);

    let r = create_profile(&dest, 0, &input("  Mi perfil  "), &SaveOptions::default()).unwrap();
    assert!(r.written);
    assert_eq!(r.revision, 1);
    assert!(r.backup.is_none(), "no había estado anterior que copiar");

    // UUID v4, no derivado del nombre.
    let id = &r.profile_id;
    assert_eq!(id.len(), 36);
    assert_eq!(&id[14..15], "4");

    let p = &r.library.profiles[0];
    assert_eq!(p.id, *id);
    assert_eq!(p.name, "Mi perfil", "se recorta el nombre");
    assert_eq!(p.loader, "Fabric");
    assert_eq!(p.loader_version.as_deref(), Some("0.16.5"));
    assert_eq!(p.memory_mb, Some(4096));
    assert!(!p.imported);
    assert_eq!(p.game_dir_status.group, "pending");

    // La carpeta de juego es propia de Next, va por ID y no se crea todavía.
    let stored = load(&dest).unwrap().state.profiles[0].clone();
    assert!(!stored.game_dir.external);
    assert_eq!(stored.game_dir_path(), dest.join(INSTANCES_DIR).join(id));
    assert!(!dest.join(INSTANCES_DIR).exists());
    let files: Vec<_> = fs::read_dir(&dest)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(files, vec![STATE_FILE.to_string()]);

    // Un segundo guardado deja copia del anterior.
    let r2 = create_profile(&dest, 1, &input("Otro"), &SaveOptions::default()).unwrap();
    assert_eq!(r2.revision, 2);
    assert!(Path::new(r2.backup.as_deref().unwrap()).exists());
    assert_eq!(r2.library.profiles.len(), 2);
    assert_ne!(r2.profile_id, r.profile_id);
}

#[test]
fn edit_changes_only_the_edited_fields() {
    let tmp = TempDir::new("edit");
    let dest = next_dir(&tmp);
    let id = create_profile(&dest, 0, &input("Base"), &SaveOptions::default())
        .unwrap()
        .profile_id;
    let before = load(&dest).unwrap().state.profiles[0].clone();

    let edit = ProfileInput {
        name: "Renombrado".into(),
        game: Some(GameInput {
            minecraft_version: "1.20.4".into(),
            loader: LoaderChoice::Vanilla,
            loader_version: None,
        }),
        memory_mb: Some(6144),
        icon: IconInput::Builtin { index: 7 },
    };
    let r = update_profile(&dest, 1, &id, &edit, &SaveOptions::default()).unwrap();
    assert!(r.written);
    assert_eq!(r.profile_id, id);
    let after = load(&dest).unwrap().state.profiles[0].clone();
    assert_eq!(after.name, "Renombrado");
    assert_eq!(after.minecraft_version, "1.20.4");
    assert_eq!(after.loader, StoredLoader::Vanilla);
    assert_eq!(after.loader_version, None);
    assert_eq!(after.memory_mb, Some(6144));
    assert_eq!(after.icon, StoredIcon::Builtin(7));
    // Lo demás, igual: ID, carpeta (renombrar no mueve nada), tiempo y origen.
    assert_eq!(after.id, before.id);
    assert_eq!(after.game_dir, before.game_dir);
    assert_eq!(after.seconds_played, before.seconds_played);
    assert_eq!(after.origin, None);

    // «Conservar icono» y sin cambios: no escribe ni hace copia.
    let same = ProfileInput {
        icon: IconInput::Keep,
        game: None,
        ..edit
    };
    let bytes = fs::read(dest.join(STATE_FILE)).unwrap();
    let backups = snapshot(&dest.join(BACKUP_DIR)).len();
    let r = update_profile(&dest, 2, &id, &same, &SaveOptions::default()).unwrap();
    assert!(!r.written);
    assert_eq!(r.revision, 2);
    assert_eq!(r.profile_id, id);
    assert_eq!(fs::read(dest.join(STATE_FILE)).unwrap(), bytes);
    assert_eq!(snapshot(&dest.join(BACKUP_DIR)).len(), backups);
}

#[test]
fn invalid_data_is_rejected_field_by_field_and_nothing_is_written() {
    let tmp = TempDir::new("invalid");
    let dest = next_dir(&tmp);
    create_profile(&dest, 0, &input("Existente"), &SaveOptions::default()).unwrap();
    let bytes = fs::read(dest.join(STATE_FILE)).unwrap();

    let cases: Vec<(ProfileInput, Field)> = vec![
        (
            ProfileInput {
                name: "   ".into(),
                ..input("x")
            },
            Field::Name,
        ),
        (
            ProfileInput {
                name: "a".repeat(49),
                ..input("x")
            },
            Field::Name,
        ),
        (
            ProfileInput {
                name: "mal/nombre".into(),
                ..input("x")
            },
            Field::Name,
        ),
        (
            ProfileInput {
                name: "con\ttab".into(),
                ..input("x")
            },
            Field::Name,
        ),
        (
            ProfileInput {
                name: "..".into(),
                ..input("x")
            },
            Field::Name,
        ),
        (
            ProfileInput {
                game: None,
                ..input("Sin versión")
            },
            Field::MinecraftVersion,
        ),
        (
            ProfileInput {
                game: Some(GameInput {
                    minecraft_version: "1.21 beta".into(),
                    loader: LoaderChoice::Vanilla,
                    loader_version: None,
                }),
                ..input("Versión mala")
            },
            Field::MinecraftVersion,
        ),
        (
            ProfileInput {
                game: Some(GameInput {
                    minecraft_version: "  ".into(),
                    loader: LoaderChoice::Fabric,
                    loader_version: None,
                }),
                ..input("Versión vacía")
            },
            Field::MinecraftVersion,
        ),
        (
            ProfileInput {
                game: Some(GameInput {
                    minecraft_version: "1.21.1".into(),
                    loader: LoaderChoice::Vanilla,
                    loader_version: Some("0.16".into()),
                }),
                ..input("Vanilla con loader")
            },
            Field::LoaderVersion,
        ),
        (
            ProfileInput {
                game: Some(GameInput {
                    minecraft_version: "1.21.1".into(),
                    loader: LoaderChoice::Forge,
                    loader_version: Some("52;rm".into()),
                }),
                ..input("Loader malo")
            },
            Field::LoaderVersion,
        ),
        (
            ProfileInput {
                memory_mb: Some(100),
                ..input("Poca")
            },
            Field::MemoryMb,
        ),
        (
            ProfileInput {
                memory_mb: Some(1 << 20),
                ..input("Mucha")
            },
            Field::MemoryMb,
        ),
        (
            ProfileInput {
                icon: IconInput::Builtin { index: 11 },
                ..input("Icono")
            },
            Field::Icon,
        ),
        (
            ProfileInput {
                icon: IconInput::Builtin { index: 0 },
                ..input("Icono 0")
            },
            Field::Icon,
        ),
    ];
    for (bad, field) in cases {
        let e = create_profile(&dest, 1, &bad, &SaveOptions::default()).unwrap_err();
        assert_eq!(e.code, ProfileErrorCode::Invalid, "{bad:?}");
        assert!(e.fields.iter().any(|f| f.field == field), "{bad:?}: {e:?}");
    }
    assert_eq!(fs::read(dest.join(STATE_FILE)).unwrap(), bytes);
    assert_eq!(revision(&dest), 1);
}

#[test]
fn names_are_unique_without_case() {
    let tmp = TempDir::new("names");
    let dest = next_dir(&tmp);
    let a = create_profile(&dest, 0, &input("Survival"), &SaveOptions::default())
        .unwrap()
        .profile_id;
    create_profile(&dest, 1, &input("Creativo"), &SaveOptions::default()).unwrap();

    let e = create_profile(&dest, 2, &input("SURVIVAL"), &SaveOptions::default()).unwrap_err();
    assert_eq!(e.code, ProfileErrorCode::NameInUse);
    assert_eq!(e.fields[0].field, Field::Name);

    let e = update_profile(&dest, 2, &a, &input("creativo"), &SaveOptions::default()).unwrap_err();
    assert_eq!(e.code, ProfileErrorCode::NameInUse);

    // Cambiar solo las mayúsculas del propio nombre sí se puede.
    let r = update_profile(&dest, 2, &a, &input("SURVIVAL"), &SaveOptions::default()).unwrap();
    assert!(r.written);
    assert_eq!(revision(&dest), 3);
}

#[test]
fn a_changed_store_is_never_overwritten() {
    let tmp = TempDir::new("stale");
    let dest = next_dir(&tmp);
    let id = create_profile(&dest, 0, &input("Uno"), &SaveOptions::default())
        .unwrap()
        .profile_id;
    // Otra ventana guarda mientras el formulario estaba abierto (revisión 1 → 2).
    create_profile(&dest, 1, &input("Dos"), &SaveOptions::default()).unwrap();
    let bytes = fs::read(dest.join(STATE_FILE)).unwrap();

    let e = update_profile(&dest, 1, &id, &input("Cambio"), &SaveOptions::default()).unwrap_err();
    assert_eq!(e.code, ProfileErrorCode::Changed);
    assert!(!e.recovery.is_empty());
    let e = create_profile(&dest, 1, &input("Tres"), &SaveOptions::default()).unwrap_err();
    assert_eq!(e.code, ProfileErrorCode::Changed);
    assert_eq!(fs::read(dest.join(STATE_FILE)).unwrap(), bytes);

    let e =
        update_profile(&dest, 2, "no-existe", &input("X"), &SaveOptions::default()).unwrap_err();
    assert_eq!(e.code, ProfileErrorCode::NotFound);
}

#[test]
fn locked_or_forbidden_folders_are_refused() {
    let tmp = TempDir::new("locked");
    let dest = next_dir(&tmp);
    create_profile(&dest, 0, &input("Uno"), &SaveOptions::default()).unwrap();
    fs::write(dest.join(LOCK_FILE), "pid=1 host=otro created_unix_nanos=0").unwrap();
    let e = create_profile(&dest, 1, &input("Dos"), &SaveOptions::default()).unwrap_err();
    assert_eq!(e.code, ProfileErrorCode::Locked);
    assert!(!e.recovery.is_empty());
    assert_eq!(revision(&dest), 1);
    fs::remove_file(dest.join(LOCK_FILE)).unwrap();

    // Una carpeta de datos dentro de la carpeta de juego de uno de sus perfiles.
    let game = tmp.join("juego");
    let inner = game.join("next");
    fs::create_dir_all(&inner).unwrap();
    let state = serde_json::json!({
        "schema_version": 1, "revision": 1, "settings": null, "imports": [],
        "profiles": [{
            "id": "11111111-1111-4111-8111-111111111111", "name": "Raro",
            "minecraft_version": "1.21.1", "loader": "vanilla", "loader_version": null,
            "game_dir": { "path": game.display().to_string(), "external": true },
            "memory_mb": null, "performance_mode": false, "seconds_played": 0,
            "icon": "default", "origin": null
        }]
    });
    fs::write(
        inner.join(STATE_FILE),
        serde_json::to_vec_pretty(&state).unwrap(),
    )
    .unwrap();
    let e = create_profile(&inner, 1, &input("Dos"), &SaveOptions::default()).unwrap_err();
    assert_eq!(e.code, ProfileErrorCode::ForbiddenDestination);

    // Una carpeta que no existe no se crea.
    let gone = tmp.join("no-existe");
    let e = create_profile(&gone, 0, &input("X"), &SaveOptions::default()).unwrap_err();
    assert_eq!(e.code, ProfileErrorCode::ForbiddenDestination);
    assert!(!gone.exists());
}

#[test]
fn a_failed_save_never_reports_success_and_keeps_state_json() {
    let tmp = TempDir::new("fail");
    let dest = next_dir(&tmp);
    let id = create_profile(&dest, 0, &input("Uno"), &SaveOptions::default())
        .unwrap()
        .profile_id;
    let bytes = fs::read(dest.join(STATE_FILE)).unwrap();
    for at in [FailPoint::AfterTempWrite, FailPoint::AfterBackup] {
        let opts = SaveOptions { fail_at: Some(at) };
        let e = create_profile(&dest, 1, &input("Dos"), &opts).unwrap_err();
        assert_eq!(e.code, ProfileErrorCode::WriteFailed, "{at:?}");
        assert!(!e.recovery.is_empty());
        let e = update_profile(&dest, 1, &id, &input("Cambio"), &opts).unwrap_err();
        assert_eq!(e.code, ProfileErrorCode::WriteFailed, "{at:?}");
        assert_eq!(fs::read(dest.join(STATE_FILE)).unwrap(), bytes);
        assert!(!dest.join(LOCK_FILE).exists(), "el bloqueo se suelta");
    }
    // Y después se puede guardar normalmente.
    assert!(create_profile(&dest, 1, &input("Dos"), &SaveOptions::default()).is_ok());
}

/// Origen WPF ficticio con una carpeta de juego que tiene un mundo y un mod.
fn legacy_with_game(tmp: &TempDir) -> (PathBuf, PathBuf) {
    let game = tmp.join("instancias").join("Survival");
    fs::create_dir_all(game.join("saves").join("Mundo")).unwrap();
    fs::create_dir_all(game.join("mods")).unwrap();
    fs::write(
        game.join("saves").join("Mundo").join("level.dat"),
        b"mundo ficticio",
    )
    .unwrap();
    fs::write(game.join("mods").join("mod.jar"), b"mod ficticio").unwrap();
    let legacy = tmp.join("legacy");
    fs::create_dir_all(legacy.join("Data")).unwrap();
    let perfiles = serde_json::json!([{
        "Nombre": "Survival", "Version": "1.20.1", "TipoLoader": "Forge",
        "RutaCarpeta": game.display().to_string(), "SegundosJugados": 3600,
        "ModoRendimientoActivado": true, "MemoriaRam": 3000,
        "VersionLoaderExacta": "47.2.0", "IconoPath": "/Resources/Icons/icon5.png"
    }]);
    fs::write(
        legacy.join("Data").join("perfiles.json"),
        serde_json::to_vec_pretty(&perfiles).unwrap(),
    )
    .unwrap();
    (legacy, game)
}

fn import_all(legacy: &Path, dest: &Path) -> kero_import::ImportPlan {
    plan(
        legacy,
        dest,
        &Selection {
            profiles: ProfileSelection::All,
            settings: false,
        },
    )
    .unwrap()
}

#[test]
fn imported_profiles_can_be_edited_only_in_next() {
    let tmp = TempDir::new("imported");
    let (legacy, game) = legacy_with_game(&tmp);
    let dest = next_dir(&tmp);
    apply(&import_all(&legacy, &dest), &ApplyOptions::default()).unwrap();
    let imported = load(&dest).unwrap().state.profiles[0].clone();
    assert!(imported.origin.is_some());

    let legacy_before = snapshot(&legacy);
    let game_before = snapshot(&game);

    // Cambiar versión o loader no se permite en un importado.
    let e = update_profile(
        &dest,
        1,
        &imported.id,
        &input("Otro"),
        &SaveOptions::default(),
    )
    .unwrap_err();
    assert_eq!(e.code, ProfileErrorCode::GameLocked);

    // Conservar la memoria importada (3000 MB) aunque no sea múltiplo de 512, e icono.
    let keep = ProfileInput {
        name: "Survival en Next".into(),
        game: None,
        memory_mb: Some(3000),
        icon: IconInput::Keep,
    };
    let r = update_profile(&dest, 1, &imported.id, &keep, &SaveOptions::default()).unwrap();
    assert!(r.written);
    let p = &r.library.profiles[0];
    assert!(p.imported);
    assert_eq!(p.name, "Survival en Next");

    let edited = ProfileInput {
        memory_mb: Some(8192),
        icon: IconInput::Builtin { index: 9 },
        ..keep
    };
    update_profile(&dest, 2, &imported.id, &edited, &SaveOptions::default()).unwrap();

    let after = load(&dest).unwrap().state.profiles[0].clone();
    assert_eq!(
        after.origin, imported.origin,
        "se conserva la identidad del WPF"
    );
    assert_eq!(
        after.game_dir, imported.game_dir,
        "sigue apuntando a la misma carpeta"
    );
    assert_eq!(after.minecraft_version, "1.20.1");
    assert_eq!(after.loader, StoredLoader::Forge);
    assert_eq!(after.seconds_played, 3600);
    assert!(after.performance_mode);
    assert_eq!(after.memory_mb, Some(8192));
    assert_eq!(after.icon, StoredIcon::Builtin(9));

    // El WPF y la carpeta de juego (mundo y mod) no cambian.
    assert_eq!(snapshot(&legacy), legacy_before);
    assert_eq!(snapshot(&game), game_before);

    // Volver a ejecutar el asistente: «ya importado» y no escribe nada.
    let again = import_all(&legacy, &dest);
    assert_eq!(again.candidates[0].status, CandidateStatus::AlreadyImported);
    assert!(!again.has_changes());
    let r = apply(&again, &ApplyOptions::default()).unwrap();
    assert!(!r.written);
    let still = load(&dest).unwrap().state.profiles[0].clone();
    assert_eq!(still, after, "las ediciones de Next se conservan");
}
