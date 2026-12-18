//! Cambiar de versión un modpack ya instalado.
//!
//! Al instalar, el perfil guarda en `.kero-modpack.json` de qué modpack y versión viene y qué
//! archivos puso el modpack (con su sha1). Al cambiar de versión:
//!
//! 1. Se baja la versión nueva a una carpeta temporal dentro del perfil, con hash comprobado. Lo
//!    que ya está en el perfil con el mismo sha1 se copia en vez de bajarse otra vez.
//! 2. Solo cuando todo está bajado se cambian los archivos. Lo que se reemplaza o se quita va
//!    antes a una copia; si algo falla, se deja todo como estaba.
//! 3. Se conservan los mundos (`saves/`), `options.txt`, `servers.dat`, los mods que añadió el
//!    usuario y los que desactivó. Un archivo del modpack que el usuario cambió no se borra.
//!    La configuración que trae el modpack (`config/`…) sí se reemplaza por la de la versión nueva.
//! 4. Al final se actualiza el perfil (versión de Minecraft y loader).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use kero_addons::Api;
use kero_minecraft::{Cancel, Fetcher, McError, McErrorCode};
use serde::{Deserialize, Serialize};

use crate::manual::{self, sha1_of};
use crate::{
    bad, cf_recipe, download_all, download_pack, extract_prefix, mrpack_recipe, progress, safe_rel,
    Manual, PackStatus, Recipe, Source, UpdateRequest,
};

/// Archivo con el origen del modpack, dentro de la carpeta del perfil.
pub const ORIGIN_FILE: &str = ".kero-modpack.json";

/// Un archivo que puso el modpack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedFile {
    /// Ruta relativa al perfil, con `/`.
    pub path: String,
    pub sha1: String,
}

/// De qué modpack viene un perfil.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackOrigin {
    pub source: Source,
    pub pack_id: String,
    pub version_id: String,
    #[serde(default)]
    pub version_name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    /// Archivos que el modpack baja (mods, paquetes de recursos…).
    #[serde(default)]
    pub files: Vec<OwnedFile>,
    /// Archivos que el modpack trae dentro (su configuración).
    #[serde(default)]
    pub overrides: Vec<String>,
}

impl PackOrigin {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        source: Source,
        pack_id: &str,
        version_id: &str,
        version_name: &str,
        title: &str,
        icon_url: Option<String>,
        recipe: &Recipe,
        overrides: Vec<String>,
    ) -> Self {
        Self {
            source,
            pack_id: pack_id.to_owned(),
            version_id: version_id.to_owned(),
            version_name: version_name.to_owned(),
            title: title.to_owned(),
            icon_url,
            files: recipe
                .files
                .iter()
                .map(|e| OwnedFile {
                    path: e.path.to_string_lossy().replace('\\', "/"),
                    sha1: e.sha1.clone(),
                })
                .collect(),
            overrides,
        }
    }

    pub fn load(game_dir: &Path) -> Option<Self> {
        let b = fs::read(game_dir.join(ORIGIN_FILE)).ok()?;
        let o: Self = serde_json::from_slice(&b).ok()?;
        (!o.pack_id.is_empty() && !o.version_id.is_empty()).then_some(o)
    }

    pub(crate) fn save(&self, game_dir: &Path) -> Result<(), McError> {
        let text = serde_json::to_vec_pretty(self)
            .map_err(|e| McError::new(McErrorCode::Io, e.to_string()))?;
        fs::write(game_dir.join(ORIGIN_FILE), text)
            .map_err(|e| McError::io("No se pudo guardar el origen del modpack", &e))
    }
}

/// Un perfil creado desde un modpack (para «Tus modpacks»).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPack {
    pub profile_id: String,
    pub profile_name: String,
    pub source: Source,
    pub pack_id: String,
    pub version_id: String,
    pub version_name: String,
    pub title: String,
    pub icon_url: Option<String>,
}

/// Perfil y su carpeta, leídos de `perfiles.json` (nunca una ruta que mande la interfaz).
fn find_profile(
    data_folder: &Path,
    profile_id: &str,
) -> Result<(kero_storage::StoredProfile, PathBuf), McError> {
    let not_found = || McError::new(McErrorCode::ProfileNotFound, "El perfil ya no existe.");
    let store = kero_legacy::store::load_wpf(data_folder)
        .map_err(|e| McError::new(McErrorCode::Io, e.to_string()))?;
    let p = store
        .state
        .profiles
        .into_iter()
        .find(|p| p.id == profile_id)
        .ok_or_else(not_found)?;
    let dir = PathBuf::from(&p.game_dir.path);
    if !dir.is_absolute() || !dir.is_dir() {
        return Err(not_found());
    }
    Ok((p, dir))
}

