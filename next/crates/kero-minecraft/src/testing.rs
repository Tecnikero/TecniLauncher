//! «Mojang» falso en memoria para pruebas (función `testing`): versión 1.21.1 mínima con dos
//! bibliotecas, recursos, logging y un Java falso. Nunca se compila en la app.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::sync::{Arc, Mutex};

use serde_json::json;
use sha1::{Digest, Sha1};

use crate::meta::{JAVA_RUNTIMES_URL, VERSION_MANIFEST_URL};
use crate::net::{check_url, copy_limited};
use crate::{Cancel, Fetcher, McError, McErrorCode, Platform};

pub const VERSION: &str = "1.21.1";
pub const COMPONENT: &str = "java-runtime-test";

pub fn sha1_hex(b: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(b);
    h.finalize().iter().map(|x| format!("{x:02x}")).collect()
}

/// Servidor falso: URL → bytes. Se le pueden quitar archivos (fallo de red), cambiar bytes
/// (archivo dañado) o pedir que cancele tras N descargas.
#[derive(Default)]
pub struct FakeMojang {
    pub files: Mutex<HashMap<String, Vec<u8>>>,
    pub offline: Mutex<HashSet<String>>,
    pub tampered: Mutex<HashMap<String, Vec<u8>>>,
    pub calls: Mutex<Vec<String>>,
    pub cancel_after: Mutex<Option<(usize, Cancel)>>,
    pub all_offline: Mutex<bool>,
}

