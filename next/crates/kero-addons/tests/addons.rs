use std::collections::HashMap;
use std::sync::Mutex;

use kero_addons::*;
use kero_minecraft::testing::{sha1_hex, FakeMojang};
use kero_minecraft::{Cancel, McError, McErrorCode};
use serde_json::{json, Value};

#[derive(Default)]
struct FakeApi {
    get: Mutex<HashMap<String, Value>>,
    post: Mutex<Option<Value>>,
    urls: Mutex<Vec<String>>,
}

impl FakeApi {
    fn on(&self, prefix: &str, v: Value) {
        self.get.lock().unwrap().insert(prefix.to_owned(), v);
    }
}

impl Api for FakeApi {
    fn get(&self, url: &str) -> Result<Vec<u8>, McError> {
        self.urls.lock().unwrap().push(url.to_owned());
        let m = self.get.lock().unwrap();
        // El prefijo más largo que encaje.
        let best = m
            .keys()
            .filter(|k| url.starts_with(k.as_str()))
            .max_by_key(|k| k.len());
        match best {
            Some(k) => Ok(m[k].to_string().into_bytes()),
            None => Err(McError::new(McErrorCode::Network, format!("404 {url}"))),
        }
    }
    fn post_json(&self, _url: &str, _body: &Value) -> Result<Vec<u8>, McError> {
        Ok(self
            .post
            .lock()
            .unwrap()
            .clone()
            .unwrap_or(json!({}))
            .to_string()
            .into_bytes())
    }
}

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("kero-addons-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn ver(pid: &str, vid: &str, file: &str, bytes: &[u8], vt: &str, deps: Value) -> Value {
    json!({"id": vid, "project_id": pid, "name": vid, "version_type": vt, "dependencies": deps,
        "files": [{"primary": true, "filename": file, "url": format!("https://cdn.modrinth.com/data/{pid}/{file}"),
                   "hashes": {"sha1": sha1_hex(bytes)}}]})
}

const MOD: Target = Target {
    kind: Kind::Mod,
    minecraft: "1.21.1",
    loader: Some("quilt"),
};

#[test]
fn search_uses_loader_version_and_type() {
    let api = FakeApi::default();
    api.on(
        &format!("{API}/search"),
        json!({"hits": [{"project_id": "AANobbMI", "title": "Sodium", "downloads": 5}]}),
    );
    let hits = search(
        &api,
        Source::Modrinth,
        &MOD,
        "sodium",
        Some("optimization"),
        0,
        20,
    )
    .unwrap();
    assert_eq!(hits[0].title, "Sodium");
    let url = api.urls.lock().unwrap()[0].clone();
    assert!(url.contains("categories%3Aquilt") && url.contains("categories%3Afabric"));
    assert!(url.contains("versions%3A1.21.1") && url.contains("project_type%3Amod"));
    assert!(url.contains("index=relevance"));
    // Vanilla no puede buscar mods.
    let v = Target {
        loader: Some("vanilla"),
        ..MOD
    };
    assert_eq!(
        search(&api, Source::Modrinth, &v, "", None, 0, 20)
            .unwrap_err()
            .code,
        McErrorCode::NotPlayable
    );
    // Texturas: sin loader.
    let tex = Target {
        kind: Kind::Resourcepack,
        minecraft: "1.21.1",
        loader: None,
    };
    search(&api, Source::Modrinth, &tex, "", None, 0, 20).unwrap();
    assert!(api.urls.lock().unwrap()[1].contains("index=downloads"));
}

