//! Modpacks: buscar en Modrinth o CurseForge, ver versiones e instalar en segundo plano creando su
//! perfil (ver `kero_modpacks`). El avance se consulta con `modpacks_status`.

use std::sync::Arc;

use kero_addons::curseforge::{self, CurseHttp};
use kero_addons::{Api, ModrinthHttp};
use kero_minecraft::{HttpFetcher, McError, McErrorCode};
use kero_modpacks::describe::PackDetails;
use kero_modpacks::manual::{self, Collected};
use kero_modpacks::{InstallRequest, Manual, Pack, PackSession, PackStatus, PackVersion, Source};
use tauri::{Manager, Runtime, State};

use crate::Library;

#[derive(Default)]
pub struct Modpacks(pub PackSession);

fn api(src: Source) -> Result<Box<dyn Api>, McError> {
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

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, McError> + Send + 'static,
) -> Result<T, McError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| McError::new(McErrorCode::Io, "La operación terminó de forma inesperada."))?
}

#[tauri::command]
pub async fn modpacks_search(
    source: Source,
    query: String,
    offset: u32,
) -> Result<Vec<Pack>, McError> {
    let api = api(source)?;
    blocking(move || kero_modpacks::search(api.as_ref(), source, &query, offset)).await
}

#[tauri::command]
pub async fn modpacks_versions(
    source: Source,
    pack_id: String,
) -> Result<Vec<PackVersion>, McError> {
    let api = api(source)?;
    blocking(move || kero_modpacks::versions(api.as_ref(), source, &pack_id)).await
}

/// Empieza a instalar. Crea `Instances/<Nombre>` y su perfil al terminar.
#[tauri::command]
pub fn modpacks_install<R: Runtime>(
    app: tauri::AppHandle<R>,
    source: Source,
    pack_id: String,
    version_id: String,
    title: String,
    icon_url: Option<String>,
) -> Result<PackStatus, McError> {
    let folder = app
        .state::<Library>()
        .0
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| {
            McError::new(
                McErrorCode::ProfileNotFound,
                "Elige primero la carpeta .TecniLauncher en Jugar.",
            )
        })?;
    let api = api(source)?;
    app.state::<Modpacks>().0.start(
        folder,
        InstallRequest {
            source,
            pack_id,
            version_id,
            title,
            icon_url: icon_url.filter(|u| u.starts_with("https://")),
            memory_mb: Some(crate::options::default_memory(&app.state::<crate::Prefs>())),
            game_options: crate::options::game_options(&app.state::<crate::Prefs>()),
        },
        api,
        Arc::new(HttpFetcher::new()),
    )
}

/// Descripción completa (en bloques seguros, ver `kero_modpacks::describe`) y galería.
#[tauri::command]
pub async fn modpacks_details(source: Source, pack_id: String) -> Result<PackDetails, McError> {
    let api = api(source)?;
    blocking(move || kero_modpacks::describe::details(api.as_ref(), source, &pack_id)).await
}

/// Abre en el navegador un enlace de la descripción. Solo `https://`.
#[tauri::command]
pub fn modpacks_open_link(url: String) -> Result<(), McError> {
    if !kero_modpacks::describe::link_ok(&url) {
        return Err(McError::new(McErrorCode::NotPlayable, "Ese enlace no se puede abrir."));
    }
    crate::personal::open_url(&url)
}

#[tauri::command]
pub fn modpacks_status(m: State<'_, Modpacks>) -> PackStatus {
    m.0.status()
}

#[tauri::command]
pub fn modpacks_cancel(m: State<'_, Modpacks>) -> PackStatus {
    m.0.cancel()
}

// --- Archivos que el modpack no pudo bajar (descarga bloqueada en CurseForge) -------------------

/// Carpeta del perfil, leída de `perfiles.json` (nunca una ruta que mande la interfaz).
fn profile_dir<R: Runtime>(app: &tauri::AppHandle<R>, profile_id: &str) -> Result<std::path::PathBuf, McError> {
    let not_found = || McError::new(McErrorCode::ProfileNotFound, "El perfil ya no existe.");
    let folder = app.state::<Library>().0.lock().unwrap().clone().ok_or_else(not_found)?;
    let store = kero_legacy::store::load_wpf(&folder).map_err(|e| McError::new(McErrorCode::Io, e.to_string()))?;
    let p = store.state.profiles.iter().find(|p| p.id == profile_id).ok_or_else(not_found)?;
    let dir = std::path::PathBuf::from(&p.game_dir.path);
    if !dir.is_absolute() || !dir.is_dir() {
        return Err(not_found());
    }
    Ok(dir)
}

/// Lo que le falta a un perfil creado desde un modpack.
#[tauri::command]
pub fn modpacks_missing<R: Runtime>(app: tauri::AppHandle<R>, profile_id: String) -> Result<Vec<Manual>, McError> {
    Ok(manual::pending(&profile_dir(&app, &profile_id)?))
}

/// Abre en el navegador la página de un archivo que falta. La dirección sale de la lista guardada
/// del perfil y solo puede ser de CurseForge.
#[tauri::command]
pub fn modpacks_open_page<R: Runtime>(app: tauri::AppHandle<R>, profile_id: String, sha1: String) -> Result<(), McError> {
    let wanted = manual::pending(&profile_dir(&app, &profile_id)?);
    let url = wanted
        .iter()
        .find(|m| m.sha1 == sha1)
        .and_then(|m| m.url.clone())
        .filter(|u| manual::page_ok(u))
        .ok_or_else(|| McError::new(McErrorCode::NotPlayable, "No hay página para ese archivo."))?;
    crate::personal::open_url(&url)
}

/// «Listo»: busca en Descargas (y, si `pick`, en otra carpeta elegida) los archivos que faltan y
/// copia a la carpeta del perfil los que coinciden por hash. No toca la carpeta buscada.
#[tauri::command]
pub async fn modpacks_collect<R: Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::WebviewWindow<R>,
    profile_id: String,
    pick: bool,
) -> Result<Option<Collected>, McError> {
    let dir = profile_dir(&app, &profile_id)?;
    let mut dirs = Vec::new();
    if pick {
        match crate::pick_folder(&window, "Elige la carpeta donde bajaste los archivos").await {
            Some(p) => dirs.push(p),
            None => return Ok(None),
        }
    }
    if let Ok(d) = app.path().download_dir() {
        dirs.push(d);
    }
    blocking(move || manual::collect(&dir, &dirs)).await.map(Some)
}
