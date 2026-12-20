//! KeroClient: lista oficial, quién ve cada cliente, RAM por cliente y jugar (ver `kero_client`).

use std::sync::Mutex;

use kero_client::{Client, INSTANCES_DIR};
use kero_minecraft::{Cancel, HttpFetcher, McError, McErrorCode};
use kero_play::{FixedRun, PlayStatus};
use kero_storage::StoredLoader;
use serde::Serialize;
use tauri::{Manager, Runtime};

use crate::accounts::{Accounts, Active};
use crate::{play_config, Library, Play};

/// Última lista descargada (Jugar usa esta, no la vuelve a bajar) y cuándo se bajó.
#[derive(Default)]
pub struct Clients(pub Mutex<Vec<Client>>, pub Mutex<Option<std::time::Instant>>);

/// Como el WPF: la lista se vuelve a pedir si tiene más de 10 minutos.
const LIST_MAX_AGE: std::time::Duration = std::time::Duration::from_secs(600);

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ClientView {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub icon: String,
    pub mods: Vec<String>,
    pub minecraft_version: String,
    pub loader: String,
    pub event: bool,
    /// `""` si no está instalado.
    pub installed_version: String,
    pub ram_gb: f64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ClientsView {
    pub pvp: Vec<ClientView>,
    pub events: Vec<ClientView>,
    /// Versión PvP elegida la última vez (`Data/tecniclient_pvp.txt`).
    pub selected_pvp: Option<String>,
}

fn folder<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<std::path::PathBuf, McError> {
    app.state::<Library>()
        .0
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| {
            McError::new(
                McErrorCode::ProfileNotFound,
                "Elige primero la carpeta .TecniLauncher en Jugar.",
            )
        })
}

/// Nick y si la cuenta está verificada (Microsoft o TecniStudio), como `CuentaParaEventos` del WPF.
fn who<R: Runtime>(app: &tauri::AppHandle<R>, data: &std::path::Path) -> (String, bool) {
    let v = app.state::<Accounts>().view();
    match v.active {
        Active::Microsoft => (v.microsoft.map(|a| a.name).unwrap_or_default(), true),
        Active::Tecnistudio => (v.tecnistudio.map(|a| a.name).unwrap_or_default(), true),
        Active::Offline => (
            kero_legacy::store::load_wpf(data)
                .ok()
                .and_then(|l| kero_play::saved_offline_name(&l.state))
                .unwrap_or_default(),
            false,
        ),
    }
}

/// Lista de clientes que puede ver la cuenta en uso. `refresh`: volver a descargarla.
pub fn view_for<R: Runtime>(
    app: &tauri::AppHandle<R>,
    list: Vec<Client>,
) -> Result<ClientsView, McError> {
    let data = folder(app)?;
    let (nick, verified) = who(app, &data);
    let ram = kero_client::load_ram(&data);
    let mut out = ClientsView {
        pvp: vec![],
        events: vec![],
        selected_pvp: kero_client::load_pvp(&data),
    };
    for c in list.into_iter().filter(|c| c.visible_to(&nick, verified)) {
        let v = ClientView {
            installed_version: kero_client::installed_version(&data, &c.id),
            ram_gb: ram.get(&c.id).copied().unwrap_or(4.0).clamp(1.0, 16.0),
            event: c.is_event(),
            id: c.id,
            name: c.name,
            version: c.version,
            description: c.description,
            icon: c.icon,
            mods: c.mods,
            minecraft_version: c.minecraft_version,
            loader: c.loader,
        };
        if v.event {
            out.events.push(v)
        } else {
            out.pvp.push(v)
        }
    }
    Ok(out)
}

#[tauri::command]
pub async fn client_list<R: Runtime>(
    app: tauri::AppHandle<R>,
    refresh: bool,
) -> Result<ClientsView, McError> {
    folder(&app)?;
    let cached = app.state::<Clients>().0.lock().unwrap().clone();
    let old = app.state::<Clients>().1.lock().unwrap().is_none_or(|t| t.elapsed() > LIST_MAX_AGE);
    let list = if refresh || cached.is_empty() || old {
        let got = tauri::async_runtime::spawn_blocking(|| {
            kero_client::fetch_list(&HttpFetcher::new(), &Cancel::new())
        })
        .await
        .map_err(|_| McError::new(McErrorCode::Io, "No se pudo leer la lista."))?;
        match got {
            Ok(list) => {
                *app.state::<Clients>().0.lock().unwrap() = list.clone();
                *app.state::<Clients>().1.lock().unwrap() = Some(std::time::Instant::now());
                list
            }
            // Sin internet, la lista vieja sigue sirviendo para jugar a lo ya instalado.
            Err(_) if !cached.is_empty() && !refresh => cached,
            Err(e) => return Err(e),
        }
    } else {
        cached
    };
    view_for(&app, list)
}