/// Nombre del perfil (para el aviso de progreso).
pub fn profile_title(data_folder: &Path, profile_id: &str) -> Result<String, McError> {
    find_profile(data_folder, profile_id).map(|(p, _)| p.name)
}

/// De qué modpack viene un perfil. Error si no lo guarda (creado antes de existir esto, o a mano).
pub fn origin_of(data_folder: &Path, profile_id: &str) -> Result<PackOrigin, McError> {
    let (_, dir) = find_profile(data_folder, profile_id)?;
    PackOrigin::load(&dir).ok_or_else(|| {
        bad("Este perfil no guarda de qué modpack viene: no se puede cambiar de versión. Instálalo de nuevo desde Modpacks.")
    })
}

/// Perfiles creados desde un modpack que se pueden cambiar de versión.
pub fn installed(data_folder: &Path) -> Vec<InstalledPack> {
    let Ok(store) = kero_legacy::store::load_wpf(data_folder) else {
        return vec![];
    };
    store
        .state
        .profiles
        .into_iter()
        .filter_map(|p| {
            let dir = PathBuf::from(&p.game_dir.path);
            if !dir.is_absolute() {
                return None;
            }
            let o = PackOrigin::load(&dir)?;
            Some(InstalledPack {
                profile_id: p.id,
                profile_name: p.name,
                source: o.source,
                pack_id: o.pack_id,
                version_id: o.version_id,
                version_name: o.version_name,
                title: o.title,
                icon_url: o.icon_url.filter(|u| u.starts_with("https://")),
            })
        })
        .collect()
}

/// Cambia de versión el modpack de un perfil. Devuelve (id del perfil, nombre, archivos a mano).
pub fn update(
    data_folder: &Path,
    req: &UpdateRequest,
    api: &dyn Api,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
    status: &Mutex<PackStatus>,
) -> Result<(String, String, Vec<Manual>), McError> {
    let (profile, dir) = find_profile(data_folder, &req.profile_id)?;
    let origin = origin_of(data_folder, &req.profile_id)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let zip_path = dir.join(format!(".kero-update-{stamp}.zip"));
    let staging = dir.join(format!(".kero-update-{stamp}"));
    let backup = dir.join(format!(".kero-backup-{stamp}"));
    let result = (|| {
        // 1. El paquete nuevo y su receta.
        let mut zip = download_pack(
            api,
            origin.source,
            &origin.pack_id,
            &req.version_id,
            &zip_path,
            fetcher,
            cancel,
            status,
        )?;
        let recipe = match origin.source {
            Source::Modrinth => mrpack_recipe(&mut zip)?,
            Source::Curseforge => cf_recipe(api, &mut zip)?,
        };
        fs::create_dir_all(&staging).map_err(|e| McError::io("No se pudo crear la carpeta", &e))?;
        let mut extracted = Vec::new();
        for prefix in &recipe.overrides {
            extracted.extend(extract_prefix(&mut zip, prefix, &staging)?);
        }
        drop(zip);
        cancel.check()?;

        // 2. Archivos nuevos (lo que ya está, se copia).
        let manual = download_all(&recipe.files, &staging, Some(&dir), fetcher, cancel, status)?;
        cancel.check()?;

        // 3. Cambiar los archivos. A partir de aquí ya no se cancela.
        progress(status, "finishing", 0, 0);
        let journal = apply(&dir, &staging, &backup, &origin, &recipe)?;

        // 4. El perfil, con la versión de Minecraft y el loader nuevos.
        let pid = profile.id.clone();
        let saved = kero_play::update_store(data_folder, |s| {
            let Some(p) = s.profiles.iter_mut().find(|p| p.id == pid) else {
                return false;
            };
            p.minecraft_version = recipe.minecraft.clone();
            p.loader = recipe.loader.clone();
            p.loader_version = recipe.loader_version.clone();
            true
        });
        if let Err(e) = saved {
            journal.rollback(&dir, &backup);
            return Err(McError::new(
                McErrorCode::Io,
                format!("No se pudo guardar el perfil del modpack: {e}"),
            ));
        }
        let _ = manual::save(&dir, &manual);
        let _ = PackOrigin::new(
            origin.source,
            &origin.pack_id,
            &req.version_id,
            &req.version_name,
            &origin.title,
            origin.icon_url.clone(),
            &recipe,
            extracted,
        )
        .save(&dir);
        Ok((profile.id.clone(), profile.name.clone(), manual))
    })();
    let _ = fs::remove_file(&zip_path);
    let _ = fs::remove_dir_all(&staging);
    let _ = fs::remove_dir_all(&backup);
    result
}

