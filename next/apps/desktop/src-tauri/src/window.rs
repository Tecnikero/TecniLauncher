//! Barra de título propia en Windows (D11): la ventana va sin marco (`tauri.windows.conf.json`) y la
//! interfaz dibuja minimizar, maximizar y cerrar con estos comandos. En Linux y macOS se usa la
//! barra nativa. Cerrar pasa por lo mismo que la X nativa (`close::requested`).

use serde::Serialize;
use tauri::{Runtime, WebviewWindow};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowState {
    /// La interfaz tiene que dibujar la barra (solo Windows).
    pub custom: bool,
    pub maximized: bool,
    /// `windows`, `linux` o `macos`. En macOS Next es experimental.
    pub os: &'static str,
}

fn err(e: tauri::Error) -> String {
    e.to_string()
}

#[tauri::command]
pub fn window_state<R: Runtime>(window: WebviewWindow<R>) -> WindowState {
    WindowState {
        custom: cfg!(windows),
        maximized: window.is_maximized().unwrap_or(false),
        os: std::env::consts::OS,
    }
}

#[tauri::command]
pub fn window_minimize<R: Runtime>(window: WebviewWindow<R>) -> Result<(), String> {
    window.minimize().map_err(err)
}

/// Maximiza o restaura. Devuelve si quedó maximizada.
#[tauri::command]
pub fn window_toggle_maximize<R: Runtime>(window: WebviewWindow<R>) -> Result<bool, String> {
    if window.is_maximized().map_err(err)? {
        window.unmaximize().map_err(err)?;
    } else {
        window.maximize().map_err(err)?;
    }
    window.is_maximized().map_err(err)
}

/// Como la X de la ventana: si hay un juego o una descarga en marcha, se pregunta antes.
#[tauri::command]
pub fn window_close<R: Runtime>(window: WebviewWindow<R>) -> Result<(), String> {
    window.close().map_err(err)
}

/// Arrastrar la ventana desde la barra (también la pega a los bordes de la pantalla).
#[tauri::command]
pub fn window_start_drag<R: Runtime>(window: WebviewWindow<R>) -> Result<(), String> {
    window.start_dragging().map_err(err)
}
