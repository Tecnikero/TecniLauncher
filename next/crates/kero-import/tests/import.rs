//! Pruebas de planificación y escritura. Todo en carpetas temporales con datos falsos.

mod common;

use std::fs;
use std::path::Path;
use std::sync::{Arc, Barrier};

use common::*;
use kero_import::{
    apply, legacy_profile_id, plan, ApplyOptions, CandidateStatus, Conflict, ImportError,
    ImportPlan, PathGroup, ProfileSelection, Selection, SettingsConflict, SettingsPlan, StaleSide,
};
use kero_legacy::PathCheck;
use kero_storage::{
    load, CommitOptions, FailPoint, StoreError, StoredIcon, BACKUP_DIR, LOCK_FILE, STATE_FILE,
    TEMP_PREFIX,
};
use serde_json::Value;

fn all() -> Selection {
    Selection {
        profiles: ProfileSelection::All,
        settings: true,
    }
}

fn ids(list: &[&str]) -> Selection {
    Selection {
        profiles: ProfileSelection::Ids(list.iter().map(|s| s.to_string()).collect()),
        settings: false,
    }
}

fn fail_at(p: FailPoint) -> ApplyOptions {
    ApplyOptions {
        commit: CommitOptions { fail_at: Some(p) },
    }
}

/// Copia del fixture `normal` en una carpeta temporal.
fn normal_source(tmp: &TempDir) -> std::path::PathBuf {
    let src = tmp.join("legacy");
    copy_dir(&fixture("normal"), &src);
    src
}

fn id_of(p: &ImportPlan, name: &str) -> String {
    p.candidates
        .iter()
        .find(|c| c.draft.name == name)
        .unwrap()
        .id
        .clone()
}

fn state_bytes(dest: &Path) -> Vec<u8> {
    fs::read(dest.join(STATE_FILE)).unwrap()
}

fn edit_state(dest: &Path, f: impl FnOnce(&mut Value)) {
    let mut v: Value = serde_json::from_slice(&state_bytes(dest)).unwrap();
    f(&mut v);
    fs::write(
        dest.join(STATE_FILE),
        serde_json::to_vec_pretty(&v).unwrap(),
    )
    .unwrap();
}

#[test]
fn preview_writes_nothing() {
    let tmp = TempDir::new("preview");
    let src = normal_source(&tmp);
    let dest = tmp.join("next");
    let before = snapshot(&src);

    let p = plan(&src, &dest, &all()).unwrap();
    assert_eq!(p.candidates.len(), 5);
    assert!(p.has_changes());
    assert!(!dest.exists(), "la vista previa no crea el destino");
    assert_eq!(snapshot(&src), before);
    // Mismo plan dos veces = mismo código.
    assert_eq!(plan(&src, &dest, &all()).unwrap().code, p.code);
}

#[test]
fn selective_import_creates_only_selected() {
    let tmp = TempDir::new("selective");
    let src = normal_source(&tmp);
    let dest = tmp.join("next");
    let before = snapshot(&src);

    let preview = plan(&src, &dest, &ids(&[])).unwrap();
    assert!(preview.candidates.iter().all(|c| !c.selected));
    assert!(!preview.has_changes());
    let neo = id_of(&preview, "Neo");
    let fabric = id_of(&preview, "Fabric Mods");

    let p = plan(&src, &dest, &ids(&[&neo, &fabric])).unwrap();
    assert_eq!(p.settings, SettingsPlan::NotSelected);
    let r = apply(&p, &ApplyOptions::default()).unwrap();
    assert!(r.written);
    assert_eq!(r.revision, 1);
    assert_eq!(r.created_profiles, vec![fabric.clone(), neo.clone()]);
    assert!(!r.settings_applied);
    assert!(r.backup.is_none());

    let state = load(&dest).unwrap().state;
    assert_eq!(state.profiles.len(), 2);
    assert!(state.settings.is_none());
    assert_eq!(state.imports.len(), 1);
    for s in &state.profiles {
        let o = s.origin.as_ref().unwrap();
        assert_eq!(o.kind, "legacy-wpf");
        assert_eq!(o.source_id, p.source_id);
        assert_eq!(s.id, legacy_profile_id(&p.source_id, &o.legacy_key));
        assert!(s.game_dir.external);
    }
    // Ningún resto de la operación.
    assert!(files_with_prefix(&dest, TEMP_PREFIX).is_empty());
    assert!(!dest.join(LOCK_FILE).exists());
    // Origen intacto byte a byte (y sin cambios de fecha).
    assert_eq!(snapshot(&src), before);
}

