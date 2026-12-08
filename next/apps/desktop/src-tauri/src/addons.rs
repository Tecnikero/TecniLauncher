//! Complementos (fase A: Modrinth): buscar, instalar y gestionar mods, texturas y shaders en la
//! carpeta de un perfil (ver `kero_addons`).

use std::path::PathBuf;

use kero_addons::curseforge::{self, CurseHttp};
use kero_addons::{Api, Hit, InstallReport, Kind, ModrinthHttp, Source, Target};
use kero_minecraft::{Cancel, HttpFetcher, McError, McErrorCode};
use kero_storage::StoredLoader;
use serde::Serialize;
use tauri::{Manager, Runtime};

use crate::Library;

struct Ctx {
    minecraft: String,
    loader: Option<String>,
    game_dir: PathBuf,
}

impl Ctx {
    fn target(&self, kind: Kind) -> Target<'_> {
        Target {
            kind,
            minecraft: &self.minecraft,
            loader: self.loader.as_deref(),
        }
    }
}

fn ctx<R: Runtime>(app: &tauri::AppHandle<R>, profile_id: &str) -> Result<Ctx, McError> {
    let not_found = || McError::new(McErrorCode::ProfileNotFound, "El perfil ya no existe.");
    let folder = app
        .state::<Library>()
        .0
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(not_found)?;
    let store = kero_legacy::store::load_wpf(&folder)
        .map_err(|e| McError::new(McErrorCode::Io, e.to_string()))?;
    let p = store
        .state
        .profiles
        .iter()
        .find(|p| p.id == profile_id)
        .ok_or_else(not_found)?;
    let game_dir = PathBuf::from(&p.game_dir.path);
    if !game_dir.is_absolute() {
        return Err(McError::new(
            McErrorCode::NotPlayable,
            "La carpeta del perfil no es una ruta válida en este equipo.",
        ));
    }
    let loader = match &p.loader {
        StoredLoader::Vanilla => None,
        StoredLoader::Fabric => Some("fabric".to_owned()),
        StoredLoader::Quilt => Some("quilt".to_owned()),
        StoredLoader::Forge => Some("forge".to_owned()),
        StoredLoader::NeoForge => Some("neoforge".to_owned()),
        StoredLoader::Unknown(s) => Some(s.to_ascii_lowercase()),
    };
    Ok(Ctx {
        minecraft: p.minecraft_version.clone(),
        loader,
        game_dir,
    })
}

pub(crate) fn api(src: Source) -> Result<Box<dyn Api>, McError> {
    match src {
        Source::Modrinth => Ok(Box::new(ModrinthHttp::new())),
        Source::Curseforge => CurseHttp::new(curseforge::API_KEY)
            .map(|a| Box::new(a) as Box<dyn Api>)
            .ok_or_else(|| {
                McError::new(
                    McErrorCode::NotPlayable,
                    "Esta compilación de Next no incluye la conexión con CurseForge.",
                )
            }),
    }
}

/// ¿Hay CurseForge en esta compilación?
#[tauri::command]
pub fn addons_sources() -> AddonSources {
    AddonSources {
        curseforge: curseforge::available(),
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AddonSources {
    pub curseforge: bool,
}

pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, McError> + Send + 'static,
) -> Result<T, McError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| McError::new(McErrorCode::Io, "La operación terminó de forma inesperada."))?
}

#[tauri::command]
pub async fn addons_search<R: Runtime>(
    app: tauri::AppHandle<R>,
    profile_id: String,
    source: Source,
    kind: Kind,
    query: String,
    category: Option<String>,
    offset: u32,
) -> Result<Vec<Hit>, McError> {
    let c = ctx(&app, &profile_id)?;
    let api = api(source)?;
    blocking(move || {
        kero_addons::search(
            api.as_ref(),
            source,
            &c.target(kind),
            &query,
            category.as_deref(),
            offset,
            30,
        )
    })
    .await
}

