use std::io::Write;

use kero_client::*;
use kero_minecraft::testing::FakeMojang;
use kero_minecraft::{Cancel, McErrorCode};
use sha2::{Digest, Sha256};

const ZIP_URL: &str = "https://pub-1f134b235eba49c2a2a60d16a2f41550.r2.dev/test.zip";

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("kero-client-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn make_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (n, b) in files {
        w.start_file(*n, zip::write::FileOptions::default())
            .unwrap();
        w.write_all(b).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn sha(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

fn client(version: &str, sha256: &str) -> Client {
    parse_list(
        format!(
            r#"[{{"Id":"tecnipvp","Name":"KeroPvP","Version":"{version}","Loader":"Fabric",
            "MinecraftVersion":"1.21.1","LoaderVersion":"0.16.0","ModpackUrl":"{ZIP_URL}","Sha256":"{sha256}"}}]"#
        )
        .as_bytes(),
    )
    .unwrap()
    .remove(0)
}

#[test]
fn list_drops_bad_ids_and_reads_fields() {
    let l = parse_list(
        br#"[{"Id":"ok-1","Name":"A","Version":"v1","Loader":"Fabric","MinecraftVersion":"1.21"},
            {"Id":"../x","Name":"B","Version":"v1","Loader":"Fabric","MinecraftVersion":"1.21"},
            null,
            {"Id":"ev","Name":"E","Version":"v1","Loader":"Fabric","MinecraftVersion":"1.21","Categoria":"Eventos","Permitidos":["Kero"]}]"#,
    )
    .unwrap();
    assert_eq!(l.len(), 2);
    assert!(!l[0].is_event());
    assert!(l[1].is_event());
}

#[test]
fn restricted_clients_need_a_verified_allowed_nick() {
    let mut c = client("v1", "");
    assert!(c.visible_to("", false));
    c.permitidos = Some(vec!["Kero".into()]);
    assert!(c.visible_to("kero", true));
    assert!(!c.visible_to("kero", false));
    assert!(!c.visible_to("otro", true));
    c.permitir_offline = true;
    assert!(c.visible_to("KERO", false));
}

#[test]
fn installs_updates_and_skips_when_current() {
    let dir = tmp("install");
    let fake = FakeMojang::default();
    let z1 = make_zip(&[("a.jar", b"uno"), ("config/x.txt", b"cfg")]);
    fake.put(ZIP_URL, z1.clone());
    let c = client("v1", &sha(&z1));
    assert!(ensure_installed(&dir, &c, &fake, &Cancel::new(), &|_| {}).unwrap());
    let mods = dir.join("Instances/tecnipvp/mods");
    assert_eq!(std::fs::read(mods.join("a.jar")).unwrap(), b"uno");
    assert_eq!(installed_version(&dir, "tecnipvp"), "v1");
    // Misma versión: no descarga.
    let calls = fake.calls().len();
    assert!(!ensure_installed(&dir, &c, &fake, &Cancel::new(), &|_| {}).unwrap());
    assert_eq!(fake.calls().len(), calls);
    // Nueva versión: sustituye mods entera.
    let z2 = make_zip(&[("b.jar", b"dos")]);
    fake.put(ZIP_URL, z2.clone());
    assert!(ensure_installed(
        &dir,
        &client("v2", &sha(&z2)),
        &fake,
        &Cancel::new(),
        &|_| {}
    )
    .unwrap());
    assert!(!mods.join("a.jar").exists());
    assert!(mods.join("b.jar").exists());
    assert_eq!(installed_version(&dir, "tecnipvp"), "v2");
}

#[test]
fn wrong_hash_or_missing_hash_keeps_old_mods() {
    let dir = tmp("hash");
    let fake = FakeMojang::default();
    let z = make_zip(&[("a.jar", b"uno")]);
    fake.put(ZIP_URL, z.clone());
    ensure_installed(
        &dir,
        &client("v1", &sha(&z)),
        &fake,
        &Cancel::new(),
        &|_| {},
    )
    .unwrap();
    let e = ensure_installed(
        &dir,
        &client("v2", &"0".repeat(64)),
        &fake,
        &Cancel::new(),
        &|_| {},
    )
    .unwrap_err();
    assert_eq!(e.code, McErrorCode::DownloadCorrupt);
    let e = ensure_installed(&dir, &client("v2", ""), &fake, &Cancel::new(), &|_| {}).unwrap_err();
    assert_eq!(e.code, McErrorCode::Rejected);
    assert!(dir.join("Instances/tecnipvp/mods/a.jar").exists());
    assert_eq!(installed_version(&dir, "tecnipvp"), "v1");
    assert!(!dir.join("Instances/tecnipvp/mods.new").exists());
}

#[test]
fn other_hosts_are_rejected() {
    let dir = tmp("host");
    let mut c = client("v1", &"a".repeat(64));
    c.modpack_url = "https://evil.example/x.zip".into();
    let e =
        ensure_installed(&dir, &c, &FakeMojang::default(), &Cancel::new(), &|_| {}).unwrap_err();
    assert_eq!(e.code, McErrorCode::Rejected);
}

#[test]
fn ram_is_saved_per_client() {
    let dir = tmp("ram");
    save_ram(&dir, "tecnipvp", 40.0).unwrap();
    assert_eq!(load_ram(&dir).get("tecnipvp"), Some(&16.0));
}

