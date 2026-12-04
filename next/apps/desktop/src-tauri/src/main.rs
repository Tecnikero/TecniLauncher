// Sin consola extra en las compilaciones de publicación de Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Shell Tauri de KeroLauncher Next (Fase 2A, solo lectura).
//!
//! La interfaz nunca envía rutas: elige una carpeta con el diálogo nativo, que se abre desde Rust.
//! La carpeta elegida se guarda aquí y los comandos de recarga leen solo esa carpeta.
//! No hay ningún comando que escriba: `kero-view` no expone escritura.

use std::path::PathBuf;
use std::sync::Mutex;

use kero_view::{legacy_preview_view, library_view, LegacyPreviewView, LibraryView, ViewError};
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

/// Carpetas elegidas por el usuario en esta sesión. Nada se recuerda entre ejecuciones.
#[derive(Default)]
struct Selections {
    library: Mutex<Option<PathBuf>>,
    legacy: Mutex<Option<PathBuf>>,
}

/// Abre el diálogo nativo de carpetas. `None` si el usuario cancela.
async fn pick_folder(window: &WebviewWindow, title: &str) -> Option<PathBuf> {
    let builder = window.dialog().file().set_title(title).set_parent(window);
    tauri::async_runtime::spawn_blocking(move || builder.blocking_pick_folder())
        .await
        .ok()
        .flatten()
        .and_then(|p| p.into_path().ok())
}

#[tauri::command]
async fn choose_library_folder(
    window: WebviewWindow,
    selections: State<'_, Selections>,
) -> Result<Option<LibraryView>, ViewError> {
    let Some(path) = pick_folder(&window, "Elige la carpeta de datos de KeroLauncher Next").await
    else {
        return Ok(None);
    };
    *selections.library.lock().unwrap() = Some(path.clone());
    library_view(&path).map(Some)
}

#[tauri::command]
fn reload_library(selections: State<'_, Selections>) -> Result<Option<LibraryView>, ViewError> {
    let path = selections.library.lock().unwrap().clone();
    path.map(|p| library_view(&p)).transpose()
}

#[tauri::command]
async fn choose_legacy_folder(
    window: WebviewWindow,
    selections: State<'_, Selections>,
) -> Result<Option<LegacyPreviewView>, ViewError> {
    let Some(path) = pick_folder(
        &window,
        "Elige la carpeta del launcher antiguo (.TecniLauncher)",
    )
    .await
    else {
        return Ok(None);
    };
    *selections.legacy.lock().unwrap() = Some(path.clone());
    legacy_preview_view(&path).map(Some)
}

#[tauri::command]
fn reload_legacy_preview(
    selections: State<'_, Selections>,
) -> Result<Option<LegacyPreviewView>, ViewError> {
    let path = selections.legacy.lock().unwrap().clone();
    path.map(|p| legacy_preview_view(&p)).transpose()
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Selections::default())
        .invoke_handler(tauri::generate_handler![
            choose_library_folder,
            reload_library,
            choose_legacy_folder,
            reload_legacy_preview
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar KeroLauncher Next");
}
