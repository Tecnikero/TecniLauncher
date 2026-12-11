//! Aviso del sistema (Windows/macOS/Linux) cuando el launcher no está a la vista: por ejemplo,
//! una invitación a un mundo mientras se juega con «Ocultar al jugar».

use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_notification::NotificationExt;

/// Recorta a `max` caracteres sin partir letras.
fn cut(text: &str, max: usize) -> String {
    let mut out: String = text.chars().filter(|c| !c.is_control()).take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

/// Muestra el aviso solo si la ventana principal está oculta, minimizada o sin foco.
/// Devuelve si se mostró.
#[tauri::command]
pub fn notify_os<R: Runtime>(app: AppHandle<R>, title: String, body: String) -> bool {
    let in_view = app.get_webview_window("main").is_some_and(|w| {
        w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false) && w.is_focused().unwrap_or(false)
    });
    if in_view {
        return false;
    }
    app.notification()
        .builder()
        .title(cut(&title, 60))
        .body(cut(&body, 140))
        .show()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::cut;

    #[test]
    fn recorta_sin_partir_letras_ni_dejar_controles() {
        assert_eq!(cut("hola", 10), "hola");
        assert_eq!(cut("ñandú€x", 5), "ñandú…");
        assert_eq!(cut("a\nb\u{7}c", 10), "abc");
    }
}