#[tauri::command]
pub async fn addons_install<R: Runtime>(
    app: tauri::AppHandle<R>,
    profile_id: String,
    source: Source,
    kind: Kind,
    project_id: String,
    // Versión elegida en «⋯» (si no, la mejor según Ajustes).
    version_id: Option<String>,
) -> Result<InstallReport, McError> {
    let c = ctx(&app, &profile_id)?;
    // Una carpeta nueva de Next se crea; una ruta de otro equipo (padre inexistente), no.
    if !c.game_dir.is_dir() && !c.game_dir.parent().map_or(false, |p| p.is_dir()) {
        return Err(McError::new(
            McErrorCode::NotPlayable,
            format!(
                "La carpeta de este perfil no existe en este equipo: {}",
                c.game_dir.display()
            ),
        ));
    }
    let api = api(source)?;
    // Ajustes › «Última versión aunque sea beta» (`PreferirUltimaVersion` del WPF).
    let prefer_latest = app
        .state::<Library>()
        .0
        .lock()
        .unwrap()
        .clone()
        .and_then(|f| kero_legacy::store::load_wpf(&f).ok())
        .and_then(|s| s.state.settings)
        .is_some_and(|s| s.prefer_latest_version);
    blocking(move || {
        let t = c.target(kind);
        let latest = if version_id.is_some() {
            version_id
        } else if prefer_latest {
            kero_addons::versions(api.as_ref(), source, &t, &project_id)
                .ok()
                .and_then(|l| l.first().map(|v| v.version_id.clone()))
        } else {
            None
        };
        kero_addons::install(
            api.as_ref(),
            source,
            &HttpFetcher::new(),
            &c.game_dir,
            &t,
            &project_id,
            latest.as_deref(),
            &Cancel::new(),
        )
    })
    .await
}

