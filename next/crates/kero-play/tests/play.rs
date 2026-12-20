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
    create_profile, set_offline_name, GameInput, IconInput, LoaderChoice, ProfileInput, SaveOptions,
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
    let rev = stored(dir).revision;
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

/// Cambia `Data/perfiles.json` como lo haría otro programa.
fn edit_profiles(dir: &Path, f: impl FnOnce(&mut Value)) {
    let p = dir.join("Data").join("perfiles.json");
    let mut v: Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
    f(&mut v);
    fs::write(&p, kero_legacy::wpf::to_wpf_bytes(&v)).unwrap();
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

/// Nombre del jugador que recibió el «juego».
fn username(spec: &LaunchSpec) -> String {
    let i = spec.args.iter().position(|a| a == "--username").unwrap();
    spec.args[i + 1].clone()
}

/// Línea que Minecraft escribe al crear su ventana (como en un registro real, dentro del XML
/// de log4j).
const WINDOW: &str =
    "<log4j:Message><![CDATA[Backend library: LWJGL version 3.3.3+5]]></log4j:Message>";

fn wait_2s() -> &'static str {
    if cfg!(windows) {
        "ping -n 3 127.0.0.1 >nul"
    } else {
        "sleep 2"
    }
}

/// Mensaje con la marca, escapado para la orden del sistema.
fn window_line() -> String {
    if cfg!(windows) {
        WINDOW.replace('<', "^<").replace('>', "^>")
    } else {
        format!("'{WINDOW}'")
    }
}

/// «Java» que tarda unos 2 s y se cierra bien sin abrir la ventana (fallo de arranque).
fn game_no_window(spec: &LaunchSpec) -> Result<GameProcess, McError> {
    GameProcess::spawn(&shell(
        &format!("echo juego {} && {}", username(spec), wait_2s()),
        &spec.cwd,
    ))
}

/// Abre la ventana y se cierra al momento (el jugador sale enseguida): sí cuenta.
fn game_quick(spec: &LaunchSpec) -> Result<GameProcess, McError> {
    GameProcess::spawn(&shell(
        &format!("echo juego {} && echo {}", username(spec), window_line()),
        &spec.cwd,
    ))
}

/// Abre la ventana, sigue abierto unos 2 s y se cierra bien.
fn game_ok(spec: &LaunchSpec) -> Result<GameProcess, McError> {
    GameProcess::spawn(&shell(
        &format!(
            "echo juego {} && echo {} && {}",
            username(spec),
            window_line(),
            wait_2s()
        ),
        &spec.cwd,
    ))
}

/// Abre la ventana, juega unos 2 s y se cuelga (código 1).
fn game_crash_later(spec: &LaunchSpec) -> Result<GameProcess, McError> {
    GameProcess::spawn(&shell(
        &format!(
            "echo {} && {} && echo Exception in thread main 1>&2 && exit 1",
            window_line(),
            wait_2s()
        ),
        &spec.cwd,
    ))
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
        join: None,
        fetcher: u.mojang.clone(),
        platform: platform(),
        spawn,
    }
}

fn set_name(dir: &Path, name: &str) {
    let rev = stored(dir).revision;
    set_offline_name(dir, rev, name, &SaveOptions::default()).unwrap();
}

fn stored(dir: &Path) -> kero_storage::StoreFile {
    kero_legacy::store::load_wpf(dir).unwrap().state
}

fn seconds(dir: &Path, id: &str) -> u64 {
    stored(dir)
        .profiles
        .iter()
        .find(|p| p.id == id)
        .unwrap()
        .seconds_played
}

fn last_played(dir: &Path) -> Option<String> {
    stored(dir).last_played.map(|l| l.profile_id)
}