#[test]
fn unknown_ids_are_rejected() {
    let tmp = TempDir::new("unknown");
    let src = normal_source(&tmp);
    let err = plan(&src, &tmp.join("next"), &ids(&["Neo"])).unwrap_err();
    assert!(matches!(err, ImportError::UnknownProfiles(ref v) if v == &["Neo".to_owned()]));
}

#[test]
fn repeat_import_is_idempotent_with_stable_ids() {
    let tmp = TempDir::new("repeat");
    let src = normal_source(&tmp);
    let dest = tmp.join("next");

    let first = plan(&src, &dest, &all()).unwrap();
    apply(&first, &ApplyOptions::default()).unwrap();
    let after_first = state_bytes(&dest);

    let second = plan(&src, &dest, &all()).unwrap();
    assert!(!second.has_changes());
    assert_eq!(second.settings, SettingsPlan::AlreadyImported);
    for (a, b) in first.candidates.iter().zip(&second.candidates) {
        assert_eq!(a.id, b.id, "los ID no cambian entre ejecuciones");
        assert_eq!(b.status, CandidateStatus::AlreadyImported);
    }
    let r = apply(&second, &ApplyOptions::default()).unwrap();
    assert!(!r.written);
    assert_eq!(state_bytes(&dest), after_first, "no se reescribe nada");
    assert_eq!(load(&dest).unwrap().state.profiles.len(), 5);
}

#[test]
fn ids_do_not_depend_on_the_name_in_next() {
    let tmp = TempDir::new("rename-next");
    let src = normal_source(&tmp);
    let dest = tmp.join("next");
    apply(
        &plan(&src, &dest, &all()).unwrap(),
        &ApplyOptions::default(),
    )
    .unwrap();

    // El usuario renombra y cambia la RAM en Next.
    edit_state(&dest, |v| {
        for p in v["profiles"].as_array_mut().unwrap() {
            p["name"] = Value::String(format!("Editado {}", p["name"].as_str().unwrap()));
            p["memory_mb"] = Value::from(2048);
        }
        v["settings"]["offline_name"] = Value::String("CambiadoEnNext".into());
    });
    let edited = state_bytes(&dest);

    let again = plan(&src, &dest, &all()).unwrap();
    assert!(again
        .candidates
        .iter()
        .all(|c| c.status == CandidateStatus::AlreadyImported));
    assert_eq!(again.settings, SettingsPlan::AlreadyImported);
    assert!(!apply(&again, &ApplyOptions::default()).unwrap().written);
    assert_eq!(
        state_bytes(&dest),
        edited,
        "se conservan las ediciones de Next"
    );
}

#[test]
fn source_change_after_import_is_a_conflict_not_an_overwrite() {
    let tmp = TempDir::new("src-changed");
    let src = tmp.join("legacy");
    write_source(
        &src,
        &[wpf_profile("A", r"C:\x\A"), wpf_profile("B", r"C:\x\B")],
        Some(&wpf_config()),
    );
    let dest = tmp.join("next");
    apply(
        &plan(&src, &dest, &all()).unwrap(),
        &ApplyOptions::default(),
    )
    .unwrap();
    let saved = state_bytes(&dest);

    let mut a = wpf_profile("A", r"C:\x\A");
    a["MemoriaRam"] = Value::from(8192);
    let mut cfg = wpf_config();
    cfg["JuegoAncho"] = Value::from(1920);
    write_source(&src, &[a, wpf_profile("B", r"C:\x\B")], Some(&cfg));

    let p = plan(&src, &dest, &all()).unwrap();
    assert_eq!(
        p.candidates[0].status,
        CandidateStatus::Conflict(Conflict::SourceChangedSinceImport)
    );
    assert_eq!(p.candidates[1].status, CandidateStatus::AlreadyImported);
    assert_eq!(
        p.settings,
        SettingsPlan::Conflict(SettingsConflict::SourceChangedSinceImport)
    );
    assert!(!p.has_changes());
    apply(&p, &ApplyOptions::default()).unwrap();
    assert_eq!(state_bytes(&dest), saved);
}