/// Versiones de un proyecto compatibles con el perfil (la más nueva primero), para «⋯».
#[tauri::command]
pub async fn addons_versions<R: Runtime>(
    app: tauri::AppHandle<R>,
    profile_id: String,
    source: Source,
    kind: Kind,
    project_id: String,
) -> Result<Vec<kero_addons::Version>, McError> {
    let c = ctx(&app, &profile_id)?;
    let api = api(source)?;
    blocking(move || kero_addons::versions(api.as_ref(), source, &c.target(kind), &project_id)).await
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InstalledView {
    pub file: String,
    /// Dónde se reconoció (o `None`).
    pub source: Option<Source>,
    pub enabled: bool,
    pub size: u64,
    pub project_id: Option<String>,
    pub title: Option<String>,
    pub icon_url: Option<String>,
}

/// Archivos instalados. Con `identify`, pregunta a Modrinth qué es cada uno (si falla la red, se
/// devuelven igualmente los archivos).
#[tauri::command]
pub async fn addons_installed<R: Runtime>(
    app: tauri::AppHandle<R>,
    profile_id: String,
    kind: Kind,
    identify: bool,
) -> Result<Vec<InstalledView>, McError> {
    let c = ctx(&app, &profile_id)?;
    if !c.game_dir.is_dir() {
        return Err(McError::new(
            McErrorCode::NotPlayable,
            format!(
                "La carpeta de este perfil no existe en este equipo: {}",
                c.game_dir.display()
            ),
        ));
    }
    blocking(move || {
        let files = kero_addons::list_installed(&c.game_dir, kind);
        // Primero Modrinth; lo que no conozca, CurseForge (si hay clave).
        let mut known: std::collections::BTreeMap<String, (Source, kero_addons::Known)> =
            Default::default();
        if identify {
            for (f, k) in kero_addons::identify(&ModrinthHttp::new(), &files).unwrap_or_default() {
                known.insert(f, (Source::Modrinth, k));
            }
            let rest: Vec<_> = files
                .iter()
                .filter(|f| !known.contains_key(&f.file))
                .cloned()
                .collect();
            if let (false, Ok(cf)) = (rest.is_empty(), api(Source::Curseforge)) {
                for (f, k) in curseforge::identify(cf.as_ref(), &rest).unwrap_or_default() {
                    known.insert(f, (Source::Curseforge, k));
                }
            }
        }
        Ok(files
            .into_iter()
            .map(|f| {
                let src = known.get(&f.file).map(|(s, _)| *s);
                let k = known.get(&f.file).map(|(_, k)| k);
                InstalledView {
                    source: src,
                    project_id: k.map(|k| k.project_id.clone()),
                    title: k.map(|k| k.title.clone()),
                    icon_url: k.and_then(|k| k.icon_url.clone()),
                    file: f.file,
                    enabled: f.enabled,
                    size: f.size,
                }
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub fn addons_set_enabled<R: Runtime>(
    app: tauri::AppHandle<R>,
    profile_id: String,
    kind: Kind,
    file: String,
    enabled: bool,
) -> Result<(), McError> {
    kero_addons::set_enabled(&ctx(&app, &profile_id)?.game_dir, kind, &file, enabled)
}

#[tauri::command]
pub fn addons_remove<R: Runtime>(
    app: tauri::AppHandle<R>,
    profile_id: String,
    kind: Kind,
    file: String,
) -> Result<(), McError> {
    kero_addons::remove(&ctx(&app, &profile_id)?.game_dir, kind, &file)
}

/// Un archivo instalado con una versión más nueva para este perfil.
#[derive(Serialize, serde::Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AddonUpdate {
    pub file: String,
    pub title: String,
    pub source: Source,
    pub project_id: String,
    pub version_id: String,
    pub version_name: String,
}

/// Como «Buscar actualizaciones» del WPF: reconoce cada archivo (Modrinth por sha1, CurseForge por
/// huella) y mira si hay una versión mejor para la versión de Minecraft y el loader del perfil.
#[tauri::command]
pub async fn addons_updates<R: Runtime>(
    app: tauri::AppHandle<R>,
    profile_id: String,
    kind: Kind,
) -> Result<Vec<AddonUpdate>, McError> {
    let c = ctx(&app, &profile_id)?;
    if !c.game_dir.is_dir() {
        return Ok(vec![]);
    }
    blocking(move || {
        let t = c.target(kind);
        let files: Vec<_> = kero_addons::list_installed(&c.game_dir, kind)
            .into_iter()
            .filter(|f| f.enabled)
            .collect();
        let mut found: Vec<(Source, String, kero_addons::Known)> = vec![];
        let mr = ModrinthHttp::new();
        let known = kero_addons::identify(&mr, &files)?;
        for (f, k) in &known {
            found.push((Source::Modrinth, f.clone(), k.clone()));
        }
        let rest: Vec<_> = files.iter().filter(|f| !known.contains_key(&f.file)).cloned().collect();
        if let (false, Ok(cf)) = (rest.is_empty(), api(Source::Curseforge)) {
            // Como el WPF, como mucho 60 consultas a CurseForge.
            for (f, k) in curseforge::identify(cf.as_ref(), &rest).unwrap_or_default().into_iter().take(60) {
                found.push((Source::Curseforge, f, k));
            }
        }
        let mut out = vec![];
        for (src, file, k) in found {
            let Ok(a) = api(src) else { continue };
            let Ok(list) = kero_addons::versions(a.as_ref(), src, &t, &k.project_id) else { continue };
            let Some(best) = kero_addons::choose(&list) else { continue };
            if best.version_id != k.version_id && best.filename != file {
                out.push(AddonUpdate {
                    file,
                    title: k.title.clone(),
                    source: src,
                    project_id: k.project_id.clone(),
                    version_id: best.version_id.clone(),
                    version_name: best.name.clone(),
                });
            }
        }
        out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        Ok(out)
    })
    .await
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateReport {
    pub updated: usize,
    pub failed: Vec<String>,
}

/// Instala cada versión nueva y, si bajó bien con otro nombre, borra el archivo viejo.
#[tauri::command]
pub async fn addons_apply_updates<R: Runtime>(
    app: tauri::AppHandle<R>,
    profile_id: String,
    kind: Kind,
    updates: Vec<AddonUpdate>,
) -> Result<UpdateReport, McError> {
    let c = ctx(&app, &profile_id)?;
    blocking(move || {
        let t = c.target(kind);
        let fetcher = HttpFetcher::new();
        let mut rep = UpdateReport { updated: 0, failed: vec![] };
        for u in updates {
            let r = api(u.source).and_then(|a| {
                kero_addons::install(
                    a.as_ref(),
                    u.source,
                    &fetcher,
                    &c.game_dir,
                    &t,
                    &u.project_id,
                    Some(&u.version_id),
                    &Cancel::new(),
                )
            });
            match r {
                Ok(i) if i.installed.first().is_some_and(|n| *n != u.file) => {
                    let _ = kero_addons::remove(&c.game_dir, kind, &u.file);
                    rep.updated += 1;
                }
                Ok(_) => rep.failed.push(u.title),
                Err(e) => rep.failed.push(format!("{} ({})", u.title, e.message)),
            }
        }
        Ok(rep)
    })
    .await
}