#[test]
fn installs_with_required_dependencies_and_verifies_hash() {
    let api = FakeApi::default();
    let fake = FakeMojang::default();
    let (a, b) = (b"mod-a".to_vec(), b"lib-b".to_vec());
    api.on(&format!("{API}/project/A/version"), json!([
        ver("A", "a2", "a-2.jar", b"beta", "beta", json!([])),
        ver("A", "a1", "a-1.jar", &a, "release", json!([{"project_id": "B", "dependency_type": "required"},
                                                       {"project_id": "C", "dependency_type": "optional"},
                                                       {"project_id": "X", "dependency_type": "required"}]))
    ]));
    api.on(
        &format!("{API}/project/B/version"),
        json!([ver("B", "b1", "b-1.jar", &b, "release", json!([]))]),
    );
    api.on(&format!("{API}/project/X/version"), json!([]));
    api.on(&format!("{API}/project/X"), json!({"title": "Falta X"}));
    fake.put("https://cdn.modrinth.com/data/A/a-1.jar", a);
    fake.put("https://cdn.modrinth.com/data/B/b-1.jar", b);
    let dir = tmp("deps");
    let r = install(
        &api,
        Source::Modrinth,
        &fake,
        &dir,
        &MOD,
        "A",
        None,
        &Cancel::new(),
    )
    .unwrap();
    assert_eq!(r.installed, vec!["a-1.jar", "b-1.jar"]);
    assert_eq!(r.missing, vec!["Falta X"]);
    assert!(dir.join("mods/a-1.jar").exists());

    // Hash malo: no queda nada.
    fake.put(
        "https://cdn.modrinth.com/data/A/a-1.jar",
        b"otra cosa".to_vec(),
    );
    std::fs::remove_file(dir.join("mods/a-1.jar")).unwrap();
    let e = install(
        &api,
        Source::Modrinth,
        &fake,
        &dir,
        &MOD,
        "A",
        None,
        &Cancel::new(),
    )
    .unwrap_err();
    assert_eq!(e.code, McErrorCode::DownloadCorrupt);
    assert!(!dir.join("mods/a-1.jar").exists());
}

#[test]
fn bad_filenames_and_hosts_are_rejected() {
    let api = FakeApi::default();
    let dir = tmp("bad");
    api.on(
        &format!("{API}/project/A/version"),
        json!([ver("A", "a1", "../evil.jar", b"x", "release", json!([]))]),
    );
    let e = install(
        &api,
        Source::Modrinth,
        &FakeMojang::default(),
        &dir,
        &MOD,
        "A",
        None,
        &Cancel::new(),
    )
    .unwrap_err();
    assert_eq!(e.code, McErrorCode::Rejected);
}

#[test]
fn installed_tab_toggles_removes_and_identifies() {
    let dir = tmp("local");
    std::fs::create_dir_all(dir.join("shaderpacks")).unwrap();
    std::fs::write(dir.join("shaderpacks/bsl.zip"), b"bsl").unwrap();
    std::fs::write(dir.join("shaderpacks/notas.txt"), b"x").unwrap();
    let l = list_installed(&dir, Kind::Shader);
    assert_eq!(l.len(), 1);
    set_enabled(&dir, Kind::Shader, "bsl.zip", false).unwrap();
    assert!(dir.join("shaderpacks/bsl.zip.disabled").exists());
    assert!(!list_installed(&dir, Kind::Shader)[0].enabled);
    set_enabled(&dir, Kind::Shader, "bsl.zip", true).unwrap();

    let api = FakeApi::default();
    *api.post.lock().unwrap() = Some(json!({ sha1_hex(b"bsl"): {"project_id": "P1"} }));
    api.on(
        &format!("{API}/projects"),
        json!([{"id": "P1", "title": "BSL Shaders", "icon_url": "https://cdn.modrinth.com/i.png"}]),
    );
    let k = identify(&api, &list_installed(&dir, Kind::Shader)).unwrap();
    assert_eq!(k["bsl.zip"].title, "BSL Shaders");

    assert_eq!(
        remove(&dir, Kind::Shader, "../x.zip").unwrap_err().code,
        McErrorCode::Rejected
    );
    remove(&dir, Kind::Shader, "bsl.zip").unwrap();
    assert!(list_installed(&dir, Kind::Shader).is_empty());
}

// --- CurseForge ---

use kero_addons::curseforge::{self, BASE};

fn cf_file(
    mod_id: u64,
    id: u64,
    name: &str,
    bytes: &[u8],
    url: bool,
    date: &str,
    deps: Value,
) -> Value {
    json!({"id": id, "modId": mod_id, "fileName": name, "displayName": name, "releaseType": 1,
        "fileDate": date, "dependencies": deps,
        "downloadUrl": if url { json!(format!("https://edge.forgecdn.net/files/{id}/{name}")) } else { Value::Null },
        "hashes": [{"algo": 2, "value": "md5"}, {"algo": 1, "value": sha1_hex(bytes)}]})
}