#[test]
fn name_and_folder_conflicts_are_explicit() {
    let tmp = TempDir::new("conflicts");
    let src = tmp.join("legacy");
    write_source(
        &src,
        &[
            wpf_profile("Survival", r"C:\x\Survival"),
            wpf_profile("Renombrado", r"C:\x\Viejo"),
            wpf_profile("Libre", r"C:\x\Libre"),
            wpf_profile("libre", r"C:\x\libre2"),
        ],
        Some(&wpf_config()),
    );
    let dest = tmp.join("next");
    // Estado de Next con perfiles creados a mano (sin origen) y ajustes propios.
    let other = tmp.join("other");
    write_source(
        &other,
        &[
            wpf_profile("SURVIVAL", r"C:\y\Survival"),
            wpf_profile("Otro nombre", r"c:/X/Viejo/"),
        ],
        Some(&wpf_config()),
    );
    apply(
        &plan(&other, &dest, &all()).unwrap(),
        &ApplyOptions::default(),
    )
    .unwrap();
    let before = state_bytes(&dest);

    let p = plan(&src, &dest, &all()).unwrap();
    let st = |n: &str| {
        p.candidates
            .iter()
            .find(|c| c.draft.name == n)
            .unwrap()
            .status
            .clone()
    };
    assert!(
        matches!(st("Survival"), CandidateStatus::Conflict(Conflict::NameInUse { ref other_name, .. }) if other_name == "SURVIVAL")
    );
    assert!(
        matches!(st("Renombrado"), CandidateStatus::Conflict(Conflict::GameDirInUse { ref other_name, .. }) if other_name == "Otro nombre")
    );
    assert_eq!(st("Libre"), CandidateStatus::New);
    // Duplicado dentro de la misma importación (sin distinguir mayúsculas).
    assert!(
        matches!(st("libre"), CandidateStatus::Conflict(Conflict::NameInUse { ref other_name, .. }) if other_name == "Libre")
    );
    // Los ajustes del destino vienen de otro origen: no se sobrescriben.
    assert_eq!(
        p.settings,
        SettingsPlan::Conflict(SettingsConflict::AlreadyPresent)
    );

    let r = apply(&p, &ApplyOptions::default()).unwrap();
    assert_eq!(r.created_profiles, vec![id_of(&p, "Libre")]);
    let state = load(&dest).unwrap().state;
    assert_eq!(state.profiles.len(), 3);
    // Los perfiles existentes siguen exactamente igual.
    let old: kero_storage::StoreFile = serde_json::from_slice(&before).unwrap();
    assert_eq!(&state.profiles[..2], &old.profiles[..]);
    assert_eq!(state.settings, old.settings);
}

#[test]
fn stale_source_is_detected() {
    let tmp = TempDir::new("stale-src");
    let src = normal_source(&tmp);
    let dest = tmp.join("next");
    let p = plan(&src, &dest, &all()).unwrap();

    let cfg = src.join("Data").join("config.json");
    let mut bytes = fs::read(&cfg).unwrap();
    bytes.extend_from_slice(b"\n");
    fs::write(&cfg, bytes).unwrap();

    let err = apply(&p, &ApplyOptions::default()).unwrap_err();
    assert!(
        matches!(err, ImportError::StalePlan(StaleSide::Source)),
        "{err}"
    );
    assert!(!dest.join(STATE_FILE).exists());
    assert!(!dest.join(LOCK_FILE).exists());
    // Con un plan nuevo cambia el código.
    assert_ne!(plan(&src, &dest, &all()).unwrap().code, p.code);
}

#[test]
fn stale_destination_is_detected() {
    let tmp = TempDir::new("stale-dest");
    let src = normal_source(&tmp);
    let dest = tmp.join("next");
    let p_all = plan(&src, &dest, &all()).unwrap();
    let neo = id_of(&p_all, "Neo");
    let p_neo = plan(&src, &dest, &ids(&[&neo])).unwrap();

    apply(&p_neo, &ApplyOptions::default()).unwrap();
    let saved = state_bytes(&dest);
    let err = apply(&p_all, &ApplyOptions::default()).unwrap_err();
    assert!(
        matches!(err, ImportError::StalePlan(StaleSide::Destination)),
        "{err}"
    );
    assert_eq!(state_bytes(&dest), saved);
    // Un plan sin cambios también avisa si quedó viejo.
    let p_none = plan(&src, &dest, &ids(&[])).unwrap();
    edit_state(&dest, |v| {
        v["profiles"][0]["name"] = Value::String("x".into())
    });
    assert!(matches!(
        apply(&p_none, &ApplyOptions::default()),
        Err(ImportError::StalePlan(StaleSide::Destination))
    ));
}