#[tauri::command]
pub fn client_set_ram<R: Runtime>(
    app: tauri::AppHandle<R>,
    client_id: String,
    gb: f64,
) -> Result<(), McError> {
    kero_client::save_ram(&folder(&app)?, &client_id, gb)
}

#[tauri::command]
pub fn client_set_pvp<R: Runtime>(app: tauri::AppHandle<R>, client_id: String) -> Result<(), McError> {
    kero_client::save_pvp(&folder(&app)?, &client_id)
}

fn loader(name: &str) -> Result<StoredLoader, McError> {
    Ok(match name.trim().to_ascii_lowercase().as_str() {
        "" | "vanilla" => StoredLoader::Vanilla,
        "fabric" => StoredLoader::Fabric,
        "quilt" => StoredLoader::Quilt,
        "forge" => StoredLoader::Forge,
        "neoforge" => StoredLoader::NeoForge,
        other => {
            return Err(McError::new(
                McErrorCode::NotPlayable,
                format!("Next aún no sabe jugar con el loader «{other}»."),
            ))
        }
    })
}

/// Instala o actualiza el cliente (si hace falta) y lo abre con la cuenta en uso. El estado se
/// consulta con `play_status` (el id es `keroclient:<id>`).
#[tauri::command]
pub async fn client_play<R: Runtime>(
    app: tauri::AppHandle<R>,
    client_id: String,
) -> Result<PlayStatus, McError> {
    let data = folder(&app)?;
    let client = app
        .state::<Clients>()
        .0
        .lock()
        .unwrap()
        .iter()
        .find(|c| c.id == client_id)
        .cloned()
        .ok_or_else(|| {
            McError::new(
                McErrorCode::ProfileNotFound,
                "Ese cliente ya no está en la lista.",
            )
        })?;
    let (nick, verified) = who(&app, &data);
    if !client.visible_to(&nick, verified) {
        return Err(McError::new(
            McErrorCode::NotPlayable,
            "Este cliente no está disponible para tu cuenta.",
        ));
    }
    let loader = loader(&client.loader)?;
    let game_dir = data.join(INSTANCES_DIR).join(&client.id);
    kero_client::instance_dir(&data, &client.id)?;
    let gb = kero_client::load_ram(&data)
        .get(&client.id)
        .copied()
        .unwrap_or(4.0)
        .clamp(1.0, 16.0);

    let handle = app.clone();
    let account =
        tauri::async_runtime::spawn_blocking(move || handle.state::<Accounts>().for_play())
            .await
            .map_err(|_| McError::new(McErrorCode::Io, "No se pudo preparar la cuenta."))?
            .map_err(|e| {
                McError::new(
                    McErrorCode::NotPlayable,
                    format!(
                        "No se pudo usar tu cuenta: {} Puedes elegir otra en Ajustes › Cuenta.",
                        e.message
                    ),
                )
            })?;
    let config = play_config()?;
    let fetcher = config.fetcher.clone();
    let prep_data = data.clone();
    let prep_client = client.clone();
    let run = FixedRun {
        id: format!("keroclient:{}", client.id),
        name: client.name.clone(),
        minecraft_version: client.minecraft_version.clone(),
        loader,
        loader_version: Some(client.loader_version.clone()).filter(|v| !v.trim().is_empty()),
        memory_mb: Some((gb * 1024.0) as u32),
        game_dir,
        prepare: Box::new(move |cancel, progress| {
            kero_client::ensure_installed(
                &prep_data,
                &prep_client,
                fetcher.as_ref(),
                cancel,
                progress,
            )
            .map(|_| ())
        }),
    };
    app.state::<Play>()
        .0
        .start_fixed(&data, run, account, config)
}
