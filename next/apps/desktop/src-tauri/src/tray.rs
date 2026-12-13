//! Icono junto al reloj mientras se juega con «Ocultar el launcher al jugar»: sin él no habría
//! forma de traer la ventana de vuelta. Abrir Next otra vez también la muestra (instancia única).

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};

const SHOW: &str = "show";

/// Icono y su única opción. No existe si el sistema no tiene bandeja.
pub struct Tray<R: Runtime> {
    icon: TrayIcon<R>,
    show: MenuItem<R>,
}

/// Texto del menú en el idioma de la interfaz (`IdiomaActual`).
fn show_text(language: &str) -> &'static str {
    match language {
        "en-US" => "Show KeroLauncher",
        "pt-BR" => "Mostrar o KeroLauncher",
        _ => "Mostrar KeroLauncher",
    }
}

/// Trae la ventana al frente, esté oculta, minimizada o detrás de otra.
pub fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Tray<R>> {
    let show = MenuItem::with_id(app, SHOW, show_text(""), true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show])?;
    let mut b = TrayIconBuilder::with_id("main")
        .tooltip("KeroLauncher Next")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| {
            if e.id().as_ref() == SHOW {
                show_main(app);
            }
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(i) = app.default_window_icon() {
        b = b.icon(i.clone());
    }
    let icon = b.build(app)?;
    icon.set_visible(false)?;
    Ok(Tray { icon, show })
}

/// Prepara el icono, sin mostrarlo. En Linux sin libappindicator la biblioteca entra en pánico en
/// vez de dar error: se captura y Next sigue sin icono.
pub fn setup<R: Runtime>(app: &AppHandle<R>) {
    let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build(app)));
    if let Ok(Ok(t)) = made {
        app.manage(t);
    }
}

/// Muestra el icono (launcher oculto) o lo quita (terminó la partida).
pub fn set_visible<R: Runtime>(app: &AppHandle<R>, visible: bool, language: &str) {
    if let Some(t) = app.try_state::<Tray<R>>() {
        if visible {
            let _ = t.show.set_text(show_text(language));
        }
        let _ = t.icon.set_visible(visible);
    }
}

#[cfg(test)]
mod tests {
    use super::show_text;

    #[test]
    fn el_menu_sale_en_el_idioma_elegido() {
        assert_eq!(show_text("es-ES"), "Mostrar KeroLauncher");
        assert_eq!(show_text("en-US"), "Show KeroLauncher");
        assert_eq!(show_text("pt-BR"), "Mostrar o KeroLauncher");
        assert_eq!(show_text(""), "Mostrar KeroLauncher");
    }
}