#[test]
fn corrupt_or_newer_state_is_never_touched() {
    let tmp = TempDir::new("bad-state");
    let src = normal_source(&tmp);

    let cases: [(&str, &[u8]); 4] = [
        ("garbage", b"{ esto no es json"),
        ("unknown-field", br#"{"schema_version":1,"revision":0,"profiles":[],"settings":null,"imports":[],"extra":1}"#),
        ("newer", br#"{"schema_version":2,"revision":7,"lo_que_sea":true}"#),
        ("no-version", br#"{"revision":0}"#),
    ];
    for (name, bytes) in cases {
        let dest = tmp.join(name);
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join(STATE_FILE), bytes).unwrap();
        let before = snapshot(&dest);
        let err = plan(&src, &dest, &all()).unwrap_err();
        match (name, &err) {
            ("newer", ImportError::Store(StoreError::NewerSchema { found: 2, .. })) => {}
            ("newer", _) => panic!("{name}: {err}"),
            (_, ImportError::Store(StoreError::Corrupt { .. })) => {}
            _ => panic!("{name}: {err}"),
        }
        assert_eq!(snapshot(&dest), before, "{name}: el destino no cambia");
    }
}

#[test]
fn duplicate_ids_in_state_are_corrupt() {
    let tmp = TempDir::new("dup-ids");
    let src = normal_source(&tmp);
    let dest = tmp.join("next");
    apply(
        &plan(&src, &dest, &all()).unwrap(),
        &ApplyOptions::default(),
    )
    .unwrap();
    edit_state(&dest, |v| {
        let first = v["profiles"][0].clone();
        v["profiles"].as_array_mut().unwrap().push(first);
    });
    assert!(matches!(
        plan(&src, &dest, &all()),
        Err(ImportError::Store(StoreError::Corrupt { .. }))
    ));
}

#[test]
fn paths_are_classified_per_host_and_stored_verbatim() {
    let tmp = TempDir::new("paths");
    let existing = tmp.join("instancia real");
    fs::create_dir_all(&existing).unwrap();
    let existing_text = existing.to_string_lossy().into_owned();
    let src = tmp.join("legacy");
    write_source(
        &src,
        &[
            wpf_profile("win", r"C:\NoExiste\kero\win"),
            wpf_profile("unc", r"\\NAS-QUE-NO-EXISTE\juegos\x"),
            wpf_profile("posix", "/home/nadie/kero/posix"),
            wpf_profile("relativa", r"Instances\rel"),
            wpf_profile("existe", &existing_text),
        ],
        None,
    );
    let dest = tmp.join("next");
    let p = plan(&src, &dest, &all()).unwrap();
    let check = |n: &str| {
        p.candidates
            .iter()
            .find(|c| c.draft.name == n)
            .unwrap()
            .path_check
    };

    assert_eq!(check("existe"), PathCheck::Exists);
    assert_eq!(PathGroup::of(check("existe")), PathGroup::Usable);
    assert_eq!(check("relativa"), PathCheck::Relative);
    assert_eq!(PathGroup::of(check("relativa")), PathGroup::Incompatible);
    if cfg!(windows) {
        assert_eq!(check("win"), PathCheck::Missing);
        assert_eq!(check("unc"), PathCheck::NotChecked, "UNC: sin acceso a red");
        assert!(matches!(check("posix"), PathCheck::Incompatible(_)));
    } else {
        assert!(matches!(check("win"), PathCheck::Incompatible(_)));
        assert!(matches!(check("unc"), PathCheck::Incompatible(_)));
        assert_eq!(check("posix"), PathCheck::Missing);
    }

    apply(&p, &ApplyOptions::default()).unwrap();
    let state = load(&dest).unwrap().state;
    let stored = |n: &str| {
        state
            .profiles
            .iter()
            .find(|s| s.name == n)
            .unwrap()
            .game_dir
            .path
            .clone()
    };
    // Se guarda el texto original: nunca se reinterpreta.
    assert_eq!(stored("win"), r"C:\NoExiste\kero\win");
    assert_eq!(stored("unc"), r"\\NAS-QUE-NO-EXISTE\juegos\x");
    assert_eq!(stored("posix"), "/home/nadie/kero/posix");
    assert_eq!(stored("relativa"), r"Instances\rel");
    assert_eq!(stored("existe"), existing_text);
    // La instancia real no se tocó.
    assert!(fs::read_dir(&existing).unwrap().next().is_none());
}

#[test]
fn forbidden_destinations_are_rejected() {
    let tmp = TempDir::new("forbidden");
    let src = tmp.join("legacy");
    let game = tmp.join("juego");
    fs::create_dir_all(game.join("saves")).unwrap();
    write_source(
        &src,
        &[wpf_profile("A", &game.to_string_lossy())],
        Some(&wpf_config()),
    );
    let before_src = snapshot(&src);
    let before_game = snapshot(&game);

    let cases = [
        src.clone(),
        src.join("Data"),
        src.join("Next"),
        tmp.path().to_path_buf(),
        game.clone(),
        game.join("saves").join("next"),
    ];
    for dest in &cases {
        let err = plan(&src, dest, &all()).unwrap_err();
        assert!(
            matches!(
                err,
                ImportError::Store(StoreError::ForbiddenDestination { .. })
            ),
            "{}: {err}",
            dest.display()
        );
    }
    // En mayúsculas también, en Windows.
    if cfg!(windows) {
        let upper = std::path::PathBuf::from(src.to_string_lossy().to_uppercase()).join("x");
        assert!(plan(&src, &upper, &all()).is_err());
    }
    assert!(!src.join("Next").exists());
    assert_eq!(snapshot(&src), before_src);
    assert_eq!(snapshot(&game), before_game);
}

#[cfg(unix)]
#[test]
fn symlink_into_source_is_rejected() {
    let tmp = TempDir::new("symlink");
    let src = normal_source(&tmp);
    let link = tmp.join("enlace");
    std::os::unix::fs::symlink(&src, &link).unwrap();
    for dest in [link.clone(), link.join("Next")] {
        assert!(matches!(
            plan(&src, &dest, &all()),
            Err(ImportError::Store(StoreError::ForbiddenDestination { .. }))
        ));
    }
    // Un enlace roto tampoco se acepta.
    let broken = tmp.join("roto");
    std::os::unix::fs::symlink(tmp.join("no-existe"), &broken).unwrap();
    assert!(plan(&src, &broken.join("x"), &all()).is_err());
}

#[cfg(windows)]
#[test]
fn junction_into_source_is_rejected() {
    let tmp = TempDir::new("junction");
    let src = normal_source(&tmp);
    let link = tmp.join("enlace");
    let ok = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&link)
        .arg(&src)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "mklink /J no funcionó");
    let before = snapshot(&src);
    for dest in [link.clone(), link.join("Next")] {
        let err = plan(&src, &dest, &all()).unwrap_err();
        assert!(
            matches!(
                err,
                ImportError::Store(StoreError::ForbiddenDestination { .. })
            ),
            "{}: {err}",
            dest.display()
        );
    }
    assert_eq!(snapshot(&src), before);
    // Quitar la junction sin tocar su destino.
    fs::remove_dir(&link).unwrap();
    assert_eq!(snapshot(&src), before);
}

