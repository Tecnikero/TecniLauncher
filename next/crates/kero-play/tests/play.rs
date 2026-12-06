//! Jugar con datos y carpetas temporales, un Mojang falso y un «Java» que es una orden del
//! sistema. Nada de esto abre Minecraft de verdad.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use kero_minecraft::testing::{platform, universe, VERSION};
use kero_minecraft::{GameProcess, LaunchSpec, McError, McErrorCode};
use kero_play::{
    play_block, saved_offline_name, PlayBlockCode, PlayConfig, PlaySession, PlayStatus,
};
use kero_profiles::{
    create_profile, GameInput, IconInput, LoaderChoice, ProfileInput, SaveOptions,
};
use serde_json::{json, Value};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p =
            std::env::temp_dir().join(format!("kero-play-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Self(kero_storage::canonical(&p).unwrap())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn new_profile(dir: &Path, name: &str, loader: LoaderChoice) -> String {
    let rev = kero_storage::load(dir).unwrap().state.revision;
    create_profile(
        dir,
        rev,
        &ProfileInput {
            name: name.into(),
            game: Some(GameInput {
                minecraft_version: VERSION.into(),
                loader,
                loader_version: None,
            }),
            memory_mb: None,
            icon: IconInput::Default,
        },
        &SaveOptions::default(),
    )
    .unwrap()
    .profile_id
}

fn edit_state(dir: &Path, f: impl FnOnce(&mut Value)) {
    let p = dir.join("state.json");
    let mut v: Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
    f(&mut v);
    fs::write(&p, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
}

fn shell(script: &str, cwd: &Path) -> LaunchSpec {
    let (program, args) = if cfg!(windows) {
        ("cmd.exe", vec!["/C".to_owned(), script.to_owned()])
    } else {
        ("/bin/sh", vec!["-c".to_owned(), script.to_owned()])
    };
    LaunchSpec {
        program: program.into(),
        args,
        cwd: cwd.to_path_buf(),
        uuid: String::new(),
    }
}

/// «Juego» que se abre y se cierra bien, comprobando que recibió la línea de arranque.
fn game_ok(spec: &LaunchSpec) -> Result<GameProcess, McError> {
    assert!(spec.args.iter().any(|a| a == "--username"));
    assert!(spec.args.iter().any(|a| a == "Kero_01"));
    GameProcess::spawn(&shell("echo juego abierto", &spec.cwd))
}

fn java_missing(spec: &LaunchSpec) -> Result<GameProcess, McError> {
    let mut spec = spec.clone();
    spec.program = spec.cwd.join("no-existe-java");
    GameProcess::spawn(&spec)
}

fn game_crash(spec: &LaunchSpec) -> Result<GameProcess, McError> {
    GameProcess::spawn(&shell(
        "echo Exception in thread main 1>&2 && exit 1",
        &spec.cwd,
    ))
}

fn config(u: &kero_minecraft::testing::Universe, spawn: kero_play::Spawner) -> PlayConfig {
    PlayConfig {
        fetcher: u.mojang.clone(),
        platform: platform(),
        spawn,
    }
}

fn wait_end(s: &PlaySession) -> PlayStatus {
    let t = Instant::now();
    loop {
        let st = s.status();
        if !st.is_busy() {
            return st;
        }
        assert!(t.elapsed() < Duration::from_secs(30), "no terminó: {st:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn only_vanilla_profiles_made_in_next_can_play() {
    let tmp = TempDir::new("rules");
    let dir = &tmp.0;
    let vanilla = new_profile(dir, "Vanilla", LoaderChoice::Vanilla);
    let fabric = new_profile(dir, "Fabric", LoaderChoice::Fabric);
    let forge = new_profile(dir, "Forge", LoaderChoice::Forge);
    let neo = new_profile(dir, "Neo", LoaderChoice::NeoForge);
    let quilt = new_profile(dir, "Quilt", LoaderChoice::Quilt);
    let imported = new_profile(dir, "Importado", LoaderChoice::Vanilla);
    let moved = new_profile(dir, "Movido", LoaderChoice::Vanilla);
    edit_state(dir, |v| {
        for p in v["profiles"].as_array_mut().unwrap() {
            if p["id"] == json!(imported) {
                p["origin"] = json!({"kind": "legacy-wpf", "source_id": "x", "legacy_key": "Importado", "imported_values_hash": "x",
                                     "imported_at_revision": 1});
            }
            if p["id"] == json!(moved) {
                p["game_dir"]["path"] = json!(dir.join("otra").to_string_lossy());
            }
        }
    });
    let state = kero_storage::load(dir).unwrap().state;
    let block = |id: &str| {
        play_block(dir, state.profiles.iter().find(|p| p.id == id).unwrap()).map(|b| b.code)
    };
    assert_eq!(block(&vanilla), None);
    for id in [&fabric, &forge, &neo, &quilt] {
        assert_eq!(block(id), Some(PlayBlockCode::Loader));
    }
    assert_eq!(block(&imported), Some(PlayBlockCode::Imported));
    assert_eq!(block(&moved), Some(PlayBlockCode::ExternalFolder));

    // Y la sesión se niega antes de tocar la red o el disco.
    let u = universe(platform(), |_| {});
    let s = PlaySession::default();
    for id in [&fabric, &imported, &moved] {
        let e = s
            .start(dir, id, "Kero_01", config(&u, game_ok))
            .unwrap_err();
        assert_eq!(e.code, McErrorCode::NotPlayable);
    }
    assert_eq!(
        s.start(dir, "no-existe", "Kero_01", config(&u, game_ok))
            .unwrap_err()
            .code,
        McErrorCode::ProfileNotFound
    );
    assert_eq!(
        s.start(dir, &vanilla, "a b", config(&u, game_ok))
            .unwrap_err()
            .code,
        McErrorCode::InvalidPlayerName
    );
    assert!(u.mojang.calls().is_empty());
    assert!(!dir.join("minecraft").exists() && !dir.join("instances").exists());
    assert_eq!(s.status(), PlayStatus::Idle);
}

#[test]
fn install_launch_and_follow_the_game_until_it_closes() {
    let tmp = TempDir::new("ok");
    let dir = &tmp.0;
    let id = new_profile(dir, "Mi mundo", LoaderChoice::Vanilla);
    let before = fs::read(dir.join("state.json")).unwrap();
    let u = universe(platform(), |_| {});
    let s = PlaySession::default();

    let first = s.start(dir, &id, " Kero_01 ", config(&u, game_ok)).unwrap();
    assert!(matches!(first, PlayStatus::Preparing { .. }));
    // Mientras tanto no se puede empezar otra.
    if s.status().is_busy() {
        let e = s
            .start(dir, &id, "Kero_01", config(&u, game_ok))
            .unwrap_err();
        assert_eq!(e.code, McErrorCode::Busy);
    }
    match wait_end(&s) {
        PlayStatus::Exited {
            profile_id,
            exit,
            log_file,
        } => {
            assert_eq!(profile_id, id);
            assert!(exit.success);
            assert!(fs::read_to_string(log_file)
                .unwrap()
                .contains("juego abierto"));
        }
        other => panic!("{other:?}"),
    }
    assert!(
        dir.join("instances").join(&id).join("logs").is_dir(),
        "la partida va en instances/<id>"
    );
    assert_eq!(
        fs::read(dir.join("state.json")).unwrap(),
        before,
        "jugar no cambia state.json"
    );

    // Segunda vez: nada que descargar.
    let calls = u.mojang.calls().len();
    s.start(dir, &id, "Kero_01", config(&u, game_ok)).unwrap();
    assert!(matches!(wait_end(&s), PlayStatus::Exited { .. }));
    assert_eq!(u.mojang.calls().len(), calls);
}

#[test]
fn a_crash_or_a_broken_java_is_shown_with_its_last_lines() {
    let tmp = TempDir::new("crash");
    let dir = &tmp.0;
    let id = new_profile(dir, "Crash", LoaderChoice::Vanilla);
    let u = universe(platform(), |_| {});
    let s = PlaySession::default();

    s.start(dir, &id, "Kero_01", config(&u, game_crash))
        .unwrap();
    match wait_end(&s) {
        PlayStatus::Exited { exit, .. } => {
            assert!(!exit.success);
            assert_eq!(exit.code, Some(1));
            assert!(exit.last_lines.iter().any(|l| l.contains("Exception")));
        }
        other => panic!("{other:?}"),
    }

    // Java que no se puede iniciar (borrado o bloqueado): no arranca y se dice.
    s.start(dir, &id, "Kero_01", config(&u, java_missing))
        .unwrap();
    match wait_end(&s) {
        PlayStatus::Failed { error, .. } => assert_eq!(error.code, McErrorCode::LaunchFailed),
        other => panic!("{other:?}"),
    }
}

#[test]
fn network_errors_and_cancelling_end_cleanly() {
    let tmp = TempDir::new("net");
    let dir = &tmp.0;
    let id = new_profile(dir, "Red", LoaderChoice::Vanilla);
    let u = universe(platform(), |_| {});
    let s = PlaySession::default();

    *u.mojang.all_offline.lock().unwrap() = true;
    s.start(dir, &id, "Kero_01", config(&u, game_ok)).unwrap();
    match wait_end(&s) {
        PlayStatus::Failed { error, .. } => {
            assert_eq!(error.code, McErrorCode::Network);
            assert!(!error.recovery.is_empty());
        }
        other => panic!("{other:?}"),
    }
    *u.mojang.all_offline.lock().unwrap() = false;

    // Cancelar mientras prepara: el Mojang falso cancela tras la primera petición.
    let s2 = PlaySession::default();
    s2.start(dir, &id, "Kero_01", config(&u, game_ok)).unwrap();
    s2.cancel();
    let end = wait_end(&s2);
    // Puede haber terminado antes de ver la cancelación; si no, queda cancelado sin abrir nada.
    match end {
        PlayStatus::Cancelled { profile_id } => {
            assert_eq!(profile_id, id);
            assert!(
                !dir.join("instances").join(&id).exists(),
                "no se abrió el juego"
            );
        }
        PlayStatus::Exited { .. } => {}
        other => panic!("{other:?}"),
    }
    // Cancelar sin nada en marcha no hace nada.
    assert_eq!(PlaySession::default().cancel(), PlayStatus::Idle);
}

#[test]
fn the_saved_offline_name_is_offered() {
    let tmp = TempDir::new("name");
    let dir = &tmp.0;
    new_profile(dir, "Uno", LoaderChoice::Vanilla);
    assert_eq!(
        saved_offline_name(&kero_storage::load(dir).unwrap().state),
        None
    );
    edit_state(dir, |v| {
        v["settings"] = json!({"offline_name": " Steve ", "show_snapshots": false, "game_width": 854,
            "game_height": 480, "fullscreen": false, "language": "es-ES", "discord_rpc": false,
            "preferred_source": "modrinth", "debug_console": false, "last_news_seen": "",
            "prefer_latest_version": true, "origin": null});
    });
    assert_eq!(
        saved_offline_name(&kero_storage::load(dir).unwrap().state).as_deref(),
        Some("Steve")
    );
}