/// Juega y devuelve el estado final.
fn play(
    s: &PlaySession,
    dir: &Path,
    id: &str,
    u: &kero_minecraft::testing::Universe,
    spawn: kero_play::Spawner,
) -> PlayStatus {
    s.start(dir, id, None, config(u, spawn)).unwrap();
    wait_end(s)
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
fn only_vanilla_profiles_with_a_valid_folder_can_play() {
    let tmp = TempDir::new("rules");
    let dir = &tmp.0;
    let vanilla = new_profile(dir, "Vanilla", LoaderChoice::Vanilla);
    let fabric = new_profile(dir, "Fabric", LoaderChoice::Fabric);
    let forge = new_profile(dir, "Forge", LoaderChoice::Forge);
    let neo = new_profile(dir, "Neo", LoaderChoice::NeoForge);
    let quilt = new_profile(dir, "Quilt", LoaderChoice::Quilt);
    // Una carpeta en otra parte (absoluta) es válida, como en el WPF.
    let elsewhere = new_profile(dir, "En otra parte", LoaderChoice::Vanilla);
    let broken = new_profile(dir, "Rota", LoaderChoice::Vanilla);
    edit_profiles(dir, |v| {
        for p in v.as_array_mut().unwrap() {
            if p["Nombre"] == json!(elsewhere) {
                p["RutaCarpeta"] = json!(dir.join("otra").to_string_lossy());
            }
            if p["Nombre"] == json!(broken) {
                p["RutaCarpeta"] = json!("relativa");
            }
        }
    });
    let state = stored(dir);
    let block = |id: &str| {
        play_block(dir, state.profiles.iter().find(|p| p.id == id).unwrap()).map(|b| b.code)
    };
    assert_eq!(block(&vanilla), None);
    for id in [&fabric, &forge, &neo, &quilt] {
        assert_eq!(block(id), Some(PlayBlockCode::Loader));
    }
    assert_eq!(block(&elsewhere), None);
    assert_eq!(block(&broken), Some(PlayBlockCode::ExternalFolder));

    // Sin nombre offline guardado no se juega; con él, los bloqueos siguen.
    let u = universe(platform(), |_| {});
    let s = PlaySession::default();
    let e = s
        .start(dir, &vanilla, None, config(&u, game_ok))
        .unwrap_err();
    assert_eq!(e.code, McErrorCode::InvalidPlayerName);
    assert!(e.message.contains("Ajustes › Cuenta"));
    set_name(dir, "Kero_01");
    for id in [&fabric, &broken] {
        let e = s.start(dir, id, None, config(&u, game_ok)).unwrap_err();
        assert_eq!(e.code, McErrorCode::NotPlayable);
    }
    assert_eq!(
        s.start(dir, "no-existe", None, config(&u, game_ok))
            .unwrap_err()
            .code,
        McErrorCode::ProfileNotFound
    );
    assert!(u.mojang.calls().is_empty());
    assert!(!dir.join("Global").exists());
    assert_eq!(s.status(), PlayStatus::Idle);
}

#[test]
fn the_offline_name_is_remembered_and_keeps_the_wpf_identity() {
    let tmp = TempDir::new("name");
    let dir = &tmp.0;
    let id = new_profile(dir, "Uno", LoaderChoice::Vanilla);
    assert_eq!(saved_offline_name(&stored(dir)), None);

    // Nombres no válidos: no se guarda nada.
    let rev = stored(dir).revision;
    for bad in [
        "",
        "ab",
        "con espacio",
        "Ñandú",
        "a-b",
        "nombre_demasiado_largo",
    ] {
        let e = set_offline_name(dir, rev, bad, &SaveOptions::default()).unwrap_err();
        assert_eq!(
            e.fields[0].field,
            kero_profiles::Field::OfflineName,
            "{bad}"
        );
    }
    assert_eq!(stored(dir).revision, rev);

    set_name(dir, " Steve ");
    // «Reinicio»: otra lectura desde disco.
    let view = kero_view::library_view(dir).unwrap();
    assert_eq!(view.offline_name.as_deref(), Some("Steve"));
    assert_eq!(
        view.offline_uuid,
        Some(kero_core::offline_uuid_hyphenated("Steve"))
    );
    // Mismo nombre: no se escribe otra revisión.
    let rev = stored(dir).revision;
    let r = set_offline_name(dir, rev, "Steve", &SaveOptions::default()).unwrap();
    assert!(!r.written);

    let u = universe(platform(), |_| {});
    let s = PlaySession::default();
    match play(&s, dir, &id, &u, game_quick) {
        PlayStatus::Exited { exit, .. } => {
            assert!(exit.last_lines.iter().any(|l| l.contains("juego Steve")))
        }
        other => panic!("{other:?}"),
    }
    // Cambiar el nombre: la siguiente partida usa el nuevo.
    set_name(dir, "Alex_2");
    match play(&s, dir, &id, &u, game_quick) {
        PlayStatus::Exited { exit, .. } => {
            assert!(exit.last_lines.iter().any(|l| l.contains("juego Alex_2")))
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(saved_offline_name(&stored(dir)).as_deref(), Some("Alex_2"));
}

#[test]
fn last_played_and_time_follow_only_confirmed_starts() {
    let tmp = TempDir::new("stats");
    let dir = &tmp.0;
    let a = new_profile(dir, "Perfil A", LoaderChoice::Vanilla);
    let b = new_profile(dir, "Perfil B", LoaderChoice::Vanilla);
    set_name(dir, "Kero_01");
    let u = universe(platform(), |_| {});
    let s = PlaySession::default();

    // Nadie ha jugado: el orden es el guardado y no hay último jugado.
    let v = kero_view::library_view(dir).unwrap();
    assert_eq!(v.last_played_id, None);
    assert_eq!(v.profiles[0].id, a);

    // A arranca y se cierra bien: último jugado A, unos 2 s de juego.
    match play(&s, dir, &a, &u, game_ok) {
        PlayStatus::Exited {
            started,
            seconds_played,
            record_error,
            exit,
            ..
        } => {
            assert!(exit.success && started, "{exit:?}");
            assert!(seconds_played >= 1);
            assert_eq!(record_error, None);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(last_played(dir).as_deref(), Some(a.as_str()));
    let a_secs = seconds(dir, &a);
    assert!((1..=10).contains(&a_secs), "{a_secs}");
    assert_eq!(seconds(dir, &b), 0, "las descargas no cuentan");

    // B: Java sigue 2 s pero el juego no llega a abrir la ventana: fallo de arranque, aunque
    // dure más que la partida rápida de abajo. Nada cambia.
    match play(&s, dir, &b, &u, game_no_window) {
        PlayStatus::Exited {
            started,
            seconds_played,
            exit,
            ..
        } => assert!(!started && seconds_played == 0 && exit.success),
        other => panic!("{other:?}"),
    }
    // B con Java que no arranca: tampoco.
    assert!(matches!(
        play(&s, dir, &b, &u, java_missing),
        PlayStatus::Failed { .. }
    ));
    assert_eq!(last_played(dir).as_deref(), Some(a.as_str()));
    assert_eq!(seconds(dir, &b), 0);

    // B abre la ventana y se cierra enseguida: sí es una partida (último jugado B, ~0 s).
    match play(&s, dir, &b, &u, game_quick) {
        PlayStatus::Exited { started, .. } => assert!(started),
        other => panic!("{other:?}"),
    }
    assert_eq!(last_played(dir).as_deref(), Some(b.as_str()));
    assert!(seconds(dir, &b) <= 1);
    // A vuelve a ser el último jugado al abrirse otra vez.
    assert!(matches!(
        play(&s, dir, &a, &u, game_quick),
        PlayStatus::Exited { started: true, .. }
    ));
    assert_eq!(last_played(dir).as_deref(), Some(a.as_str()));

    // B arranca y se cuelga a mitad: cuenta como jugado y suma su tiempo.
    match play(&s, dir, &b, &u, game_crash_later) {
        PlayStatus::Exited { started, exit, .. } => assert!(started && !exit.success),
        other => panic!("{other:?}"),
    }
    assert_eq!(last_played(dir).as_deref(), Some(b.as_str()));
    assert!(seconds(dir, &b) >= 1);
    assert!(seconds(dir, &a) - a_secs <= 1, "A conserva su tiempo");

    // «Reinicio»: al leer de nuevo, B va primero y es el último jugado.
    let v = kero_view::library_view(dir).unwrap();
    assert_eq!(v.last_played_id.as_deref(), Some(b.as_str()));
    assert_eq!(v.profiles[0].id, b);
    assert_eq!(
        v.profiles
            .iter()
            .find(|p| p.id == a)
            .unwrap()
            .seconds_played,
        seconds(dir, &a)
    );
    // Cada guardado dejó la copia anterior, como el WPF.
    assert!(dir.join("Data").join("perfiles.json.bak").exists());
    assert!(dir.join("Data").join("config.json.bak").exists());
}

#[test]
fn time_is_not_saved_if_the_profile_disappears() {
    let tmp = TempDir::new("gone");
    let dir = &tmp.0;
    let a = new_profile(dir, "Perfil A", LoaderChoice::Vanilla);
    set_name(dir, "Kero_01");
    let u = universe(platform(), |_| {});
    let s = PlaySession::default();
    s.start(dir, &a, None, config(&u, game_ok)).unwrap();
    // Mientras se juega, otro programa quita el perfil de perfiles.json.
    let t = Instant::now();
    while !matches!(s.status(), PlayStatus::Running { started: true, .. }) {
        assert!(t.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(20));
    }
    edit_profiles(dir, |v| v.as_array_mut().unwrap().clear());
    match wait_end(&s) {
        PlayStatus::Exited {
            started,
            record_error,
            ..
        } => {
            assert!(started);
            assert_eq!(record_error, None);
        }
        other => panic!("{other:?}"),
    }
    assert!(stored(dir).profiles.is_empty());
}

#[test]
fn close_minecraft_from_the_launcher() {
    let tmp = TempDir::new("stop");
    let dir = &tmp.0;
    let a = new_profile(dir, "Perfil A", LoaderChoice::Vanilla);
    set_name(dir, "Kero_01");
    let u = universe(platform(), |_| {});
    let s = PlaySession::default();
    // Sin partida, «Cerrar» no hace nada.
    assert!(matches!(s.stop(), PlayStatus::Idle));
    s.start(dir, &a, None, config(&u, game_ok)).unwrap();
    let t = Instant::now();
    while !matches!(s.status(), PlayStatus::Running { started: true, .. }) {
        assert!(t.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(matches!(s.stop(), PlayStatus::Running { .. }));
    match wait_end(&s) {
        PlayStatus::Exited { started, stopped, exit, .. } => {
            assert!(started && stopped && !exit.success);
        }
        other => panic!("{other:?}"),
    }
    // Cuenta como partida jugada, como si se cerrara desde el juego.
    assert_eq!(last_played(dir).as_deref(), Some(a.as_str()));
    // La siguiente partida empieza limpia.
    match play(&s, dir, &a, &u, game_quick) {
        PlayStatus::Exited { stopped, .. } => assert!(!stopped),
        other => panic!("{other:?}"),
    }
}

#[test]
fn install_once_and_repeat_without_downloads() {
    let tmp = TempDir::new("ok");
    let dir = &tmp.0;
    let id = new_profile(dir, "Mi mundo", LoaderChoice::Vanilla);
    set_name(dir, "Kero_01");
    let u = universe(platform(), |_| {});
    let s = PlaySession::default();

    let first = s.start(dir, &id, None, config(&u, game_quick)).unwrap();
    assert!(matches!(first, PlayStatus::Preparing { .. }));
    if s.status().is_busy() {
        let e = s.start(dir, &id, None, config(&u, game_quick)).unwrap_err();
        assert_eq!(e.code, McErrorCode::Busy);
    }
    match wait_end(&s) {
        PlayStatus::Exited {
            profile_id,
            exit,
            log_file,
            ..
        } => {
            assert_eq!(profile_id, id);
            assert!(exit.success);
            assert!(fs::read_to_string(log_file)
                .unwrap()
                .contains("juego Kero_01"));
        }
        other => panic!("{other:?}"),
    }
    assert!(dir.join("Instances").join(&id).join("logs").is_dir());
    // Minecraft compartido en Global, como el WPF.
    assert!(dir.join("Global").join("versions").join(VERSION).is_dir());
    let calls = u.mojang.calls().len();
    assert!(matches!(
        play(&s, dir, &id, &u, game_quick),
        PlayStatus::Exited { .. }
    ));
    assert_eq!(u.mojang.calls().len(), calls);
}

#[test]
fn a_crash_at_start_or_a_broken_java_is_shown() {
    let tmp = TempDir::new("crash");
    let dir = &tmp.0;
    let id = new_profile(dir, "Crash", LoaderChoice::Vanilla);
    set_name(dir, "Kero_01");
    let u = universe(platform(), |_| {});
    let s = PlaySession::default();
    match play(&s, dir, &id, &u, game_crash) {
        PlayStatus::Exited { exit, started, .. } => {
            assert!(!exit.success && !started);
            assert_eq!(exit.code, Some(1));
            assert!(exit.last_lines.iter().any(|l| l.contains("Exception")));
        }
        other => panic!("{other:?}"),
    }
    match play(&s, dir, &id, &u, java_missing) {
        PlayStatus::Failed { error, .. } => assert_eq!(error.code, McErrorCode::LaunchFailed),
        other => panic!("{other:?}"),
    }
    assert_eq!(last_played(dir), None);
}

#[test]
fn network_errors_and_cancelling_end_cleanly() {
    let tmp = TempDir::new("net");
    let dir = &tmp.0;
    let id = new_profile(dir, "Red", LoaderChoice::Vanilla);
    set_name(dir, "Kero_01");
    let u = universe(platform(), |_| {});

    *u.mojang.all_offline.lock().unwrap() = true;
    match play(&PlaySession::default(), dir, &id, &u, game_ok) {
        PlayStatus::Failed { error, .. } => {
            assert_eq!(error.code, McErrorCode::Network);
            assert!(!error.recovery.is_empty());
        }
        other => panic!("{other:?}"),
    }
    *u.mojang.all_offline.lock().unwrap() = false;

    let s2 = PlaySession::default();
    s2.start(dir, &id, None, config(&u, game_quick)).unwrap();
    s2.cancel();
    match wait_end(&s2) {
        PlayStatus::Cancelled { profile_id } => {
            assert_eq!(profile_id, id);
            assert!(!dir.join("Instances").join(&id).join("logs").exists());
        }
        PlayStatus::Exited { .. } => {}
        other => panic!("{other:?}"),
    }
    assert_eq!(PlaySession::default().cancel(), PlayStatus::Idle);
    assert_eq!(last_played(dir), None);
}

#[test]
fn join_args_for_new_and_old_versions() {
    let a = kero_play::join_args("127.0.0.1:51234").unwrap();
    assert_eq!(a, ["--quickPlayMultiplayer", "127.0.0.1:51234", "--server", "127.0.0.1", "--port", "51234"]);
    assert!(kero_play::join_args("127.0.0.1").is_none());
    assert!(kero_play::join_args("127.0.0.1:0").is_none());
    assert!(kero_play::join_args("x y:25565").is_none());
    assert!(kero_play::join_args("--evil:25565").is_none());
}

#[test]
fn without_the_skin_server_it_plays_and_says_so() {
    let tmp = TempDir::new("skins");
    let dir = &tmp.0;
    let id = new_profile(dir, "Skins", LoaderChoice::Vanilla);
    let u = universe(platform(), |_| {});
    let account = |skins_api, token: &str| {
        Some(kero_minecraft::OnlineAccount {
            name: "Kero_01".into(),
            uuid: "0123456789abcdef0123456789abcdef".into(),
            access_token: token.into(),
            user_type: "mojang".into(),
            xuid: None,
            skins_api,
        })
    };
    let tecni = || Some("https://kfxffvjakkcjbwkpvxtr.supabase.co/x".to_owned());
    // El Mojang falso no tiene authlib-injector: falla la preparación, no la partida. Sin pase de
    // TecniStudio también se juega, y se avisa.
    for (api, token, fails, no_pass) in [
        (tecni(), "tok", true, false),
        (None, "tok", false, false),
        (tecni(), kero_minecraft::NO_GAME_PASS, true, true),
    ] {
        let s = PlaySession::default();
        s.start(dir, &id, account(api, token), config(&u, game_ok)).unwrap();
        let t = Instant::now();
        let (error, missing) = loop {
            if let PlayStatus::Running { skins_error, no_pass, .. } = s.status() {
                break (skins_error, no_pass);
            }
            assert!(t.elapsed() < Duration::from_secs(30), "{:?}", s.status());
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(error.is_some(), fails);
        assert_eq!(missing, no_pass);
        assert!(matches!(wait_end(&s), PlayStatus::Exited { started: true, .. }));
    }
}

#[test]
fn an_internal_panic_does_not_leave_it_preparing_forever() {
    fn broken(_: &LaunchSpec) -> Result<GameProcess, McError> {
        panic!("fallo a propósito")
    }
    let tmp = TempDir::new("panic");
    let dir = &tmp.0;
    let id = new_profile(dir, "Panico", LoaderChoice::Vanilla);
    set_name(dir, "Kero_01");
    let u = universe(platform(), |_| {});
    let s = PlaySession::default();
    match play(&s, dir, &id, &u, broken) {
        PlayStatus::Failed { profile_id, .. } => assert_eq!(profile_id, id),
        other => panic!("{other:?}"),
    }
    // Se puede volver a jugar.
    assert!(matches!(play(&s, dir, &id, &u, game_quick), PlayStatus::Exited { .. }));
}
