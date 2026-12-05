// Sin consola extra en las compilaciones de publicación de Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Shell Tauri de KeroLauncher Next.
//!
//! La interfaz nunca envía rutas: las carpetas se eligen con el diálogo nativo, que se abre desde
//! Rust, y se guardan aquí. Los comandos de lectura solo leen esas carpetas.
//!
//! La única escritura es la del asistente de importación (`import_apply`). El plan autorizado vive
//! en `kero_wizard::ImportWizard`: la interfaz solo recibe una vista y un token de un solo uso, y
//! no puede cambiar el origen, el destino ni el contenido del plan.

use std::path::PathBuf;
use std::sync::Mutex;

use kero_view::{library_view, LegacyPreviewView, LibraryView, ViewError};
use kero_wizard::{
    run_apply, ApplyOptions, ApplyResultView, DestView, ImportWizard, PlanView, WizardError,
    WizardErrorCode,
};
use tauri::{Manager, Runtime, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

/// Carpeta de Jugar elegida en esta sesión. Nada se recuerda entre ejecuciones.
#[derive(Default)]
struct Library(Mutex<Option<PathBuf>>);

/// Sesión del asistente de importación.
#[derive(Default)]
struct Wizard(Mutex<ImportWizard>);

/// Abre el diálogo nativo de carpetas. `None` si el usuario cancela.
async fn pick_folder<R: Runtime>(window: &WebviewWindow<R>, title: &str) -> Option<PathBuf> {
    let builder = window.dialog().file().set_title(title).set_parent(window);
    tauri::async_runtime::spawn_blocking(move || builder.blocking_pick_folder())
        .await
        .ok()
        .flatten()
        .and_then(|p| p.into_path().ok())
}

fn internal(message: &str) -> WizardError {
    WizardError {
        code: WizardErrorCode::Io,
        message: message.to_owned(),
        checked_state: None,
        recovery: Vec::new(),
    }
}

// --- Jugar (solo lectura) ----------------------------------------------------------------------

#[tauri::command]
async fn choose_library_folder<R: Runtime>(
    window: WebviewWindow<R>,
    library: State<'_, Library>,
) -> Result<Option<LibraryView>, ViewError> {
    let Some(path) = pick_folder(&window, "Elige la carpeta de datos de KeroLauncher Next").await
    else {
        return Ok(None);
    };
    *library.0.lock().unwrap() = Some(path.clone());
    library_view(&path).map(Some)
}

#[tauri::command]
fn reload_library(library: State<'_, Library>) -> Result<Option<LibraryView>, ViewError> {
    let path = library.0.lock().unwrap().clone();
    path.map(|p| library_view(&p)).transpose()
}

// --- Asistente de importación ------------------------------------------------------------------

/// Empieza o termina el asistente: olvida origen, destino y plan. Falla si se está guardando.
#[tauri::command]
fn import_reset(wizard: State<'_, Wizard>) -> Result<(), WizardError> {
    wizard.0.lock().unwrap().reset()
}

/// Cancela antes de aplicar: anula el plan pendiente. No escribe nada.
#[tauri::command]
fn import_cancel(wizard: State<'_, Wizard>) -> Result<(), WizardError> {
    wizard.0.lock().unwrap().cancel()
}

#[tauri::command]
async fn import_choose_source<R: Runtime>(
    window: WebviewWindow<R>,
    wizard: State<'_, Wizard>,
) -> Result<Option<LegacyPreviewView>, WizardError> {
    let Some(path) = pick_folder(
        &window,
        "Elige la carpeta del launcher antiguo (.TecniLauncher)",
    )
    .await
    else {
        return Ok(None);
    };
    wizard.0.lock().unwrap().set_source(&path).map(Some)
}

#[tauri::command]
async fn import_choose_dest<R: Runtime>(
    window: WebviewWindow<R>,
    wizard: State<'_, Wizard>,
) -> Result<Option<DestView>, WizardError> {
    let Some(path) = pick_folder(&window, "Elige la carpeta de datos de KeroLauncher Next").await
    else {
        return Ok(None);
    };
    wizard.0.lock().unwrap().set_dest(&path).map(Some)
}

/// Calcula el plan para la selección. No escribe nada.
#[tauri::command]
async fn import_prepare<R: Runtime>(
    app: tauri::AppHandle<R>,
    profile_ids: Vec<String>,
    settings: bool,
) -> Result<PlanView, WizardError> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Wizard>()
            .0
            .lock()
            .unwrap()
            .prepare(profile_ids, settings)
    })
    .await
    .map_err(|_| internal("no se pudo preparar el plan"))?
}

/// Aplica el plan del token. El plan se retira de la sesión antes de escribir: un segundo envío
/// recibe `busy` o `plan_expired` y no escribe nada.
#[tauri::command]
async fn import_apply<R: Runtime>(
    app: tauri::AppHandle<R>,
    token: String,
) -> Result<ApplyResultView, WizardError> {
    tauri::async_runtime::spawn_blocking(move || {
        let wizard = app.state::<Wizard>();
        // Comprobaciones y retirada del plan con la sesión bloqueada.
        let ticket = wizard.0.lock().unwrap().begin_apply(&token)?;
        let dest = ticket.dest().to_path_buf();
        // La escritura se hace sin bloquear la sesión, para que otro envío vea «ocupado».
        let result = run_apply(ticket, &ApplyOptions::default());
        wizard.0.lock().unwrap().finish_apply(&dest, &result);
        result
    })
    .await
    .map_err(|_| {
        internal(
            "la importación terminó de forma inesperada; abre el destino en Jugar para \
             comprobar qué se guardó",
        )
    })?
}

/// Abre en Jugar el destino de la última importación guardada y lo vuelve a leer.
#[tauri::command]
fn import_open_in_play(
    wizard: State<'_, Wizard>,
    library: State<'_, Library>,
) -> Result<Option<LibraryView>, ViewError> {
    let Some(dest) = wizard.0.lock().unwrap().imported_dest().map(PathBuf::from) else {
        return Ok(None);
    };
    *library.0.lock().unwrap() = Some(dest.clone());
    library_view(&dest).map(Some)
}

/// Comandos y estado de la app (también lo usan las pruebas con el runtime simulado).
fn builder<R: Runtime>(base: tauri::Builder<R>) -> tauri::Builder<R> {
    base.manage(Library::default())
        .manage(Wizard::default())
        .invoke_handler(tauri::generate_handler![
            choose_library_folder,
            reload_library,
            import_reset,
            import_cancel,
            import_choose_source,
            import_choose_dest,
            import_prepare,
            import_apply,
            import_open_in_play
        ])
}

/// Configuración y permisos de la app. `generate_context!` se expande una sola vez en todo el
/// binario: en macOS incrusta `Info.plist` como símbolo y dos expansiones chocan al enlazar las
/// pruebas.
fn context<R: Runtime>() -> tauri::Context<R> {
    tauri::generate_context!()
}

fn main() {
    builder(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .run(context())
        .expect("error al iniciar KeroLauncher Next");
}

#[cfg(test)]
mod tests;