#[test]
fn curseforge_fingerprint_matches_the_wpf() {
    // MurmurHash2 semilla 1 sin espacios: los espacios no cambian la huella.
    assert_eq!(
        curseforge::fingerprint(
            b"ab c
"
        ),
        curseforge::fingerprint(b"abc")
    );
    assert_ne!(
        curseforge::fingerprint(b"abc"),
        curseforge::fingerprint(b"abd")
    );
    assert_eq!(curseforge::fingerprint(b""), {
        // h = 1 ^ 0 = 1, sin bloques, mezcla final.
        let m: u32 = 0x5bd1_e995;
        let mut h: u32 = 1;
        h ^= h >> 13;
        h = h.wrapping_mul(m);
        h ^ (h >> 15)
    });
}

#[test]
fn curseforge_search_and_install_with_deps_and_blocked() {
    let api = FakeApi::default();
    let fake = FakeMojang::default();
    api.on(&format!("{BASE}/mods/search"), json!({"data": [{"id": 238222, "name": "JEI", "summary": "Items",
        "authors": [{"name": "mezz"}], "downloadCount": 9, "logo": {"thumbnailUrl": "https://media.forgecdn.net/x.png"}}]}));
    let hits = search(&api, Source::Curseforge, &MOD, "jei", None, 0, 20).unwrap();
    assert_eq!(hits[0].project_id, "238222");
    let url = api.urls.lock().unwrap()[0].clone();
    assert!(
        url.contains("classId=6")
            && url.contains("modLoaderType=5")
            && url.contains("gameVersion=1.21.1")
    );

    let (a, b) = (b"cf-a".to_vec(), b"cf-b".to_vec());
    api.on(&format!("{BASE}/mods/1/files"), json!({"data": [
        cf_file(1, 11, "a-old.jar", b"old", true, "2024-01-01T00:00:00Z", json!([])),
        cf_file(1, 12, "a-new.jar", &a, true, "2025-01-01T00:00:00Z",
            json!([{"modId": 2, "relationType": 3}, {"modId": 3, "relationType": 3}, {"modId": 4, "relationType": 2}]))
    ]}));
    api.on(
        &format!("{BASE}/mods/2/files"),
        json!({"data": [cf_file(2, 21, "b.jar", &b, true, "2025-01-01T00:00:00Z", json!([]))]}),
    );
    api.on(
        &format!("{BASE}/mods/3/files"),
        json!({"data": [cf_file(3, 31, "c.jar", b"c", false, "2025-01-01T00:00:00Z", json!([]))]}),
    );
    api.on(
        &format!("{BASE}/mods/3"),
        json!({"data": {"name": "Bloqueado"}}),
    );
    fake.put("https://edge.forgecdn.net/files/12/a-new.jar", a);
    fake.put("https://edge.forgecdn.net/files/21/b.jar", b);
    let dir = tmp("cf");
    let r = install(
        &api,
        Source::Curseforge,
        &fake,
        &dir,
        &MOD,
        "1",
        None,
        &Cancel::new(),
    )
    .unwrap();
    assert_eq!(r.installed, vec!["a-new.jar", "b.jar"]);
    assert_eq!(r.missing.len(), 1);
    assert!(r.missing[0].starts_with("Bloqueado (descarga manual"));

    // Un mod con todo bloqueado: error claro.
    let e = install(
        &api,
        Source::Curseforge,
        &fake,
        &dir,
        &MOD,
        "3",
        None,
        &Cancel::new(),
    )
    .unwrap_err();
    assert_eq!(e.code, McErrorCode::NotPlayable);
}

#[test]
fn curseforge_identifies_by_fingerprint() {
    let dir = tmp("cfid");
    std::fs::create_dir_all(dir.join("mods")).unwrap();
    std::fs::write(dir.join("mods/jei.jar"), b"jei bytes").unwrap();
    let fp = curseforge::fingerprint(b"jei bytes") as u64;
    let api = FakeApi::default();
    *api.post.lock().unwrap() = Some(json!({"data": {
        "exactMatches": [{"id": 238222, "file": {"fileFingerprint": fp}}],
        "0": [{"id": 238222, "name": "JEI"}]
    }}));
    let k = curseforge::identify(&api, &list_installed(&dir, Kind::Mod)).unwrap();
    assert_eq!(k["jei.jar"].project_id, "238222");
}

