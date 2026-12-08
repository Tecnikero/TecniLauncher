//! Ajustes › «Limpiar caché», como `CacheService` del WPF: instaladores de loaders, carpetas
//! temporales de mods y modpacks, descargas a medias y registros viejos. No toca mundos, mods,
//! ajustes ni `latest.log`. No sigue enlaces.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Serialize;

use crate::{GLOBAL_DIR, INSTANCES_DIR};

/// Descargas a medias más recientes que esto pueden estar en uso.
const PARTIAL_MIN_AGE: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CacheKind {
    Installers,
    Logs,
    Temporary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    path: PathBuf,
    dir: bool,
    bytes: u64,
    kind: CacheKind,
}

/// Lo que se borraría, por tipo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheSummary {
    pub total: u64,
    pub installers: u64,
    pub logs: u64,
    pub temporary: u64,
    pub items: usize,
}

fn is_link(p: &Path) -> bool {
    fs::symlink_metadata(p)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(true)
}

fn files(dir: &Path) -> Vec<PathBuf> {
    if is_link(dir) {
        return Vec::new();
    }
    fs::read_dir(dir)
        .map(|r| {
            r.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    fs::symlink_metadata(p)
                        .map(|m| m.is_file())
                        .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn dirs(dir: &Path) -> Vec<PathBuf> {
    if is_link(dir) {
        return Vec::new();
    }
    fs::read_dir(dir)
        .map(|r| {
            r.flatten()
                .map(|e| e.path())
                .filter(|p| fs::symlink_metadata(p).map(|m| m.is_dir()).unwrap_or(false))
                .collect()
        })
        .unwrap_or_default()
}

fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    for f in files(dir) {
        total += fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
    }
    for d in dirs(dir) {
        total += dir_size(&d);
    }
    total
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase()
}

fn old_enough(p: &Path) -> bool {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age >= PARTIAL_MIN_AGE)
}

struct Plan(Vec<Entry>);

impl Plan {
    fn file(&mut self, path: PathBuf, kind: CacheKind) {
        if let Ok(m) = fs::symlink_metadata(&path) {
            if m.is_file() {
                self.0.push(Entry {
                    path,
                    dir: false,
                    bytes: m.len(),
                    kind,
                });
            }
        }
    }
    fn dir(&mut self, path: PathBuf, kind: CacheKind) {
        if !is_link(&path) && path.is_dir() {
            let bytes = dir_size(&path);
            self.0.push(Entry {
                path,
                dir: true,
                bytes,
                kind,
            });
        }
    }
    fn installers(&mut self, dir: &Path) {
        for f in files(dir) {
            let n = name_of(&f);
            if n.contains("installer") && (n.ends_with(".jar") || n.ends_with(".zip")) {
                self.file(f, CacheKind::Installers);
            }
        }
    }
    fn partials(&mut self, dir: &Path) {
        for f in files(dir) {
            if name_of(&f).ends_with(".part") && old_enough(&f) {
                self.file(f, CacheKind::Temporary);
            }
        }
    }
    fn logs(&mut self, dir: &Path) {
        for f in files(dir) {
            if name_of(&f) != "latest.log" {
                self.file(f, CacheKind::Logs);
            }
        }
        for d in dirs(dir) {
            self.logs(&d);
        }
    }
}

fn scan(root: &Path, game_dirs: &[PathBuf]) -> Plan {
    let mut plan = Plan(Vec::new());
    let global = root.join(GLOBAL_DIR);
    plan.installers(&global);
    for v in dirs(&global.join("versions")) {
        plan.installers(&v);
    }
    plan.partials(&global);

    let instances_root = root.join(INSTANCES_DIR);
    let mut instances: Vec<PathBuf> = Vec::new();
    for d in dirs(&instances_root) {
        // Modpack a medio instalar que quedó de una instalación interrumpida.
        if name_of(&d).starts_with(".kero-modpack-") {
            if old_enough(&d) {
                plan.dir(d, CacheKind::Temporary);
            }
            continue;
        }
        instances.push(d);
    }
    for g in game_dirs {
        if g.is_dir() && !instances.iter().any(|i| i == g) {
            instances.push(g.clone());
        }
    }
    for inst in &instances {
        plan.dir(inst.join("mods.new"), CacheKind::Temporary);
        plan.dir(inst.join("mods.old"), CacheKind::Temporary);
        for sub in ["", "mods", "resourcepacks", "shaderpacks"] {
            plan.partials(&inst.join(sub));
        }
        plan.logs(&inst.join("logs"));
    }
    plan
}

fn summary(plan: &Plan) -> CacheSummary {
    let mut s = CacheSummary {
        items: plan.0.len(),
        ..Default::default()
    };
    for e in &plan.0 {
        s.total += e.bytes;
        match e.kind {
            CacheKind::Installers => s.installers += e.bytes,
            CacheKind::Logs => s.logs += e.bytes,
            CacheKind::Temporary => s.temporary += e.bytes,
        }
    }
    s
}

/// Cuánto se puede liberar en la carpeta `.TecniLauncher` `root`. `game_dirs`: carpetas de los
/// perfiles (pueden estar fuera de `Instances`).
pub fn cache_size(root: &Path, game_dirs: &[PathBuf]) -> CacheSummary {
    summary(&scan(root, game_dirs))
}

/// Borra la caché. Devuelve los bytes liberados. Lo que esté en uso se salta.
pub fn clear_cache(root: &Path, game_dirs: &[PathBuf]) -> u64 {
    let mut freed = 0;
    for e in scan(root, game_dirs).0 {
        let ok = if e.dir {
            fs::remove_dir_all(&e.path).is_ok()
        } else {
            fs::remove_file(&e.path).is_ok()
        };
        if ok {
            freed += e.bytes;
        }
    }
    freed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_only_cache_and_keeps_game_data() {
        let root = std::env::temp_dir().join(format!(
            "kero-cache-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let inst = root.join(INSTANCES_DIR).join("Perfil");
        let w = |p: PathBuf, n: usize| {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, vec![1u8; n]).unwrap();
        };
        w(root.join(GLOBAL_DIR).join("forge-1.20-installer.jar"), 10);
        w(root.join(GLOBAL_DIR).join("client.jar"), 7);
        w(inst.join("mods.old").join("a.jar"), 5);
        w(inst.join("mods").join("keep.jar"), 3);
        w(inst.join("logs").join("latest.log"), 2);
        w(inst.join("logs").join("2024-01-01-1.log.gz"), 4);
        w(inst.join("saves").join("mundo").join("level.dat"), 9);
        // `.part` reciente: puede estar bajándose ahora.
        w(inst.join("mods").join("nuevo.jar.part"), 6);

        let s = cache_size(&root, &[]);
        assert_eq!((s.installers, s.logs, s.temporary, s.total), (10, 4, 5, 19));
        assert_eq!(clear_cache(&root, &[]), 19);
        assert!(!root
            .join(GLOBAL_DIR)
            .join("forge-1.20-installer.jar")
            .exists());
        assert!(!inst.join("mods.old").exists());
        for keep in [
            root.join(GLOBAL_DIR).join("client.jar"),
            inst.join("mods").join("keep.jar"),
            inst.join("mods").join("nuevo.jar.part"),
            inst.join("logs").join("latest.log"),
            inst.join("saves").join("mundo").join("level.dat"),
        ] {
            assert!(keep.exists(), "{}", keep.display());
        }
        let _ = fs::remove_dir_all(&root);
    }
}
