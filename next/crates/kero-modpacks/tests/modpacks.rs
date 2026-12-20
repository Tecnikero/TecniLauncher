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
    /// Respuesta de Modrinth al buscar por hash los archivos bloqueados de CurseForge.
    modrinth: Option<Value>,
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
    fn rescue_api(&self) -> Option<Box<dyn Api>> {
        let mr = FakeApi::default();
        mr.on_post(
            "https://api.modrinth.com/v2/version_files",
            self.modrinth.clone()?,
        );
        Some(Box::new(mr))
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
        game_options: [("guiScale".to_owned(), "3".to_owned())].into(),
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
        {"path": "mods/gh.jar", "hashes": {"sha1": sha1_hex(b"gh")}, "downloads": ["https://github.com/x/gh.jar"]},
        {"path": "mods/otro.jar", "hashes": {"sha1": sha1_hex(b"o")}, "downloads": ["https://otro.example/otro.jar"]}
    ]));
    let (api, fake) = mr_setup(pack);
    fake.put("https://cdn.modrinth.com/data/S/sodium.jar", m);
    fake.put("https://github.com/x/gh.jar", b"gh".to_vec());
    let dir = tmp("mr");
    let (id, name, manual) = run(&api, &fake, &dir, Source::Modrinth, "P", "V1").unwrap();
    assert_eq!(name, "Mi Pack_ Pro");
    assert_eq!(id, name);
    let inst = dir.join("Instances").join(&name);
    assert!(inst.join("mods/sodium.jar").exists());
    assert!(!inst.join("mods/server.jar").exists());
    assert!(inst.join("config/a.txt").exists());
    let options = std::fs::read(inst.join("options.txt")).unwrap();
    assert_eq!(options, b"opt", "las opciones del modpack mandan sobre las de Ajustes");
    assert_eq!(manual.len(), 1);
    assert!(inst.join("mods/gh.jar").exists(), "GitHub sí se baja");
    let origin = kero_modpacks::origin(&inst).expect("queda anotado de qué modpack es");
    assert_eq!((origin.source, origin.pack_id.as_str(), origin.version_id.as_str()), (Source::Modrinth, "P", "V1"));
    assert!(origin.files.contains(&"mods/sodium.jar".to_owned()), "{:?}", origin.files);
    assert_eq!(manual[0].name, "otro.jar");
    assert_eq!(manual[0].url.as_deref(), Some("https://otro.example/otro.jar"));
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
fn pack_without_options_gets_the_default_ones() {
    let idx = json!({"formatVersion": 1, "game": "minecraft", "name": "P", "versionId": "1",
        "dependencies": {"minecraft": "1.21.1", "fabric-loader": "0.16.5"}, "files": []});
    let pack = zip_of(&[("modrinth.index.json", idx.to_string().as_bytes())]);
    let (api, fake) = mr_setup(pack);
    let dir = tmp("options");
    let (_, name, _) = run(&api, &fake, &dir, Source::Modrinth, "P", "V1").unwrap();
    let options = std::fs::read_to_string(dir.join("Instances").join(&name).join("options.txt"));
    assert!(options.unwrap().contains("\nguiScale:3\n"));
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
    assert!(!inst.join("options.txt").exists(), "1.20.1: solo desde la 1.21");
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

    // El mismo archivo bloqueado está en Modrinth: se baja de allí y no queda nada a mano.
    let h = sha1_hex(b"b");
    let url = "https://cdn.modrinth.com/data/B/blocked.jar";
    let api = FakeApi {
        modrinth: Some(json!({ &h: {"files": [{"hashes": {"sha1": &h}, "url": url}]} })),
        ..api
    };
    fake.put(url, b"b".to_vec());
    let (_, name, manual) = run(&api, &fake, &dir, Source::Curseforge, "9", "99").unwrap();
    assert!(manual.is_empty());
    let inst = dir.join("Instances").join(&name);
    assert_eq!(std::fs::read(inst.join("mods/blocked.jar")).unwrap(), b"b");
}

/// Modpack de verdad en una carpeta temporal. `KERO_TEST_PACK` es `sitio:id` (`modrinth:…` o
/// `curseforge:…`, que necesita compilar con la clave). Se borra al terminar bien.
#[test]
#[ignore = "usa internet y baja un modpack entero"]
fn real_pack() {
    let which = std::env::var("KERO_TEST_PACK").expect("KERO_TEST_PACK");
    let (site, id) = which.split_once(':').unwrap();
    let (src, api): (Source, Box<dyn Api>) = match site {
        "modrinth" => (Source::Modrinth, Box::new(kero_addons::ModrinthHttp::new())),
        _ => (
            Source::Curseforge,
            Box::new(
                kero_addons::curseforge::CurseHttp::new(kero_addons::curseforge::API_KEY).unwrap(),
            ),
        ),
    };
    let v = versions(api.as_ref(), src, id).unwrap().remove(0);
    let dir = tmp(&format!("real-{site}"));
    let req = InstallRequest {
        memory_mb: None,
        game_options: [("guiScale".to_owned(), "3".to_owned())].into(),
        source: src,
        pack_id: id.into(),
        version_id: v.id.clone(),
        title: "Real".into(),
        icon_url: None,
    };
    let (_, name, manual) = install(
        &dir,
        &req,
        api.as_ref(),
        &kero_minecraft::HttpFetcher::new(),
        &Cancel::new(),
        &Mutex::new(PackStatus::Idle),
    )
    .unwrap();
    let mods = std::fs::read_dir(dir.join("Instances").join(&name).join("mods"))
        .unwrap()
        .count();
    println!("{which} {v:?}: {mods} mods, {} a mano: {manual:?}", manual.len());
    assert!(mods > 0);
    // Lo que falta queda anotado en el perfil, con su hash y una página de CurseForge.
    let pending = kero_modpacks::manual::pending(&dir.join("Instances").join(&name));
    assert_eq!(pending.len(), manual.len());
    for m in &pending {
        assert_eq!(m.sha1.len(), 40);
        assert!(m.url.as_deref().map_or(true, kero_modpacks::manual::page_ok), "{:?}", m.url);
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// Descripción y galería de verdad: Fabulously Optimized (Modrinth) y RLCraft (CurseForge, necesita
/// compilar con la clave).
#[test]
#[ignore = "usa internet"]
fn real_details() {
    use kero_modpacks::describe::{details, Block};
    let mr = kero_addons::ModrinthHttp::new();
    let cf = kero_addons::curseforge::CurseHttp::new(kero_addons::curseforge::API_KEY);
    let mut cases: Vec<(Source, &dyn Api, &str)> = vec![(Source::Modrinth, &mr, "1KVo5zza")];
    if let Some(cf) = cf.as_ref() {
        cases.push((Source::Curseforge, cf, "285109"));
    }
    for (src, api, id) in cases {
        let d = details(api, src, id).unwrap();
        let images = d.body.iter().filter(|b| matches!(b, Block::Image { .. })).count();
        println!("{src:?} {id}: {} bloques, {images} imágenes, galería {}", d.body.len(), d.gallery.len());
        println!("  {:?}", d.body.iter().take(4).collect::<Vec<_>>());
        assert!(d.body.len() > 3);
    }
}
