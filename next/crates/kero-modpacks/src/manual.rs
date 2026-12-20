//! Archivos que el modpack no pudo bajar (CurseForge con la descarga bloqueada por su autor).
//!
//! Como en el WPF: el usuario abre la página de cada uno, lo baja con su navegador y Next lo busca
//! en su carpeta de Descargas (o en la que elija) y lo copia a la carpeta del perfil. Funciona igual
//! en Windows, Linux y macOS: solo se leen archivos de una carpeta.
//!
//! - La lista de lo que falta queda en `<carpeta del perfil>/.kero-pendientes.json`.
//! - Solo se copia un archivo cuyo sha1 es el del modpack: el nombre da igual (el navegador puede
//!   haberlo bajado como `mod (1).jar`).
//! - No se entra en subcarpetas, no se siguen enlaces y no se toca nada de la carpeta buscada.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use kero_minecraft::{McError, McErrorCode};
use serde::Serialize;
use sha1::{Digest, Sha1};

use crate::{hex, safe_rel, Manual, MAX_FILE};

/// Nombre del archivo con la lista de lo que falta, dentro de la carpeta del perfil.
pub const PENDING_FILE: &str = ".kero-pendientes.json";
/// Como mucho se miran estos archivos de la carpeta (los más nuevos primero).
const MAX_CANDIDATES: usize = 400;

/// Resultado de buscar los archivos que faltan.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Collected {
    /// Nombres copiados ahora a la carpeta del perfil.
    pub found: Vec<String>,
    /// Lo que sigue faltando.
    pub missing: Vec<Manual>,
}

/// Guarda la lista de lo que falta. Vacía: borra el archivo.
pub fn save(game_dir: &Path, manual: &[Manual]) -> Result<(), McError> {
    let file = game_dir.join(PENDING_FILE);
    if manual.is_empty() {
        return match fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(McError::io("No se pudo guardar la lista de archivos que faltan", &e))
            }
            _ => Ok(()),
        };
    }
    let text = serde_json::to_vec_pretty(manual).map_err(|e| McError::new(McErrorCode::Io, e.to_string()))?;
    fs::write(&file, text).map_err(|e| McError::io("No se pudo guardar la lista de archivos que faltan", &e))
}

/// Lo que le falta a un perfil. Vacío si no le falta nada (o si la lista no se entiende).
pub fn pending(game_dir: &Path) -> Vec<Manual> {
    fs::read(game_dir.join(PENDING_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<Manual>>(&b).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|m| m.sha1.len() == 40 && destination(game_dir, m).is_some())
        .collect()
}

/// Dónde va un archivo dentro del perfil. `None` si la ruta no es segura.
fn destination(game_dir: &Path, m: &Manual) -> Option<PathBuf> {
    if m.name.contains(['/', '\\']) {
        return None;
    }
    safe_rel(&format!("{}/{}", m.folder, m.name)).map(|rel| game_dir.join(rel))
}

fn sha1_of(path: &Path) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let mut h = Sha1::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(hex(&h.finalize()))
}

/// Archivos normales de la carpeta (sin subcarpetas ni enlaces), los más nuevos primero.
fn candidates(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = fs::read_dir(dir) else { return vec![] };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = read
        .flatten()
        .filter_map(|e| {
            let meta = fs::symlink_metadata(e.path()).ok()?;
            (meta.is_file() && meta.len() > 0 && meta.len() <= MAX_FILE)
                .then(|| (meta.modified().unwrap_or(std::time::UNIX_EPOCH), e.path()))
        })
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files.into_iter().take(MAX_CANDIDATES).map(|(_, p)| p).collect()
}