fn with_files(version: &str, files: &[(&str, &str, &[u8])]) -> Client {
    let mut c = client(version, "");
    c.archivos = files
        .iter()
        .map(|(n, url, b)| ModFile { nombre: (*n).into(), url: (*url).into(), sha256: sha(b), tamano: b.len() as u64 })
        .collect();
    c
}

const SODIUM: &str = "https://cdn.modrinth.com/data/AANobbMI/versions/x/sodium.jar";
const KERO1: &str = "https://pub-1f134b235eba49c2a2a60d16a2f41550.r2.dev/keropvp-1.jar";
const KERO2: &str = "https://pub-1f134b235eba49c2a2a60d16a2f41550.r2.dev/keropvp-2.jar";

#[test]
fn loose_files_only_download_what_changed() {
    let dir = tmp("files");
    let fake = FakeMojang::default();
    fake.put(SODIUM, b"sodium".to_vec());
    fake.put(KERO1, b"uno".to_vec());
    fake.put(KERO2, b"dos".to_vec());
    let go = |c: &Client| ensure_installed(&dir, c, &fake, &Cancel::new(), &|_| {});
    let last = std::sync::Mutex::new((0, 0, 0));
    let v1 = with_files("v1", &[("sodium.jar", SODIUM, b"sodium"), ("keropvp-1.jar", KERO1, b"uno")]);
    assert!(ensure_installed(&dir, &v1, &fake, &Cancel::new(), &|p| {
        *last.lock().unwrap() = (p.files_done, p.files_total, p.bytes_done)
    })
    .unwrap());
    assert_eq!(*last.lock().unwrap(), (2, 2, 9));
    let mods = dir.join("Instances/tecnipvp/mods");
    assert_eq!(std::fs::read(mods.join("sodium.jar")).unwrap(), b"sodium");
    assert!(!go(&v1).unwrap(), "misma versión: nada");
    // Solo cambia KeroPvP: Sodium no se vuelve a bajar y el jar viejo desaparece.
    let v2 = with_files("v2", &[("sodium.jar", SODIUM, b"sodium"), ("keropvp-2.jar", KERO2, b"dos")]);
    assert!(go(&v2).unwrap());
    assert_eq!(fake.calls().iter().filter(|u| u.as_str() == SODIUM).count(), 1);
    assert!(mods.join("sodium.jar").exists() && mods.join("keropvp-2.jar").exists());
    assert!(!mods.join("keropvp-1.jar").exists());
    assert_eq!(installed_version(&dir, "tecnipvp"), "v2");
    // Un mod que no coincide: se queda todo como estaba.
    let e = go(&with_files("v3", &[("sodium.jar", SODIUM, b"otro")])).unwrap_err();
    assert_eq!(e.code, McErrorCode::DownloadCorrupt);
    assert!(mods.join("keropvp-2.jar").exists());
    assert!(!dir.join("Instances/tecnipvp/mods.new").exists());
    assert_eq!(installed_version(&dir, "tecnipvp"), "v2");
}

#[test]
fn loose_files_with_bad_names_or_hosts_are_rejected() {
    let dir = tmp("files-bad");
    let fake = FakeMojang::default();
    let code = |c: &Client| ensure_installed(&dir, c, &fake, &Cancel::new(), &|_| {}).unwrap_err().code;
    for n in ["../x.jar", "a/b.jar", "a\\b.jar", "C:x.jar", ".x.jar", "x.exe", ""] {
        assert_eq!(code(&with_files("v1", &[(n, SODIUM, b"x")])), McErrorCode::Rejected, "{n}");
    }
    assert_eq!(code(&with_files("v1", &[("a.jar", SODIUM, b"x"), ("A.jar", KERO1, b"x")])), McErrorCode::Rejected);
    assert_eq!(code(&with_files("v1", &[("a.jar", "https://evil.example/a.jar", b"x")])), McErrorCode::Rejected);
    let mut no_hash = with_files("v1", &[("a.jar", SODIUM, b"x")]);
    no_hash.archivos[0].sha256.clear();
    assert_eq!(code(&no_hash), McErrorCode::Rejected);
    assert!(fake.calls().is_empty(), "no se descargó nada");
}

#[test]
fn the_old_zip_with_the_same_version_is_replaced_by_the_list() {
    let dir = tmp("zip-then-files");
    let fake = FakeMojang::default();
    let z = make_zip(&[("keropvp-1.jar", b"uno"), ("sodium.jar", b"sodium")]);
    fake.put(ZIP_URL, z.clone());
    fake.put(KERO2, b"dos".to_vec());
    let go = |c: &Client| ensure_installed(&dir, c, &fake, &Cancel::new(), &|_| {}).unwrap();
    // Un launcher viejo ignora la lista: instala el zip con el número de versión nuevo.
    go(&client("v2", &sha(&z)));
    let v2 = with_files("v2", &[("sodium.jar", SODIUM, b"sodium"), ("keropvp-2.jar", KERO2, b"dos")]);
    assert!(go(&v2));
    let mods = dir.join("Instances/tecnipvp/mods");
    assert!(mods.join("keropvp-2.jar").exists() && !mods.join("keropvp-1.jar").exists());
    assert!(!fake.calls().iter().any(|u| u == SODIUM), "lo que ya estaba no se baja");
    assert!(!go(&v2));
}
