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
        version_name: "1.0".into(),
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
        version_name: v.name.clone(),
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

// --- Cambiar de versión -------------------------------------------------------------------------

/// Modpack de Modrinth con dos versiones: V1 (sodium + viejo) y V2 (sodium + nuevo, otro loader).
fn two_versions() -> (FakeApi, FakeMojang) {
    let idx = |mc: &str, fabric: &str, files: Value| {
        json!({"formatVersion": 1, "game": "minecraft", "name": "P", "versionId": "1",
            "dependencies": {"minecraft": mc, "fabric-loader": fabric}, "files": files})
    };
    let file = |path: &str, body: &[u8]| {
        json!({"path": path, "hashes": {"sha1": sha1_hex(body)},
            "downloads": [format!("https://cdn.modrinth.com/data/X/{}", path.replace('/', "_"))]})
    };
    let v1 = zip_of(&[
        (
            "modrinth.index.json",
            idx("1.21.1", "0.16.5", json!([file("mods/sodium.jar", b"sodium"), file("mods/viejo.jar", b"viejo"), file("mods/tocado.jar", b"tocado")]))
                .to_string()
                .as_bytes(),
        ),
        ("overrides/config/a.txt", b"cfg1"),
        ("overrides/options.txt", b"opt1"),
    ]);
    let v2 = zip_of(&[
        (
            "modrinth.index.json",
            idx("1.21.4", "0.16.9", json!([file("mods/sodium.jar", b"sodium"), file("mods/nuevo.jar", b"nuevo")]))
                .to_string()
                .as_bytes(),
        ),
        ("overrides/config/a.txt", b"cfg2"),
        ("overrides/options.txt", b"opt2"),
        ("overrides/saves/Demo/level.dat", b"pack"),
    ]);
    let api = FakeApi::default();
    let fake = FakeMojang::default();
    for (v, pack) in [("V1", v1), ("V2", v2)] {
        let url = format!("https://cdn.modrinth.com/data/P/{v}.mrpack");
        api.on(
            &format!("https://api.modrinth.com/v2/version/{v}"),
            json!({"files": [{"primary": true, "url": &url, "hashes": {"sha1": sha1_hex(&pack)}}]}),
        );
        fake.put(&url, pack);
    }
    for (p, b) in [
        ("mods_sodium.jar", &b"sodium"[..]),
        ("mods_viejo.jar", b"viejo"),
        ("mods_tocado.jar", b"tocado"),
        ("mods_nuevo.jar", b"nuevo"),
    ] {
        fake.put(&format!("https://cdn.modrinth.com/data/X/{p}"), b.to_vec());
    }
    (api, fake)
}

fn upd(api: &FakeApi, fake: &FakeMojang, dir: &std::path::Path, id: &str, ver: &str) -> Result<(String, String, Vec<Manual>), McError> {
    update(
        dir,
        &UpdateRequest { profile_id: id.into(), version_id: ver.into(), version_name: format!("{ver} nombre") },
        api,
        fake,
        &Cancel::new(),
        &Mutex::new(PackStatus::Idle),
    )
}

#[test]
fn update_keeps_the_players_things_and_swaps_the_pack() {
    let (api, fake) = two_versions();
    let dir = tmp("update");
    let (id, name, _) = run(&api, &fake, &dir, Source::Modrinth, "P", "V1").unwrap();
    let inst = dir.join("Instances").join(&name);
    let listed = installed(&dir);
    assert_eq!(listed.len(), 1);
    assert_eq!((listed[0].pack_id.as_str(), listed[0].version_id.as_str()), ("P", "V1"));
    assert_eq!(listed[0].version_name, "1.0");

    // Lo del jugador: opciones, un mundo, un mod suyo, un mod del pack que cambió.
    std::fs::write(inst.join("options.txt"), b"mias").unwrap();
    std::fs::create_dir_all(inst.join("saves/Mundo")).unwrap();
    std::fs::write(inst.join("saves/Mundo/level.dat"), b"mundo").unwrap();
    std::fs::write(inst.join("mods/mio.jar"), b"mio").unwrap();
    std::fs::write(inst.join("mods/tocado.jar"), b"cambiado por el usuario").unwrap();

    let before = fake.calls().len();
    let (id2, name2, manual) = upd(&api, &fake, &dir, &id, "V2").unwrap();
    assert_eq!((id2.as_str(), name2.as_str()), (id.as_str(), name.as_str()));
    assert!(manual.is_empty());
    let after: Vec<String> = fake.calls()[before..].to_vec();
    assert!(!after.iter().any(|u| u.ends_with("mods_sodium.jar")), "lo que ya estaba no se baja: {after:?}");

    assert_eq!(std::fs::read(inst.join("mods/sodium.jar")).unwrap(), b"sodium");
    assert_eq!(std::fs::read(inst.join("mods/nuevo.jar")).unwrap(), b"nuevo");
    assert!(!inst.join("mods/viejo.jar").exists(), "el mod que el pack ya no trae se quita");
    assert!(inst.join("mods/tocado.jar").exists(), "un archivo cambiado por el usuario no se borra");
    assert_eq!(std::fs::read(inst.join("mods/mio.jar")).unwrap(), b"mio");
    assert_eq!(std::fs::read(inst.join("options.txt")).unwrap(), b"mias");
    assert_eq!(std::fs::read(inst.join("saves/Mundo/level.dat")).unwrap(), b"mundo");
    assert_eq!(std::fs::read(inst.join("saves/Demo/level.dat")).unwrap(), b"pack", "mundo nuevo del pack: sí");
    assert_eq!(std::fs::read(inst.join("config/a.txt")).unwrap(), b"cfg2");

    let store = kero_legacy::store::load_wpf(&dir).unwrap();
    let p = store.state.profiles.iter().find(|p| p.id == id).unwrap();
    assert_eq!(p.minecraft_version, "1.21.4");
    assert_eq!(p.loader_version.as_deref(), Some("0.16.9"));
    let o = origin_of(&dir, &id).unwrap();
    assert_eq!((o.version_id.as_str(), o.version_name.as_str()), ("V2", "V2 nombre"));
    assert!(!std::fs::read_dir(&inst)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with(".kero-update")
            || e.file_name().to_string_lossy().starts_with(".kero-backup")));

    // Y de vuelta a la V1: el mod desactivado por el usuario sigue desactivado.
    std::fs::rename(inst.join("mods/sodium.jar"), inst.join("mods/sodium.jar.disabled")).unwrap();
    upd(&api, &fake, &dir, &id, "V1").unwrap();
    assert!(!inst.join("mods/sodium.jar").exists());
    assert!(inst.join("mods/sodium.jar.disabled").exists());
    assert!(!inst.join("mods/nuevo.jar").exists());
    assert_eq!(std::fs::read(inst.join("mods/viejo.jar")).unwrap(), b"viejo");
}

