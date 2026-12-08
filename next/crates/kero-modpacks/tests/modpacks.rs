use std::collections::HashMap;
use std::io::Write;
use std::sync::Mutex;

use kero_addons::Api;
use kero_minecraft::testing::{sha1_hex, FakeMojang};
use kero_minecraft::{Cancel, McError, McErrorCode};
use kero_modpacks::*;
use serde_json::{json, Value};

#[derive(Default)]
struct FakeApi {
    get: Mutex<HashMap<String, Value>>,
    post: Mutex<HashMap<String, Value>>,
}
impl FakeApi {
    fn on(&self, url: &str, v: Value) {
        self.get.lock().unwrap().insert(url.into(), v);
    }
    fn on_post(&self, url: &str, v: Value) {
        self.post.lock().unwrap().insert(url.into(), v);
    }
}
impl Api for FakeApi {
    fn get(&self, url: &str) -> Result<Vec<u8>, McError> {
        let m = self.get.lock().unwrap();
        let k = m
            .keys()
            .filter(|k| url.starts_with(k.as_str()))
            .max_by_key(|k| k.len())
            .cloned();
        k.map(|k| m[&k].to_string().into_bytes())
            .ok_or_else(|| McError::new(McErrorCode::Network, format!("404 {url}")))
    }
    fn post_json(&self, url: &str, _b: &Value) -> Result<Vec<u8>, McError> {
        self.post
            .lock()
            .unwrap()
            .get(url)
            .map(|v| v.to_string().into_bytes())
            .ok_or_else(|| McError::new(McErrorCode::Network, "404"))
    }
}