/// Prepara un destino con un estado previo y un plan pendiente que añade un perfil.
fn store_with_pending_plan(tmp: &TempDir) -> (std::path::PathBuf, ImportPlan, Vec<u8>) {
    let src = normal_source(tmp);
    let dest = tmp.join("next");
    let p0 = plan(&src, &dest, &ids(&[])).unwrap();
    let neo = id_of(&p0, "Neo");
    let quilt = id_of(&p0, "Quilt");
    apply(
        &plan(&src, &dest, &ids(&[&neo])).unwrap(),
        &ApplyOptions::default(),
    )
    .unwrap();
    let saved = state_bytes(&dest);
    let pending = plan(&src, &dest, &ids(&[&quilt])).unwrap();
    (dest, pending, saved)
}

#[test]
fn failure_before_commit_keeps_old_state_and_cleans_up() {
    for point in [FailPoint::AfterTempWrite, FailPoint::AfterBackup] {
        let tmp = TempDir::new("fail");
        let (dest, pending, saved) = store_with_pending_plan(&tmp);

        let err = apply(&pending, &fail_at(point)).unwrap_err();
        assert!(matches!(err, ImportError::Store(StoreError::Injected(p)) if p == point));
        assert_eq!(
            state_bytes(&dest),
            saved,
            "{point:?}: estado anterior intacto"
        );
        assert!(
            files_with_prefix(&dest, TEMP_PREFIX).is_empty(),
            "{point:?}: temporal borrado"
        );
        assert!(
            !dest.join(LOCK_FILE).exists(),
            "{point:?}: bloqueo liberado"
        );

        // El mismo plan sigue siendo válido: reintento determinista.
        let r = apply(&pending, &ApplyOptions::default()).unwrap();
        assert_eq!(r.revision, 2);
        let backup = r.backup.unwrap();
        assert_eq!(
            fs::read(&backup).unwrap(),
            saved,
            "la copia es el estado anterior"
        );
        assert_eq!(load(&dest).unwrap().state.profiles.len(), 2);
    }
}