#[test]
fn an_update_is_never_an_older_version() {
    let api = FakeApi::default();
    api.on(&format!("{API}/project/A/version"), json!([
        ver("A", "v3", "a-3.jar", b"3", "beta", json!([])),
        ver("A", "v2", "a-2.jar", b"2", "release", json!([])),
        ver("A", "v1", "a-1.jar", b"1", "release", json!([]))
    ]));
    let list = versions(&api, Source::Modrinth, &MOD, "A").unwrap();
    let to = |id: &str| update_for(&list, id).map(|v| v.version_id.clone());
    assert_eq!(to("v1").as_deref(), Some("v2"));
    assert_eq!(to("v2"), None);
    assert_eq!(to("v3"), None, "una beta más nueva no baja a la estable");
    // Instalada una de otra versión de Minecraft: se ofrece la de esta.
    assert_eq!(to("otra").as_deref(), Some("v2"));
}

#[test]
fn updating_never_leaves_the_mod_twice_nor_removes_it() {
    let api = FakeApi::default();
    let fake = FakeMojang::default();
    api.on(&format!("{API}/version/v2"), ver("A", "v2", "a-2.jar", b"2", "release", json!([])));
    fake.put("https://cdn.modrinth.com/data/A/a-2.jar", b"2".to_vec());
    let dir = tmp("update");
    let mods = dir.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    let go = || {
        let t = MOD;
        install(&api, Source::Modrinth, &fake, &dir, &t, "A", Some("v2"), &Cancel::new()).unwrap()
    };
    // Normal.
    std::fs::write(mods.join("a-1.jar"), b"1").unwrap();
    replace_old(&dir, Kind::Mod, "a-1.jar", &go()).unwrap();
    assert!(mods.join("a-2.jar").exists() && !mods.join("a-1.jar").exists());
    // La nueva ya estaba (quedaron las dos de antes): se quita la vieja.
    std::fs::write(mods.join("a-1.jar"), b"1").unwrap();
    let r = go();
    assert!(r.installed.is_empty());
    replace_old(&dir, Kind::Mod, "a-1.jar", &r).unwrap();
    assert!(mods.join("a-2.jar").exists() && !mods.join("a-1.jar").exists());
    // El viejo no se puede borrar (Minecraft abierto): se deshace.
    std::fs::remove_file(mods.join("a-2.jar")).unwrap();
    let r = go();
    assert!(replace_old(&dir, Kind::Mod, "no-esta.jar", &r).is_err());
    assert!(!mods.join("a-2.jar").exists());
}

#[test]
fn prefer_latest_also_picks_beta_dependencies() {
    let api = FakeApi::default();
    let fake = FakeMojang::default();
    let (a, b1, b2) = (b"mod-a".to_vec(), b"lib-b1".to_vec(), b"lib-b2".to_vec());
    api.on(&format!("{API}/project/A/version"), json!([
        ver("A", "a1", "a-1.jar", &a, "release", json!([{"project_id": "B", "dependency_type": "required"}]))
    ]));
    api.on(&format!("{API}/project/B/version"), json!([
        ver("B", "b2", "b-2.jar", &b2, "beta", json!([])),
        ver("B", "b1", "b-1.jar", &b1, "release", json!([]))
    ]));
    fake.put("https://cdn.modrinth.com/data/A/a-1.jar", a);
    fake.put("https://cdn.modrinth.com/data/B/b-1.jar", b1);
    fake.put("https://cdn.modrinth.com/data/B/b-2.jar", b2);
    for (latest, dep) in [(false, "b-1.jar"), (true, "b-2.jar")] {
        let dir = tmp(if latest { "beta-deps" } else { "stable-deps" });
        let r = kero_addons::install_with(&api, Source::Modrinth, &fake, &dir, &MOD, "A", None, latest, &Cancel::new())
            .unwrap();
        assert_eq!(r.installed, vec!["a-1.jar", dep]);
    }
}