/// Lo que no se pisa aunque el modpack lo traiga: lo del jugador.
fn keep_users(rel: &str) -> bool {
    rel == "options.txt"
        || rel == "servers.dat"
        || rel == "optionsof.txt"
        || rel.starts_with("saves/")
}

/// Cambios hechos, para deshacerlos si algo falla.
#[derive(Default)]
struct Journal {
    /// Archivos nuevos puestos en el perfil (ruta relativa).
    placed: Vec<String>,
    /// Archivos del perfil movidos a la copia (ruta relativa).
    saved: Vec<String>,
}

impl Journal {
    fn rollback(&self, dir: &Path, backup: &Path) {
        for rel in self.placed.iter().rev() {
            let _ = fs::remove_file(dir.join(rel));
        }
        for rel in self.saved.iter().rev() {
            let to = dir.join(rel);
            if let Some(p) = to.parent() {
                let _ = fs::create_dir_all(p);
            }
            let _ = fs::rename(backup.join(rel), to);
        }
    }
}

fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(p) = to.parent() {
        fs::create_dir_all(p)?;
    }
    fs::rename(from, to)
}

fn apply(
    dir: &Path,
    staging: &Path,
    backup: &Path,
    origin: &PackOrigin,
    recipe: &Recipe,
) -> Result<Journal, McError> {
    let mut j = Journal::default();
    let r = (|| {
        let new_paths: BTreeSet<String> = recipe
            .files
            .iter()
            .map(|e| e.path.to_string_lossy().replace('\\', "/"))
            .collect();
        // Mods del modpack que ya no están en la versión nueva: fuera, si el usuario no los cambió
        // (activados o desactivados).
        for old in &origin.files {
            if new_paths.contains(&old.path) || old.sha1.len() != 40 {
                continue;
            }
            let Some(rel) = safe_rel(&old.path) else {
                continue;
            };
            let rel = rel.to_string_lossy().replace('\\', "/");
            for candidate in [rel.clone(), format!("{rel}.disabled")] {
                let live = dir.join(&candidate);
                if live.is_file() && sha1_of(&live).as_deref() == Some(old.sha1.as_str()) {
                    move_file(&live, &backup.join(&candidate)).map_err(|e| {
                        McError::io("No se pudo quitar un archivo de la versión anterior", &e)
                    })?;
                    j.saved.push(candidate);
                }
            }
        }
        // Archivos de la versión nueva.
        for rel in walk(staging) {
            let target = dir.join(&rel);
            if target.exists() && keep_users(&rel) {
                continue;
            }
            let disabled = dir.join(format!("{rel}.disabled"));
            if !target.exists()
                && disabled.is_file()
                && sha1_of(&disabled) == sha1_of(&staging.join(&rel))
            {
                // El usuario lo tenía desactivado: sigue desactivado.
                continue;
            }
            if target.is_file() {
                move_file(&target, &backup.join(&rel))
                    .map_err(|e| McError::io("No se pudo reemplazar un archivo del modpack", &e))?;
                j.saved.push(rel.clone());
            } else if target.exists() {
                return Err(bad(format!(
                    "{rel} es una carpeta en el perfil: no se puede reemplazar."
                )));
            }
            move_file(&staging.join(&rel), &target)
                .map_err(|e| McError::io("No se pudo reemplazar un archivo del modpack", &e))?;
            j.placed.push(rel);
        }
        Ok(())
    })();
    match r {
        Ok(()) => Ok(j),
        Err(e) => {
            j.rollback(dir, backup);
            Err(e)
        }
    }
}

/// Archivos (rutas relativas con `/`) dentro de `root`, sin seguir enlaces.
fn walk(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let Ok(rd) = fs::read_dir(root.join(&rel)) else {
            continue;
        };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let child = rel.join(e.file_name());
            if ft.is_dir() {
                stack.push(child);
            } else if ft.is_file() {
                out.push(child.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}