#[test]
fn crash_leaves_lock_and_temp_and_recovery_is_manual() {
    let tmp = TempDir::new("crash");
    let (dest, pending, saved) = store_with_pending_plan(&tmp);

    let err = apply(&pending, &fail_at(FailPoint::CrashAfterTempWrite)).unwrap_err();
    assert!(matches!(
        err,
        ImportError::Store(StoreError::Injected(FailPoint::CrashAfterTempWrite))
    ));
    // "Proceso muerto": el estado sigue siendo el anterior, completo.
    assert_eq!(state_bytes(&dest), saved);
    let stray = files_with_prefix(&dest, TEMP_PREFIX);
    assert_eq!(stray.len(), 1);
    let stray_bytes = fs::read(&stray[0]).unwrap();
    assert!(dest.join(LOCK_FILE).exists());

    // Mientras el bloqueo exista, nadie escribe.
    let again = plan(
        &pending.source_root,
        &dest,
        &Selection {
            profiles: ProfileSelection::All,
            settings: false,
        },
    )
    .unwrap();
    assert!(matches!(
        apply(&again, &ApplyOptions::default()),
        Err(ImportError::Store(StoreError::Locked { .. }))
    ));
    assert_eq!(state_bytes(&dest), saved);

    // Recuperación documentada: borrar el bloqueo y generar un plan nuevo.
    fs::remove_file(dest.join(LOCK_FILE)).unwrap();
    let fresh = plan(&pending.source_root, &dest, &all()).unwrap();
    let r = apply(&fresh, &ApplyOptions::default()).unwrap();
    assert!(r.written);
    assert_eq!(load(&dest).unwrap().state.profiles.len(), 5);
    // El temporal ajeno (de la operación muerta) no se toca.
    assert_eq!(fs::read(&stray[0]).unwrap(), stray_bytes);
}

#[test]
fn concurrent_imports_never_corrupt_the_store() {
    for round in 0..5 {
        let tmp = TempDir::new("concurrent");
        let src = normal_source(&tmp);
        let dest = tmp.join("next");
        let p0 = plan(&src, &dest, &ids(&[])).unwrap();
        let plans: Vec<ImportPlan> = p0
            .candidates
            .iter()
            .map(|c| plan(&src, &dest, &ids(&[&c.id])).unwrap())
            .collect();

        let barrier = Arc::new(Barrier::new(plans.len()));
        let handles: Vec<_> = plans
            .into_iter()
            .map(|p| {
                let b = barrier.clone();
                std::thread::spawn(move || {
                    b.wait();
                    apply(&p, &ApplyOptions::default())
                })
            })
            .collect();
        let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();

        let ok = results.iter().filter(|r| r.is_ok()).count();
        assert_eq!(ok, 1, "ronda {round}: solo gana un plan");
        for r in results.iter().filter_map(|r| r.as_ref().err()) {
            assert!(
                matches!(
                    r,
                    ImportError::StalePlan(StaleSide::Destination)
                        | ImportError::Store(StoreError::Locked { .. })
                ),
                "ronda {round}: {r}"
            );
        }
        let state = load(&dest).unwrap().state;
        assert_eq!(state.revision, 1);
        assert_eq!(state.profiles.len(), 1);
        assert!(!dest.join(LOCK_FILE).exists());
        assert!(files_with_prefix(&dest, TEMP_PREFIX).is_empty());
    }
}

#[test]
fn sessions_and_secrets_are_never_imported() {
    let tmp = TempDir::new("secrets");
    let src = tmp.join("legacy");
    let mut cfg = wpf_config();
    cfg["EsTecniStudio"] = Value::Bool(true);
    cfg["TokenSecreto"] = Value::String("SECRETO-TOKEN-123".into());
    cfg["AccessToken"] = Value::String("SECRETO-ACCESS-456".into());
    cfg["Password"] = Value::String("SECRETO-PASS-789".into());
    write_source(&src, &[wpf_profile("A", r"C:\x\A")], Some(&cfg));
    let data = src.join("Data");
    fs::write(
        data.join("session.json"),
        br#"{"token":"SECRETO-SESION-000"}"#,
    )
    .unwrap();
    fs::write(data.join("msal_cache.bin"), b"SECRETO-MSAL-111").unwrap();
    fs::write(
        data.join("analytics.json"),
        br#"{"id":"SECRETO-ANALITICA-222"}"#,
    )
    .unwrap();
    let before = snapshot(&src);

    let dest = tmp.join("next");
    let p = plan(&src, &dest, &all()).unwrap();
    apply(&p, &ApplyOptions::default()).unwrap();

    let mut written = Vec::new();
    for (path, (bytes, _)) in snapshot(&dest) {
        written.extend_from_slice(path.to_string_lossy().as_bytes());
        written.extend_from_slice(&bytes);
    }
    let text = String::from_utf8_lossy(&written);
    for secret in [
        "SECRETO",
        "TecniStudio",
        "EsTecniStudio",
        "token",
        "Password",
    ] {
        assert!(!text.contains(secret), "el destino contiene «{secret}»");
    }
    // Los archivos ajenos no forman parte de la huella: cambiarlos no invalida el plan.
    fs::write(data.join("session.json"), b"otro").unwrap();
    assert_eq!(
        plan(&src, &dest, &all()).unwrap().source_fingerprint,
        p.source_fingerprint
    );
    fs::write(
        data.join("session.json"),
        br#"{"token":"SECRETO-SESION-000"}"#,
    )
    .unwrap();
    // Contenido del origen intacto.
    let after = snapshot(&src);
    assert_eq!(
        after.keys().collect::<Vec<_>>(),
        before.keys().collect::<Vec<_>>()
    );
    for (k, (bytes, _)) in &before {
        assert_eq!(&after[k].0, bytes, "{}", k.display());
    }
}

