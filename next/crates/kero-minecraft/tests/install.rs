//! Instalación y arranque con un «Mojang» falso en memoria: sin red y en carpetas temporales.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use kero_minecraft::install::LOCK_FILE;
use kero_minecraft::launch::OFFLINE_ACCESS_TOKEN;
use kero_minecraft::meta::JAVA_RUNTIMES_URL;
use kero_minecraft::platform::{Arch, Os};
use kero_minecraft::testing::{platform, universe, FakeMojang, COMPONENT, VERSION};
use kero_minecraft::{
    build_launch, install, validate_player_name, Cancel, GameProcess, LaunchOptions, LaunchSpec,
    Layout, McError, McErrorCode, Platform, Progress,
};
use serde_json::json;

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!("kero-mc-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(
    layout: &Layout,
    u: &FakeMojang,
    p: Platform,
    cancel: &Cancel,
) -> Result<kero_minecraft::Installed, McError> {
    let progress: Mutex<Vec<Progress>> = Mutex::new(Vec::new());
    let r = install(layout, VERSION, p, u, cancel, &|pr| {
        progress.lock().unwrap().push(pr.clone())
    });
    assert!(
        !progress.lock().unwrap().is_empty(),
        "siempre informa del avance"
    );
    r
}

/// Todos los archivos bajo `dir` (rutas relativas, ordenadas).
fn tree(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, d: &Path, out: &mut Vec<String>) {
        let Ok(rd) = fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if fs::symlink_metadata(&p)
                .map(|m| m.is_dir())
                .unwrap_or(false)
            {
                walk(base, &p, out);
            } else {
                out.push(
                    p.strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    let mut v = Vec::new();
    walk(dir, dir, &mut v);
    v.sort();
    v
}

fn no_leftovers(layout: &Layout) {
    let files = tree(layout.root());
    assert!(
        !files.iter().any(|f| f.ends_with(".kero-part")),
        "sin temporales: {files:?}"
    );
    assert!(
        !files.iter().any(|f| f == LOCK_FILE),
        "sin bloqueo: {files:?}"
    );
}

#[test]
fn fresh_install_then_repeat_without_any_download() {
    let tmp = TempDir::new("fresh");
    let layout = Layout::new(&tmp.0);
    let p = platform();
    let u = universe(p, |_| {});

    let first = run(&layout, &u.mojang, p, &Cancel::new()).unwrap();
    // cliente, a, natives, logging, 2 recursos (uno repetido), java, módulo = 8
    assert_eq!(first.downloaded_files, 8);
    assert_eq!(first.java_version, "21.0.99");
    assert!(first.java.is_file());
    assert!(layout.client_jar(VERSION).is_file());
    assert!(layout
        .libraries()
        .join("com/example/a/1.0/a-1.0.jar")
        .is_file());
    assert!(
        !layout
            .libraries()
            .join("com/example/b/1.0/b-1.0.jar")
            .exists(),
        "biblioteca de otro sistema"
    );
    assert!(!u.mojang.calls().contains(&u.lib_b_url));
    assert!(layout.natives(VERSION).is_dir());
    no_leftovers(&layout);

    // Repetir: todo está en disco y comprobado; ninguna petición, ni siquiera de metadatos.
    *u.mojang.all_offline.lock().unwrap() = true;
    let before = u.mojang.calls().len();
    let again = run(&layout, &u.mojang, p, &Cancel::new()).unwrap();
    assert_eq!(again.downloaded_files, 0);
    assert_eq!(again.requests, 0);
    assert_eq!(u.mojang.calls().len(), before);
}

#[test]
fn a_damaged_file_is_downloaded_again_alone() {
    let tmp = TempDir::new("damaged");
    let layout = Layout::new(&tmp.0);
    let p = platform();
    let u = universe(p, |_| {});
    let first = run(&layout, &u.mojang, p, &Cancel::new()).unwrap();

    let jar = layout.client_jar(VERSION);
    fs::write(&jar, b"jar roto").unwrap();
    let again = run(&layout, &u.mojang, p, &Cancel::new()).unwrap();
    assert_eq!(again.downloaded_files, 1);
    assert_eq!(fs::read(&jar).unwrap(), b"jar del cliente");
    assert!(again.requests < first.requests);
}

#[test]
fn a_network_error_keeps_good_files_and_leaves_nothing_half_written() {
    let tmp = TempDir::new("network");
    let layout = Layout::new(&tmp.0);
    let p = platform();
    let u = universe(p, |_| {});
    u.mojang.offline.lock().unwrap().insert(u.asset_url.clone());

    let e = run(&layout, &u.mojang, p, &Cancel::new()).unwrap_err();
    assert_eq!(e.code, McErrorCode::Network);
    assert!(!e.recovery.is_empty());
    no_leftovers(&layout);

    // Vuelve la red: solo se baja lo que faltaba.
    u.mojang.offline.lock().unwrap().clear();
    let again = run(&layout, &u.mojang, p, &Cancel::new()).unwrap();
    assert!(
        again.downloaded_files >= 1 && again.downloaded_files < 8,
        "{}",
        again.downloaded_files
    );
    no_leftovers(&layout);
}

#[test]
fn a_tampered_download_is_never_kept() {
    let tmp = TempDir::new("tampered");
    let layout = Layout::new(&tmp.0);
    let p = platform();
    let u = universe(p, |_| {});
    u.mojang
        .tampered
        .lock()
        .unwrap()
        .insert(u.lib_a_url.clone(), b"biblioteca x".to_vec());

    let e = run(&layout, &u.mojang, p, &Cancel::new()).unwrap_err();
    assert_eq!(e.code, McErrorCode::DownloadCorrupt);
    assert!(!layout
        .libraries()
        .join("com/example/a/1.0/a-1.0.jar")
        .exists());
    no_leftovers(&layout);

    // Un archivo más grande de lo publicado tampoco.
    u.mojang
        .tampered
        .lock()
        .unwrap()
        .insert(u.lib_a_url.clone(), vec![b'x'; 4096]);
    assert_eq!(
        run(&layout, &u.mojang, p, &Cancel::new()).unwrap_err().code,
        McErrorCode::DownloadCorrupt
    );
    no_leftovers(&layout);
}

#[test]
fn cancelling_is_safe_and_resumable() {
    let tmp = TempDir::new("cancel");
    let layout = Layout::new(&tmp.0);
    let p = platform();
    let u = universe(p, |_| {});
    let cancel = Cancel::new();
    // Cancela justo después de la primera petición (los metadatos de la versión).
    *u.mojang.cancel_after.lock().unwrap() = Some((1, cancel.clone()));

    let e = run(&layout, &u.mojang, p, &cancel).unwrap_err();
    assert_eq!(e.code, McErrorCode::Cancelled);
    no_leftovers(&layout);

    *u.mojang.cancel_after.lock().unwrap() = None;
    let again = run(&layout, &u.mojang, p, &Cancel::new()).unwrap();
    assert!(again.java.is_file());
    no_leftovers(&layout);
}

#[test]
fn missing_java_is_reported_before_downloading_the_game() {
    let tmp = TempDir::new("nojava");
    let layout = Layout::new(&tmp.0);
    // Linux ARM: Mojang no publica Java.
    let arm = Platform {
        os: Os::Linux,
        arch: Arch::Aarch64,
    };
    let u = universe(arm, |_| {});
    let e = run(&layout, &u.mojang, arm, &Cancel::new()).unwrap_err();
    assert_eq!(e.code, McErrorCode::JavaUnavailable);
    assert!(e.message.contains(COMPONENT));
    assert!(
        !u.mojang.calls().contains(&u.client_url),
        "no se baja el juego sin Java"
    );
    assert!(!layout.assets().join("objects").exists());

    // Sin red y sin Java descargado: se explica que falta Java.
    let tmp2 = TempDir::new("nojava-net");
    let layout2 = Layout::new(&tmp2.0);
    let p = platform();
    let u2 = universe(p, |_| {});
    u2.mojang
        .offline
        .lock()
        .unwrap()
        .insert(JAVA_RUNTIMES_URL.to_owned());
    let e = run(&layout2, &u2.mojang, p, &Cancel::new()).unwrap_err();
    assert_eq!(e.code, McErrorCode::Network);
    assert!(e.message.contains("Falta Java"), "{}", e.message);
}

#[test]
fn unsupported_or_unknown_versions_write_nothing() {
    let p = platform();
    let tmp = TempDir::new("old");
    let layout = Layout::new(&tmp.0);
    let u = universe(p, |v| {
        v.as_object_mut().unwrap().remove("arguments");
        v["minecraftArguments"] = json!("--username ${auth_player_name}");
    });
    let e = run(&layout, &u.mojang, p, &Cancel::new()).unwrap_err();
    assert_eq!(e.code, McErrorCode::UnsupportedVersion);
    assert!(!layout.version_json(VERSION).exists());

    let progress = |_: &Progress| {};
    let e = install(&layout, "9.9.9", p, &*u.mojang, &Cancel::new(), &progress).unwrap_err();
    assert_eq!(e.code, McErrorCode::VersionNotFound);
    let e = install(
        &layout,
        "26.4-rc-1",
        p,
        &*u.mojang,
        &Cancel::new(),
        &progress,
    )
    .unwrap_err();
    assert_eq!(
        e.code,
        McErrorCode::UnsupportedVersion,
        "las snapshots no se instalan aún"
    );
    let e = install(
        &layout,
        "../1.21.1",
        p,
        &*u.mojang,
        &Cancel::new(),
        &progress,
    )
    .unwrap_err();
    assert_eq!(e.code, McErrorCode::VersionNotFound);
    no_leftovers(&layout);
}

#[test]
fn foreign_hosts_and_paths_outside_the_folder_are_refused() {
    let p = platform();
    for (tag, tweak) in [
        (
            "host",
            Box::new(|v: &mut serde_json::Value| {
                v["libraries"][0]["downloads"]["artifact"]["url"] =
                    json!("https://evil.example/a.jar");
            }) as Box<dyn FnOnce(&mut serde_json::Value)>,
        ),
        (
            "http",
            Box::new(|v: &mut serde_json::Value| {
                v["libraries"][0]["downloads"]["artifact"]["url"] =
                    json!("http://libraries.minecraft.net/a.jar");
            }),
        ),
        (
            "path",
            Box::new(|v: &mut serde_json::Value| {
                v["libraries"][0]["downloads"]["artifact"]["path"] = json!("../../fuera.jar");
            }),
        ),
        (
            "log",
            Box::new(|v: &mut serde_json::Value| {
                v["logging"]["client"]["file"]["id"] = json!("../fuera.xml");
            }),
        ),
    ] {
        let tmp = TempDir::new(tag);
        let layout = Layout::new(&tmp.0);
        let u = universe(p, tweak);
        let e = run(&layout, &u.mojang, p, &Cancel::new()).unwrap_err();
        assert_eq!(e.code, McErrorCode::Rejected, "{tag}: {e:?}");
        assert!(!u.mojang.calls().iter().any(|c| c.contains("evil")));
        assert!(!tmp.0.join("fuera.jar").exists() && !tmp.0.join("minecraft/fuera.jar").exists());
        no_leftovers(&layout);
    }
}

#[test]
fn a_second_install_on_the_same_folder_is_refused() {
    let tmp = TempDir::new("lock");
    let layout = Layout::new(&tmp.0);
    let p = platform();
    let u = universe(p, |_| {});
    fs::create_dir_all(layout.root()).unwrap();
    fs::write(layout.root().join(LOCK_FILE), "otro").unwrap();
    let e = install(&layout, VERSION, p, &*u.mojang, &Cancel::new(), &|_| {}).unwrap_err();
    assert_eq!(e.code, McErrorCode::InstallLocked);
    assert_eq!(
        fs::read_to_string(layout.root().join(LOCK_FILE)).unwrap(),
        "otro",
        "el bloqueo ajeno no se borra"
    );
    assert!(u.mojang.calls().is_empty());
}

#[test]
fn offline_launch_line_uses_the_wpf_uuid_and_no_real_token() {
    let tmp = TempDir::new("args");
    let layout = Layout::new(&tmp.0);
    let p = platform();
    let u = universe(p, |_| {});
    let installed = run(&layout, &u.mojang, p, &Cancel::new()).unwrap();
    let game_dir = tmp.0.join("instances").join("perfil");
    let spec = build_launch(
        &layout,
        &installed,
        p,
        &LaunchOptions {
            player_name: " Steve_1 ".into(),
            memory_mb: Some(3072),
            game_dir: game_dir.clone(),
        },
    )
    .unwrap();

    let a = &spec.args;
    let after = |flag: &str| a[a.iter().position(|x| x == flag).unwrap() + 1].clone();
    assert_eq!(a[0], "-Xmx3072M");
    assert!(a.contains(&"-Desta=si".to_owned()));
    assert!(!a.contains(&"-Dotra=no".to_owned()));
    assert!(!a.contains(&"--demo".to_owned()), "nunca en modo demo");
    assert_eq!(after("--username"), "Steve_1");
    // Mismo algoritmo que el launcher WPF (probado en kero-core contra valores del WPF).
    assert_eq!(after("--uuid"), kero_core::offline_uuid("Steve_1"));
    assert_eq!(spec.uuid, kero_core::offline_uuid("Steve_1"));
    assert_eq!(after("--accessToken"), OFFLINE_ACCESS_TOKEN);
    assert_eq!(after("--userType"), "legacy");
    assert_eq!(after("--gameDir"), game_dir.to_string_lossy());
    assert_eq!(after("--version"), VERSION);
    assert_eq!(spec.cwd, game_dir);

    let cp = after("-cp");
    let sep = p.classpath_separator();
    let parts: Vec<&str> = cp.split(sep).collect();
    assert!(parts[0].ends_with("a-1.0.jar"));
    assert!(parts.iter().any(|x| x.ends_with("n-1.0-natives.jar")));
    assert!(!cp.contains("b-1.0.jar"));
    assert!(
        parts.last().unwrap().ends_with(&format!("{VERSION}.jar")),
        "el cliente va al final"
    );
    assert!(a
        .iter()
        .any(|x| x.starts_with("-Dlog4j.configurationFile=") && x.ends_with("client-1.12.xml")));
    let main = a
        .iter()
        .position(|x| x == "net.minecraft.client.main.Main")
        .unwrap();
    assert!(main < a.iter().position(|x| x == "--username").unwrap());
    assert!(
        !a.iter().any(|x| x.contains("${")),
        "sin variables sin sustituir: {a:?}"
    );

    // Memoria por defecto.
    let spec = build_launch(
        &layout,
        &installed,
        p,
        &LaunchOptions {
            player_name: "Alex".into(),
            memory_mb: None,
            game_dir,
        },
    )
    .unwrap();
    assert_eq!(spec.args[0], "-Xmx2048M");
}

#[test]
fn offline_names_follow_minecraft_rules() {
    assert_eq!(validate_player_name("  Kero_01 ").unwrap(), "Kero_01");
    for bad in [
        "",
        "ab",
        "nombre_demasiado_largo",
        "con espacio",
        "Ñandú",
        "a-b",
        "x@y",
    ] {
        assert_eq!(
            validate_player_name(bad).unwrap_err().code,
            McErrorCode::InvalidPlayerName,
            "{bad}"
        );
    }
}

fn shell(script: &str, cwd: &Path) -> LaunchSpec {
    let (program, args) = if cfg!(windows) {
        ("cmd.exe", vec!["/C".to_owned(), script.to_owned()])
    } else {
        ("/bin/sh", vec!["-c".to_owned(), script.to_owned()])
    };
    LaunchSpec {
        program: PathBuf::from(program),
        args,
        cwd: cwd.to_path_buf(),
        uuid: String::new(),
    }
}

#[test]
fn the_game_process_is_followed_until_it_closes() {
    let tmp = TempDir::new("proc");
    let ok = GameProcess::spawn(&shell("echo hola", &tmp.0))
        .unwrap()
        .wait();
    assert!(ok.success);
    assert_eq!(ok.code, Some(0));
    assert!(ok.last_lines.iter().any(|l| l.contains("hola")));
    let log = kero_minecraft::process::output_log(&tmp.0);
    assert!(fs::read_to_string(log).unwrap().contains("hola"));

    let crash = GameProcess::spawn(&shell("echo fallo grave 1>&2 && exit 3", &tmp.0))
        .unwrap()
        .wait();
    assert!(!crash.success);
    assert_eq!(crash.code, Some(3));
    assert!(crash.last_lines.iter().any(|l| l.contains("fallo grave")));

    let missing = LaunchSpec {
        program: tmp.0.join("no-existe-java"),
        args: vec![],
        cwd: tmp.0.clone(),
        uuid: String::new(),
    };
    match GameProcess::spawn(&missing) {
        Err(e) => assert_eq!(e.code, McErrorCode::LaunchFailed),
        Ok(_) => panic!("no debería arrancar"),
    }
}