/// Busca en `dirs` los archivos que le faltan al perfil y copia los que coinciden.
pub fn collect(game_dir: &Path, dirs: &[PathBuf]) -> Result<Collected, McError> {
    let wanted = pending(game_dir);
    if wanted.is_empty() {
        return Ok(Collected { found: vec![], missing: vec![] });
    }
    let by_hash: HashMap<&str, &Manual> = wanted.iter().map(|m| (m.sha1.as_str(), m)).collect();
    let mut copied: HashMap<String, ()> = HashMap::new();
    for dir in dirs {
        for path in candidates(dir) {
            if copied.len() == wanted.len() {
                break;
            }
            // Primero lo barato: solo se calcula el hash de lo que puede ser un mod o un paquete.
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if !matches!(ext.as_str(), "jar" | "zip" | "litemod") {
                continue;
            }
            let Some(hash) = sha1_of(&path) else { continue };
            let Some(m) = by_hash.get(hash.as_str()) else { continue };
            if copied.contains_key(&m.sha1) {
                continue;
            }
            let Some(dest) = destination(game_dir, m) else { continue };
            if let Some(p) = dest.parent() {
                fs::create_dir_all(p).map_err(|e| McError::io("No se pudo crear la carpeta", &e))?;
            }
            // Copia a un temporal y renombra: nunca queda un mod a medias en la carpeta.
            let tmp = dest.with_extension("kero-tmp");
            fs::copy(&path, &tmp).map_err(|e| McError::io("No se pudo copiar el archivo", &e))?;
            if sha1_of(&tmp).as_deref() != Some(m.sha1.as_str()) {
                let _ = fs::remove_file(&tmp);
                continue;
            }
            fs::rename(&tmp, &dest).map_err(|e| McError::io("No se pudo copiar el archivo", &e))?;
            copied.insert(m.sha1.clone(), ());
        }
    }
    let (found, missing): (Vec<Manual>, Vec<Manual>) =
        wanted.into_iter().partition(|m| copied.contains_key(&m.sha1));
    save(game_dir, &missing)?;
    Ok(Collected {
        found: found.into_iter().map(|m| m.name).collect(),
        missing,
    })
}

/// Página de descarga que se puede abrir: solo CurseForge, por HTTPS.
pub fn page_ok(url: &str) -> bool {
    url.strip_prefix("https://www.curseforge.com/")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b"/-_.".contains(&b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kero-manual-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn sha(b: &[u8]) -> String {
        hex(&Sha1::digest(b))
    }

    fn m(name: &str, folder: &str, body: &[u8]) -> Manual {
        Manual {
            name: name.into(),
            url: Some("https://www.curseforge.com/minecraft/mc-mods/x/files/1".into()),
            folder: folder.into(),
            sha1: sha(body),
        }
    }

    #[test]
    fn copia_por_hash_aunque_el_navegador_cambie_el_nombre() {
        let game = tmp("game");
        let down = tmp("down");
        save(&game, &[m("uno.jar", "mods", b"mod uno"), m("pack.zip", "resourcepacks", b"pack"), m("dos.jar", "mods", b"mod dos")]).unwrap();
        fs::write(down.join("uno (1).jar"), b"mod uno").unwrap();
        fs::write(down.join("pack.zip"), b"pack").unwrap();
        // Mismo nombre pero otro contenido: no se copia.
        fs::write(down.join("dos.jar"), b"otro").unwrap();
        fs::write(down.join("nota.txt"), b"mod uno").unwrap();
        let r = collect(&game, std::slice::from_ref(&down)).unwrap();
        assert_eq!(r.found.len(), 2);
        assert_eq!(fs::read(game.join("mods/uno.jar")).unwrap(), b"mod uno");
        assert_eq!(fs::read(game.join("resourcepacks/pack.zip")).unwrap(), b"pack");
        assert!(!game.join("mods/dos.jar").exists());
        assert_eq!(r.missing.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["dos.jar"]);
        assert_eq!(pending(&game).len(), 1, "queda anotado lo que falta");
        // La carpeta de Descargas no se toca.
        assert!(down.join("uno (1).jar").exists());

        // Con el que falta, se completa y la lista desaparece.
        fs::write(down.join("dos-bueno.jar"), b"mod dos").unwrap();
        let r = collect(&game, std::slice::from_ref(&down)).unwrap();
        assert_eq!(r.found, ["dos.jar"]);
        assert!(r.missing.is_empty());
        assert!(!game.join(PENDING_FILE).exists());
        let _ = fs::remove_dir_all(&game);
        let _ = fs::remove_dir_all(&down);
    }

    #[test]
    fn rutas_peligrosas_en_la_lista_se_ignoran() {
        let game = tmp("rutas");
        let mut bad = m("x.jar", "../fuera", b"x");
        save(&game, &[bad.clone()]).unwrap();
        assert!(pending(&game).is_empty());
        bad.folder = "mods".into();
        bad.name = "../x.jar".into();
        save(&game, &[bad]).unwrap();
        assert!(pending(&game).is_empty());
        let _ = fs::remove_dir_all(&game);
    }

    #[test]
    fn solo_paginas_de_curseforge() {
        assert!(page_ok("https://www.curseforge.com/minecraft/mc-mods/jei/files/123"));
        assert!(!page_ok("http://www.curseforge.com/minecraft"));
        assert!(!page_ok("https://evil.com/www.curseforge.com/"));
        assert!(!page_ok("https://www.curseforge.com/a?b=javascript:"));
        assert!(!page_ok("https://www.curseforge.com/"));
    }
}