#[test]
fn icon_urls_and_offline_name_are_kept_as_data() {
    let tmp = TempDir::new("icons");
    let src = normal_source(&tmp);
    let dest = tmp.join("next");
    apply(
        &plan(&src, &dest, &all()).unwrap(),
        &ApplyOptions::default(),
    )
    .unwrap();
    let state = load(&dest).unwrap().state;
    let pack = state
        .profiles
        .iter()
        .find(|s| s.name == "Pack Ñandú")
        .unwrap();
    assert_eq!(
        pack.icon,
        StoredIcon::Url("https://cdn.modrinth.com/data/abc/icon.png".into())
    );
    // Nada descargado: en el destino solo hay estado (y quizá copias).
    for entry in fs::read_dir(&dest).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        assert!(
            name == STATE_FILE || name == BACKUP_DIR,
            "inesperado: {name}"
        );
    }
    // El nombre offline se guarda tal cual: el UUID offline se seguirá derivando igual.
    let s = state.settings.unwrap();
    assert_eq!(s.offline_name, "Ñandú_07");
    assert_eq!(
        kero_core::offline_uuid(&s.offline_name),
        kero_core::offline_uuid("Ñandú_07")
    );
}

#[test]
fn bad_sources_are_reported() {
    let tmp = TempDir::new("bad-src");
    let dest = tmp.join("next");
    assert!(matches!(
        plan(&tmp.join("no-existe"), &dest, &all()),
        Err(ImportError::Legacy(kero_legacy::LegacyError::NotFound(_)))
    ));
    let empty = tmp.join("empty");
    copy_dir(&fixture("corrupt_no_bak"), &empty);
    assert!(matches!(
        plan(&empty, &dest, &all()),
        Err(ImportError::NoValidData)
    ));
    // Con copia .bak válida sí hay plan.
    let bak = tmp.join("bak");
    copy_dir(&fixture("corrupt_with_bak"), &bak);
    let p = plan(&bak, &dest, &all()).unwrap();
    assert!(!p.candidates.is_empty());
    assert!(!dest.exists());
}

/// ¿El sistema de archivos de `dir` trata `Sonda` y `sonda` como la misma entrada?
fn folds_case_at(dir: &Path) -> bool {
    let probe = dir.join("SondaMayus");
    fs::create_dir(&probe).unwrap();
    let folds = fs::symlink_metadata(dir.join("sondamayus")).is_ok();
    fs::remove_dir(&probe).unwrap();
    folds
}

fn swap_last_case(p: &Path) -> std::path::PathBuf {
    let last = p.file_name().unwrap().to_string_lossy().to_uppercase();
    p.parent().unwrap().join(last)
}

#[test]
fn case_aliases_are_judged_by_the_file_system_not_by_text() {
    let tmp = TempDir::new("case");
    let src = tmp.join("Legacy");
    copy_dir(&fixture("normal"), &src);
    let before = snapshot(&src);
    let alias = tmp.join("LEGACY");

    if folds_case_at(tmp.path()) {
        eprintln!("sistema de archivos sin distinción de mayúsculas: se prueban los alias");
        let cases = [
            alias.clone(),
            alias.join("DATA"),
            alias.join("nuevo").join("aun-no-existe"),
            swap_last_case(tmp.path()),
        ];
        for dest in &cases {
            let err = plan(&src, dest, &all()).unwrap_err();
            assert!(
                matches!(
                    err,
                    ImportError::Store(StoreError::ForbiddenDestination { .. })
                ),
                "{}: {err}",
                dest.display()
            );
        }
        // El mismo origen escrito con otras mayúsculas da los mismos ID.
        let dest = tmp.join("next");
        let a = plan(&src, &dest, &all()).unwrap();
        let b = plan(&alias, &dest, &all()).unwrap();
        assert_eq!(a.source_id, b.source_id);
        assert_eq!(
            a.candidates.iter().map(|c| &c.id).collect::<Vec<_>>(),
            b.candidates.iter().map(|c| &c.id).collect::<Vec<_>>()
        );
    } else {
        eprintln!("sistema de archivos con distinción de mayúsculas: LEGACY es otra carpeta");
        let dest = alias.join("next");
        let p = plan(&src, &dest, &all()).unwrap();
        apply(&p, &ApplyOptions::default()).unwrap();
        assert!(dest.join(STATE_FILE).exists());
        // Pero un destino dentro del origen real sigue prohibido.
        assert!(plan(&src, &src.join("next"), &all()).is_err());
    }
    assert_eq!(snapshot(&src), before);
}