impl FakeMojang {
    pub fn put(&self, url: &str, bytes: Vec<u8>) {
        self.files.lock().unwrap().insert(url.to_owned(), bytes);
    }
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl Fetcher for FakeMojang {
    fn fetch(
        &self,
        url: &str,
        max: u64,
        sink: &mut dyn Write,
        cancel: &Cancel,
    ) -> Result<(), McError> {
        check_url(url)?;
        cancel.check()?;
        self.calls.lock().unwrap().push(url.to_owned());
        if *self.all_offline.lock().unwrap() || self.offline.lock().unwrap().contains(url) {
            return Err(McError::new(
                McErrorCode::Network,
                format!("sin conexión: {url}"),
            ));
        }
        let bytes = match self.tampered.lock().unwrap().get(url) {
            Some(b) => b.clone(),
            None => self
                .files
                .lock()
                .unwrap()
                .get(url)
                .cloned()
                .ok_or_else(|| McError::new(McErrorCode::Network, format!("404 {url}")))?,
        };
        copy_limited(url, &mut &bytes[..], max, sink, cancel)?;
        let mut guard = self.cancel_after.lock().unwrap();
        if let Some((n, c)) = guard.as_mut() {
            *n = n.saturating_sub(1);
            if *n == 0 {
                c.cancel();
            }
        }
        Ok(())
    }
}

pub struct Universe {
    pub mojang: Arc<FakeMojang>,
    pub lib_a_url: String,
    pub lib_b_url: String,
    pub asset_url: String,
    pub client_url: String,
}

pub fn platform() -> Platform {
    Platform::current().expect("sistema soportado")
}

/// Mojang falso con una versión moderna, dos bibliotecas, recursos, logging y Java.
pub fn universe(p: Platform, tweak: impl FnOnce(&mut serde_json::Value)) -> Universe {
    let m = FakeMojang::default();
    let data = "https://piston-data.mojang.com/v1/objects";
    let blob = |name: &str, content: &str| -> (String, Vec<u8>, String) {
        let b = content.as_bytes().to_vec();
        let h = sha1_hex(&b);
        (format!("{data}/{h}/{name}"), b, h)
    };

    let (client_url, client, client_sha) = blob("client.jar", "jar del cliente");
    m.put(&client_url, client.clone());
    let lib_a_url = "https://libraries.minecraft.net/com/example/a/1.0/a-1.0.jar".to_owned();
    let lib_a = b"biblioteca a".to_vec();
    m.put(&lib_a_url, lib_a.clone());
    let lib_b_url = "https://libraries.minecraft.net/com/example/b/1.0/b-1.0.jar".to_owned();
    let lib_b = b"biblioteca solo de otro sistema".to_vec();
    m.put(&lib_b_url, lib_b.clone());
    let lib_n_url = "https://libraries.minecraft.net/org/lwjgl/n/1.0/n-1.0-natives.jar".to_owned();
    let lib_n = b"natives de este sistema".to_vec();
    m.put(&lib_n_url, lib_n.clone());
    let (log_url, log, log_sha) = blob("client-1.12.xml", "<Configuration/>");
    m.put(&log_url, log.clone());

    let asset1 = b"sonido".to_vec();
    let asset2 = b"textura".to_vec();
    let h1 = sha1_hex(&asset1);
    let h2 = sha1_hex(&asset2);
    let asset_url = format!("https://resources.download.minecraft.net/{}/{h1}", &h1[..2]);
    m.put(&asset_url, asset1.clone());
    m.put(
        &format!("https://resources.download.minecraft.net/{}/{h2}", &h2[..2]),
        asset2.clone(),
    );
    let index = serde_json::to_vec(&json!({"objects": {
        "minecraft/sounds/a.ogg": {"hash": h1, "size": asset1.len()},
        "minecraft/textures/b.png": {"hash": h2, "size": asset2.len()},
        "minecraft/sounds/copia.ogg": {"hash": h1, "size": asset1.len()}
    }}))
    .unwrap();
    let index_sha = sha1_hex(&index);
    let index_url = format!("https://piston-meta.mojang.com/v1/packages/{index_sha}/17.json");
    m.put(&index_url, index.clone());

    let artifact = |url: &str, path: &str, b: &[u8]| json!({"path": path, "sha1": sha1_hex(b), "size": b.len(), "url": url});
    let mut version = json!({
        "id": VERSION,
        "type": "release",
        "mainClass": "net.minecraft.client.main.Main",
        "arguments": {
            "game": ["--username", "${auth_player_name}", "--version", "${version_name}",
                     "--gameDir", "${game_directory}", "--assetsDir", "${assets_root}",
                     "--assetIndex", "${assets_index_name}", "--uuid", "${auth_uuid}",
                     "--accessToken", "${auth_access_token}", "--userType", "${user_type}",
                     {"rules": [{"action": "allow", "features": {"is_demo_user": true}}], "value": "--demo"}],
            "jvm": [{"rules": [{"action": "allow", "os": {"name": p.rule_os()}}], "value": ["-Desta=si"]},
                    {"rules": [{"action": "allow", "os": {"name": "plan9"}}], "value": "-Dotra=no"},
                    "-Djava.library.path=${natives_directory}", "-cp", "${classpath}"]
        },
        "assetIndex": {"id": "17", "sha1": index_sha, "size": index.len(), "totalSize": 13, "url": index_url},
        "downloads": {"client": {"sha1": client_sha, "size": client.len(), "url": client_url}},
        "javaVersion": {"component": COMPONENT, "majorVersion": 21},
        "libraries": [
            {"name": "com.example:a:1.0", "downloads": {"artifact": artifact(&lib_a_url, "com/example/a/1.0/a-1.0.jar", &lib_a)}},
            {"name": "com.example:b:1.0", "downloads": {"artifact": artifact(&lib_b_url, "com/example/b/1.0/b-1.0.jar", &lib_b)},
             "rules": [{"action": "allow", "os": {"name": "plan9"}}]},
            {"name": "org.lwjgl:n:1.0:natives", "downloads": {"artifact": artifact(&lib_n_url, "org/lwjgl/n/1.0/n-1.0-natives.jar", &lib_n)},
             "rules": [{"action": "allow", "os": {"name": p.rule_os()}}]}
        ],
        "logging": {"client": {"argument": "-Dlog4j.configurationFile=${path}",
                               "file": {"id": "client-1.12.xml", "sha1": log_sha, "size": log.len(), "url": log_url},
                               "type": "log4j2-xml"}}
    });
    tweak(&mut version);
    let version_bytes = serde_json::to_vec(&version).unwrap();
    let version_sha = sha1_hex(&version_bytes);
    let version_url =
        format!("https://piston-meta.mojang.com/v1/packages/{version_sha}/{VERSION}.json");
    m.put(&version_url, version_bytes);
    m.put(
        VERSION_MANIFEST_URL,
        serde_json::to_vec(&json!({"latest": {}, "versions": [
            {"id": VERSION, "type": "release", "url": version_url, "sha1": version_sha},
            {"id": "26.4-rc-1", "type": "snapshot", "url": version_url, "sha1": version_sha}
        ]}))
        .unwrap(),
    );

    // Java falso para este sistema.
    let java_bin = b"java falso".to_vec();
    let java_url = format!("{data}/{}/java", sha1_hex(&java_bin));
    m.put(&java_url, java_bin.clone());
    let jlib = b"modulo".to_vec();
    let jlib_url = format!("{data}/{}/modules", sha1_hex(&jlib));
    m.put(&jlib_url, jlib.clone());
    let java_rel = p.java_relative_path();
    let java_dir = java_rel.rsplit_once('/').unwrap().0;
    let rt_manifest = serde_json::to_vec(&json!({"files": {
        java_dir: {"type": "directory"},
        java_rel: {"type": "file", "executable": true, "downloads": {"raw": {"sha1": sha1_hex(&java_bin), "size": java_bin.len(), "url": java_url}}},
        "lib/modules": {"type": "file", "executable": false, "downloads": {"raw": {"sha1": sha1_hex(&jlib), "size": jlib.len(), "url": jlib_url}}},
        "lib/alias": {"type": "link", "target": "modules"}
    }}))
    .unwrap();
    let rt_sha = sha1_hex(&rt_manifest);
    let rt_url = format!("https://piston-meta.mojang.com/v1/packages/{rt_sha}/manifest.json");
    m.put(&rt_url, rt_manifest.clone());
    let mut all = serde_json::Map::new();
    if let Some(key) = p.runtime_key() {
        all.insert(
            key.to_owned(),
            json!({COMPONENT: [{"manifest": {"sha1": rt_sha, "size": rt_manifest.len(), "url": rt_url},
                                "version": {"name": "21.0.99"}}]}),
        );
    }
    m.put(JAVA_RUNTIMES_URL, serde_json::to_vec(&all).unwrap());

    Universe {
        mojang: Arc::new(m),
        lib_a_url,
        lib_b_url,
        asset_url,
        client_url,
    }
}
