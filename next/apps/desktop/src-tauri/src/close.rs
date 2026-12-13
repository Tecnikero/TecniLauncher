//! Aviso al cerrar Next con Minecraft abierto o una descarga en marcha. Es un diálogo del sistema y
//! no de la interfaz: sale (y deja cerrar) aunque la interfaz no responda.

use std::sync::atomic::{AtomicBool, Ordering};

use kero_play::PlayStatus;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::{Library, Play};

/// Ya hay un aviso abierto: pulsar la X otra vez no abre otro.
static ASKING: AtomicBool = AtomicBool::new(false);

/// Qué se interrumpiría al cerrar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    Game,
    Download,
}

fn pending(play: &PlayStatus, downloading: bool) -> Option<Pending> {
    match play {
        PlayStatus::Running { .. } => Some(Pending::Game),
        PlayStatus::Preparing { .. } => Some(Pending::Download),
        _ if downloading => Some(Pending::Download),
        _ => None,
    }
}

/// Mensaje, botón de cerrar y botón de volver, en el idioma de la interfaz (`IdiomaActual`).
fn texts(what: Pending, language: &str) -> [&'static str; 3] {
    match (language, what) {
        ("en-US", Pending::Game) => [
            "Minecraft is still open. If you close KeroLauncher, this session's play time won't be counted and shared worlds will disconnect. Minecraft stays open.",
            "Close anyway",
            "Go back",
        ],
        ("en-US", Pending::Download) => [
            "A download is in progress. If you close KeroLauncher, it will stop.",
            "Close anyway",
            "Go back",
        ],
        ("pt-BR", Pending::Game) => [
            "O Minecraft continua aberto. Se você fechar o KeroLauncher, o tempo desta partida não será contado e os mundos compartilhados serão desconectados. O Minecraft continua aberto.",
            "Fechar mesmo assim",
            "Voltar",
        ],
        ("pt-BR", Pending::Download) => [
            "Há um download em andamento. Se você fechar o KeroLauncher, ele será interrompido.",
            "Fechar mesmo assim",
            "Voltar",
        ],
        (_, Pending::Game) => [
            "Minecraft sigue abierto. Si cierras KeroLauncher, no se contará el tiempo de esta partida y se cortarán los mundos compartidos. Minecraft no se cierra.",
            "Cerrar igualmente",
            "Volver",
        ],
        (_, Pending::Download) => [
            "Hay una descarga en marcha. Si cierras KeroLauncher, se interrumpe.",
            "Cerrar igualmente",
            "Volver",
        ],
    }
}

fn language<R: Runtime>(app: &AppHandle<R>) -> String {
    let folder = app.state::<Library>().0.lock().unwrap().clone();
    folder
        .and_then(|f| kero_legacy::store::load_wpf(&f).ok())
        .and_then(|s| s.state.settings)
        .map(|s| s.language.as_str().to_owned())
        .unwrap_or_default()
}

/// Fin de sesión y último envío de las estadísticas (si están activadas).
fn end_session<R: Runtime>(app: &AppHandle<R>) {
    if let Some(a) = app.state::<crate::stats::Stats>().0.clone() {
        a.session_ended();
        a.flush();
    }
}

/// Se pidió cerrar la ventana. `true`: no la cierres todavía, se está preguntando.
pub fn requested<R: Runtime>(window: &tauri::Window<R>) -> bool {
    let app = window.app_handle();
    let downloading = app.state::<crate::modpacks::Modpacks>().0.status().is_busy()
        || app.state::<crate::share::ShareImport>().is_busy();
    let Some(what) = pending(&app.state::<Play>().0.status(), downloading) else {
        end_session(app);
        return false;
    };
    if ASKING.swap(true, Ordering::SeqCst) {
        return true;
    }
    // Cerrada desde la barra de tareas puede estar minimizada: el aviso tiene que verse.
    crate::tray::show_main(app);
    let [text, close, back] = texts(what, &language(app));
    let handle = app.clone();
    app.dialog()
        .message(text)
        .title("KeroLauncher Next")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(close.into(), back.into()))
        .parent(window)
        .show(move |yes| {
            ASKING.store(false, Ordering::SeqCst);
            if yes {
                end_session(&handle);
                handle.exit(0);
            }
        });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_pregunta_si_hay_algo_en_marcha() {
        let preparing = PlayStatus::Preparing {
            profile_id: "a".into(),
            version: "1.21.1".into(),
            progress: None,
            cancelling: false,
        };
        assert_eq!(pending(&PlayStatus::Idle, false), None);
        assert_eq!(pending(&PlayStatus::Cancelled { profile_id: "a".into() }, false), None);
        assert_eq!(pending(&PlayStatus::Idle, true), Some(Pending::Download));
        assert_eq!(pending(&preparing, false), Some(Pending::Download));
    }

    #[test]
    fn sale_en_el_idioma_elegido() {
        for what in [Pending::Game, Pending::Download] {
            assert_eq!(texts(what, "es-ES")[1], "Cerrar igualmente");
            assert_eq!(texts(what, "")[1], "Cerrar igualmente");
            assert_eq!(texts(what, "en-US")[1], "Close anyway");
            assert_eq!(texts(what, "pt-BR")[1], "Fechar mesmo assim");
        }
    }
}