fn rewrite_profiles(src: &Path, f: impl FnOnce(&mut Vec<Value>)) {
    let path = src.join("Data").join("perfiles.json");
    let mut v: Vec<Value> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    f(&mut v);
    fs::write(&path, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
}

#[test]
fn moving_the_legacy_folder_changes_identity() {
    let tmp = TempDir::new("moved");
    let old = normal_source(&tmp);
    let dest = tmp.join("next");
    let first = plan(&old, &dest, &all()).unwrap();
    apply(&first, &ApplyOptions::default()).unwrap();

    let moved = tmp.join("legacy-movido");
    fs::rename(&old, &moved).unwrap();

    // 1. Mismos nombres en Next: todo choca por nombre. Sin duplicados.
    let p = plan(&moved, &dest, &all()).unwrap();
    assert_ne!(p.source_id, first.source_id);
    for (a, b) in first.candidates.iter().zip(&p.candidates) {
        assert_ne!(a.id, b.id, "otro origen = otro ID");
        assert!(matches!(
            b.status,
            CandidateStatus::Conflict(Conflict::NameInUse { .. })
        ));
    }

    // 2. Renombrados en Next: chocan por carpeta de juego (misma ruta de texto).
    edit_state(&dest, |v| {
        for p in v["profiles"].as_array_mut().unwrap() {
            p["name"] = Value::String(format!("Mío {}", p["name"].as_str().unwrap()));
        }
    });
    let p = plan(&moved, &dest, &all()).unwrap();
    assert!(p.candidates.iter().all(|c| matches!(
        c.status,
        CandidateStatus::Conflict(Conflict::GameDirInUse { .. })
    )));

    // 3. Renombrados en Next y rutas de juego distintas en el origen: NO se detecta.
    //    Se planifican como perfiles nuevos (duplicados de los ya importados). Límite documentado.
    rewrite_profiles(&moved, |v| {
        for p in v.iter_mut() {
            let dir = p["RutaCarpeta"]
                .as_str()
                .unwrap()
                .replace(r"\Instances\", r"\Movido\");
            p["RutaCarpeta"] = Value::String(dir);
        }
    });
    let p = plan(&moved, &dest, &all()).unwrap();
    assert!(p
        .candidates
        .iter()
        .all(|c| c.status == CandidateStatus::New));
}

#[test]
fn renaming_a_profile_in_wpf() {
    let tmp = TempDir::new("wpf-rename");
    let src = normal_source(&tmp);
    let dest = tmp.join("next");
    let first = plan(&src, &dest, &all()).unwrap();
    apply(&first, &ApplyOptions::default()).unwrap();
    let neo_id = id_of(&first, "Neo");

    // Mismo perfil renombrado en el WPF, misma carpeta: conflicto de carpeta.
    rewrite_profiles(&src, |v| {
        let neo = v.iter_mut().find(|p| p["Nombre"] == "Neo").unwrap();
        neo["Nombre"] = Value::String("Neo renombrado".into());
    });
    let p = plan(&src, &dest, &all()).unwrap();
    let c = p
        .candidates
        .iter()
        .find(|c| c.draft.name == "Neo renombrado")
        .unwrap();
    assert_ne!(c.id, neo_id, "el ID depende del nombre en el WPF");
    assert!(matches!(
        &c.status,
        CandidateStatus::Conflict(Conflict::GameDirInUse { other_id, .. }) if *other_id == neo_id
    ));

    // Renombrado y con otra carpeta: es un perfil nuevo; el antiguo «Neo» sigue en Next.
    rewrite_profiles(&src, |v| {
        let neo = v
            .iter_mut()
            .find(|p| p["Nombre"] == "Neo renombrado")
            .unwrap();
        neo["RutaCarpeta"] = Value::String(r"C:\Otra\Neo renombrado".into());
    });
    let p = plan(&src, &dest, &all()).unwrap();
    let c = p
        .candidates
        .iter()
        .find(|c| c.draft.name == "Neo renombrado")
        .unwrap();
    assert_eq!(c.status, CandidateStatus::New);
    apply(&p, &ApplyOptions::default()).unwrap();
    let names: Vec<String> = load(&dest)
        .unwrap()
        .state
        .profiles
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert!(names.contains(&"Neo".to_owned()) && names.contains(&"Neo renombrado".to_owned()));
}
