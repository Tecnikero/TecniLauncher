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