fn tmp(n: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("kero-modpacks-{n}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (n, b) in files {
        w.start_file(*n, zip::write::FileOptions::default())
            .unwrap();
        w.write_all(b).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn run(
    api: &FakeApi,
    fake: &FakeMojang,
    dir: &std::path::Path,
    src: Source,
    pack: &str,
    ver: &str,
) -> Result<(String, String, Vec<Manual>), McError> {
    let req = InstallRequest {
        memory_mb: None,
        source: src,
        pack_id: pack.into(),
        version_id: ver.into(),
        title: "Mi Pack: Pro".into(),
        icon_url: None,
    };
    install(
        dir,
        &req,
        api,
        fake,
        &Cancel::new(),
        &Mutex::new(PackStatus::Idle),
    )
}

fn mrpack(files: Value) -> Vec<u8> {
    let idx = json!({"formatVersion": 1, "game": "minecraft", "name": "P", "versionId": "1",
        "dependencies": {"minecraft": "1.21.1", "fabric-loader": "0.16.5"}, "files": files});
    zip_of(&[
        ("modrinth.index.json", idx.to_string().as_bytes()),
        ("overrides/config/a.txt", b"cfg"),
        ("client-overrides/options.txt", b"opt"),
    ])
}

fn mr_setup(pack: Vec<u8>) -> (FakeApi, FakeMojang) {
    let api = FakeApi::default();
    let fake = FakeMojang::default();
    api.on(
        "https://api.modrinth.com/v2/version/V1",
        json!({"files": [{"primary": true,
        "url": "https://cdn.modrinth.com/data/P/p.mrpack", "hashes": {"sha1": sha1_hex(&pack)}}]}),
    );
    fake.put("https://cdn.modrinth.com/data/P/p.mrpack", pack);
    (api, fake)
}

#[test]
fn mrpack_installs_files_overrides_and_profile() {
    let m = b"sodium".to_vec();
    let pack = mrpack(json!([
        {"path": "mods/sodium.jar", "hashes": {"sha1": sha1_hex(&m)}, "downloads": ["https://cdn.modrinth.com/data/S/sodium.jar"]},
        {"path": "mods/server.jar", "env": {"client": "unsupported"}, "hashes": {"sha1": sha1_hex(b"x")}, "downloads": []},
        {"path": "mods/gh.jar", "hashes": {"sha1": sha1_hex(b"gh")}, "downloads": ["https://github.com/x/gh.jar"]}
    ]));
    let (api, fake) = mr_setup(pack);
    fake.put("https://cdn.modrinth.com/data/S/sodium.jar", m);
    let dir = tmp("mr");
    let (id, name, manual) = run(&api, &fake, &dir, Source::Modrinth, "P", "V1").unwrap();
    assert_eq!(name, "Mi Pack_ Pro");
    assert_eq!(id, name);
    let inst = dir.join("Instances").join(&name);
    assert!(inst.join("mods/sodium.jar").exists());
    assert!(!inst.join("mods/server.jar").exists());
    assert!(inst.join("config/a.txt").exists() && inst.join("options.txt").exists());
    assert_eq!(manual.len(), 1);
    assert_eq!(manual[0].name, "gh.jar");
    let store = kero_legacy::store::load_wpf(&dir).unwrap();
    let p = store
        .state
        .profiles
        .iter()
        .find(|p| p.name == name)
        .unwrap();
    assert_eq!(p.minecraft_version, "1.21.1");
    assert_eq!(p.loader_version.as_deref(), Some("0.16.5"));
    // Segundo: nombre con « (1) ».
    let (_, name2, _) = run(&api, &fake, &dir, Source::Modrinth, "P", "V1").unwrap();
    assert_eq!(name2, "Mi Pack_ Pro (1)");
    // Sin restos temporales.
    assert!(!std::fs::read_dir(dir.join("Instances"))
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with(".kero")));
}

#[test]
fn bad_hash_or_evil_path_leaves_nothing() {
    let pack = mrpack(
        json!([{"path": "mods/a.jar", "hashes": {"sha1": sha1_hex(b"a")}, "downloads": ["https://cdn.modrinth.com/data/A/a.jar"]}]),
    );
    let (api, fake) = mr_setup(pack);
    fake.put("https://cdn.modrinth.com/data/A/a.jar", b"otra".to_vec());
    let dir = tmp("bad");
    let e = run(&api, &fake, &dir, Source::Modrinth, "P", "V1").unwrap_err();
    assert_eq!(e.code, McErrorCode::DownloadCorrupt);
    assert_eq!(std::fs::read_dir(dir.join("Instances")).unwrap().count(), 0);

    let pack = mrpack(
        json!([{"path": "../../evil.jar", "hashes": {"sha1": sha1_hex(b"a")}, "downloads": []}]),
    );
    let (api, fake) = mr_setup(pack);
    let e = run(&api, &fake, &dir, Source::Modrinth, "P", "V1").unwrap_err();
    assert_eq!(e.code, McErrorCode::Rejected);
    assert_eq!(std::fs::read_dir(dir.join("Instances")).unwrap().count(), 0);
}

#[test]
fn curseforge_pack_with_blocked_file() {
    let m = b"jei".to_vec();
    let manifest = json!({"minecraft": {"version": "1.20.1", "modLoaders": [{"id": "forge-47.2.0", "primary": true}]},
        "name": "CF", "overrides": "overrides",
        "files": [{"projectID": 1, "fileID": 10, "required": true}, {"projectID": 2, "fileID": 20, "required": true},
                  {"projectID": 3, "fileID": 30, "required": true}]});
    let pack = zip_of(&[
        ("manifest.json", manifest.to_string().as_bytes()),
        ("overrides/config/x.toml", b"x"),
    ]);
    let api = FakeApi::default();
    let fake = FakeMojang::default();
    let cf = "https://api.curseforge.com/v1";
    api.on(
        &format!("{cf}/mods/9/files/99"),
        json!({"data": {"downloadUrl": "https://edge.forgecdn.net/files/99/cf.zip",
        "hashes": [{"algo": 1, "value": sha1_hex(&pack)}]}}),
    );
    fake.put("https://edge.forgecdn.net/files/99/cf.zip", pack);
    api.on_post(&format!("{cf}/mods/files"), json!({"data": [
        {"id": 10, "fileName": "jei.jar", "downloadUrl": "https://edge.forgecdn.net/files/10/jei.jar", "hashes": [{"algo": 1, "value": sha1_hex(&m)}]},
        {"id": 20, "fileName": "blocked.jar", "downloadUrl": null, "hashes": [{"algo": 1, "value": sha1_hex(b"b")}]},
        {"id": 30, "fileName": "tex.zip", "downloadUrl": "https://edge.forgecdn.net/files/30/tex.zip", "hashes": [{"algo": 1, "value": sha1_hex(b"t")}]}
    ]}));
    api.on_post(&format!("{cf}/mods"), json!({"data": [
        {"id": 1, "classId": 6}, {"id": 2, "classId": 6, "links": {"websiteUrl": "https://www.curseforge.com/minecraft/mc-mods/blocked"}},
        {"id": 3, "classId": 12}
    ]}));
    fake.put("https://edge.forgecdn.net/files/10/jei.jar", m);
    fake.put("https://edge.forgecdn.net/files/30/tex.zip", b"t".to_vec());
    let dir = tmp("cf");
    let (_, name, manual) = run(&api, &fake, &dir, Source::Curseforge, "9", "99").unwrap();
    let inst = dir.join("Instances").join(&name);
    assert!(inst.join("mods/jei.jar").exists() && inst.join("resourcepacks/tex.zip").exists());
    assert!(inst.join("config/x.toml").exists());
    assert_eq!(
        manual[0].url.as_deref(),
        Some("https://www.curseforge.com/minecraft/mc-mods/blocked/files/20")
    );
    let store = kero_legacy::store::load_wpf(&dir).unwrap();
    let p = store
        .state
        .profiles
        .iter()
        .find(|p| p.name == name)
        .unwrap();
    assert_eq!(p.loader_version.as_deref(), Some("47.2.0"));
}
