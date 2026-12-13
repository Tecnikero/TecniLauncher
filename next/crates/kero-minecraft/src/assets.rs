//! Recursos en el formato viejo. Desde la 1.7.3 el juego los lee de `assets/objects` por su hash.
//! Antes los busca por su nombre, y hay que copiarlos (como el launcher oficial):
//!
//! - 1.6 a 1.7.2 (`"virtual": true`): `assets/virtual/<índice>/`, común a todos los perfiles.
//! - 1.5.2 y anteriores (`"map_to_resources": true`): `resources/` dentro de la carpeta del juego.
//!
//! Sin esto el juego abre, pero sin sonidos.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::McError;
use crate::install::{read_json, safe_join, safe_name, Layout};
use crate::meta::{AssetIndex, VersionJson};
use crate::net::Cancel;

fn index(layout: &Layout, v: &VersionJson) -> Option<AssetIndex> {
    let name = format!("{}.json", safe_name(&v.asset_index.id).ok()?);
    read_json(&layout.assets().join("indexes").join(name))
}

/// Carpeta donde los recursos están por su nombre, o `None` si la versión no la necesita.
fn named_dir(layout: &Layout, v: &VersionJson, i: &AssetIndex, game_dir: &Path) -> Option<PathBuf> {
    if i.is_virtual {
        let id = safe_name(&v.asset_index.id).ok()?;
        Some(layout.assets().join("virtual").join(id))
    } else if i.map_to_resources {
        Some(game_dir.join("resources"))
    } else {
        None
    }
}

/// Valor de `${game_assets}`.
pub(crate) fn game_assets(layout: &Layout, v: &VersionJson, game_dir: &Path) -> PathBuf {
    index(layout, v)
        .and_then(|i| named_dir(layout, v, &i, game_dir))
        .unwrap_or_else(|| layout.assets())
}

/// Copia los recursos por su nombre si la versión los necesita. Después de `install` y antes de
/// abrir el juego. Los que ya están (mismo tamaño) no se tocan.
pub fn prepare_named_assets(
    layout: &Layout,
    v: &VersionJson,
    game_dir: &Path,
    cancel: &Cancel,
) -> Result<(), McError> {
    let Some(i) = index(layout, v) else {
        return Ok(());
    };
    let Some(dir) = named_dir(layout, v, &i, game_dir) else {
        return Ok(());
    };
    let io = |e: std::io::Error| McError::io("No se pudieron preparar los sonidos del juego", &e);
    for (name, o) in &i.objects {
        cancel.check()?;
        let dest = safe_join(&dir, name)?;
        if fs::metadata(&dest).is_ok_and(|m| m.is_file() && m.len() == o.size) {
            continue;
        }
        let h = o.hash.to_ascii_lowercase();
        let from = layout.assets().join("objects").join(h.get(..2).unwrap_or("")).join(&h);
        if let Some(p) = dest.parent() {
            fs::create_dir_all(p).map_err(io)?;
        }
        fs::copy(&from, &dest).map_err(io)?;
    }
    Ok(())
}
