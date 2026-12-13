//! Modpacks: buscar en Modrinth o CurseForge, ver versiones e instalar en segundo plano creando su
//! perfil (ver `kero_modpacks`). El avance se consulta con `modpacks_status`.

use std::sync::Arc;

use kero_addons::curseforge::{self, CurseHttp};
use kero_addons::{Api, ModrinthHttp};
use kero_minecraft::{HttpFetcher, McError, McErrorCode};
use kero_modpacks::{InstallRequest, Pack, PackSession, PackStatus, PackVersion, Source};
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

#[tauri::command]
pub fn modpacks_status(m: State<'_, Modpacks>) -> PackStatus {
    m.0.status()
}

#[tauri::command]
pub fn modpacks_cancel(m: State<'_, Modpacks>) -> PackStatus {
    m.0.cancel()
}