#[test]
fn failed_update_leaves_the_profile_as_it_was() {
    let (api, fake) = two_versions();
    let dir = tmp("update-fail");
    let (id, name, _) = run(&api, &fake, &dir, Source::Modrinth, "P", "V1").unwrap();
    let inst = dir.join("Instances").join(&name);
    // El mod nuevo llega corrupto: no se cambia nada.
    fake.put("https://cdn.modrinth.com/data/X/mods_nuevo.jar", b"roto".to_vec());
    let e = upd(&api, &fake, &dir, &id, "V2").unwrap_err();
    assert_eq!(e.code, McErrorCode::DownloadCorrupt);
    assert_eq!(std::fs::read(inst.join("mods/viejo.jar")).unwrap(), b"viejo");
    assert!(!inst.join("mods/nuevo.jar").exists());
    assert_eq!(std::fs::read(inst.join("config/a.txt")).unwrap(), b"cfg1");
    assert_eq!(origin_of(&dir, &id).unwrap().version_id, "V1");
    let store = kero_legacy::store::load_wpf(&dir).unwrap();
    assert_eq!(store.state.profiles.iter().find(|p| p.id == id).unwrap().minecraft_version, "1.21.1");
    assert!(!std::fs::read_dir(&inst)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with(".kero-update")));

    // Un perfil sin origen (creado antes, o a mano) no se puede cambiar de versión.
    std::fs::remove_file(inst.join(ORIGIN_FILE)).unwrap();
    assert_eq!(upd(&api, &fake, &dir, &id, "V2").unwrap_err().code, McErrorCode::Rejected);
    assert!(installed(&dir).is_empty());
}

#[test]
fn modpack_details_are_plain_text_and_safe_images() {
    let api = FakeApi::default();
    api.on(
        "https://api.modrinth.com/v2/project/P",
        json!({"body": "# Hola\n<script>x</script>Texto **fuerte**", "gallery": [
            {"url": "https://cdn.modrinth.com/data/P/images/b.png", "title": "B", "featured": false, "ordering": 1},
            {"url": "https://i.imgur.com/x.png", "title": "Fuera", "featured": false, "ordering": 0},
            {"url": "https://cdn.modrinth.com/data/P/images/a.png", "title": "A", "featured": true, "ordering": 5}
        ]}),
    );
    let d = kero_modpacks::details::details(&api, Source::Modrinth, "P").unwrap();
    assert_eq!(d.blocks.len(), 2);
    assert_eq!(d.blocks[1].plain(), "Texto fuerte");
    assert!(d.blocks[1].spans.iter().any(|s| s.bold && s.text == "fuerte"));
    assert_eq!(d.gallery.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["A", "B"]);

    let cf = "https://api.curseforge.com/v1";
    api.on(&format!("{cf}/mods/9/description"), json!({"data": "<p>Hola <b>mundo</b></p>"}));
    api.on(
        &format!("{cf}/mods/9"),
        json!({"data": {"screenshots": [{"title": "S", "url": "https://media.forgecdn.net/attachments/1/s.png",
            "thumbnailUrl": "https://media.forgecdn.net/attachments/thumbnails/1/s.png"}]}}),
    );
    let d = kero_modpacks::details::details(&api, Source::Curseforge, "9").unwrap();
    assert_eq!(d.blocks[0].plain(), "Hola mundo");
    assert_eq!(d.gallery[0].thumb, "https://media.forgecdn.net/attachments/thumbnails/1/s.png");
}

#[test]
#[ignore = "usa internet"]
fn real_details() {
    // Fabulously Optimized en Modrinth: descripción con botones, imágenes, títulos y enlaces.
    let api = kero_addons::ModrinthHttp::new();
    let d = kero_modpacks::details::details(&api, Source::Modrinth, "1KVo5zza").unwrap();
    assert!(d.blocks.len() > 10, "{:?}", d.blocks);
    assert!(d.blocks.iter().any(|b| b.spans.iter().any(|s| s.img.is_some())));
    assert!(!d.links.is_empty());
    for b in d.blocks.iter().take(20) {
        println!("{:?} {}: {}", b.kind, b.level, b.plain());
    }
}
