//! Pruebas de los comandos Tauri con el runtime simulado (sin ventana ni webview real).
//!
//! Usan la configuración y los permisos reales de la app (`generate_context!`), una ventana
//! «main» simulada y solo carpetas temporales con datos falsos. Los diálogos de carpetas no se
//! pueden abrir aquí: las pruebas eligen origen y destino directamente en la sesión, igual que
//! haría el diálogo nativo.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{json, Value};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, MockRuntime, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tauri::{App, Manager, WebviewWindow, WebviewWindowBuilder};

use super::{builder, Wizard};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p =
            std::env::temp_dir().join(format!("kero-desktop-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Self(kero_storage::canonical(&p).unwrap())
    }
    fn join(&self, s: &str) -> PathBuf {
        self.0.join(s)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            fs::copy(e.path(), t).unwrap();
        }
    }
}

fn app() -> (App<MockRuntime>, WebviewWindow<MockRuntime>) {
    let app = builder(mock_builder())
        .build(tauri::generate_context!())
        .expect("no se pudo crear la app simulada");
    let window = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    (app, window)
}

fn invoke(window: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    get_ipc_response(
        window,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: if cfg!(windows) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .unwrap(),
            body: InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|b| b.deserialize::<Value>().unwrap())
}

/// Origen con el fixture `normal` y destino vacío, elegidos en la sesión.
fn choose(app: &App<MockRuntime>, tmp: &TempDir) -> (PathBuf, PathBuf) {
    let src = tmp.join("legacy");
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../crates/kero-legacy/tests/fixtures/normal"),
        &src,
    );
    let dest = tmp.join("next");
    fs::create_dir_all(&dest).unwrap();
    let wizard = app.state::<Wizard>();
    let mut w = wizard.0.lock().unwrap();
    w.set_source(&src).unwrap();
    w.set_dest(&dest).unwrap();
    (src, dest)
}

fn ids(plan: &Value) -> Vec<Value> {
    plan["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].clone())
        .collect()
}

#[test]
fn prepare_without_folders_is_refused() {
    let (_app, w) = app();
    let err = invoke(
        &w,
        "import_prepare",
        json!({ "profileIds": [], "settings": true }),
    )
    .unwrap_err();
    assert_eq!(err["code"], "no_source");
    assert!(err["recovery"].as_array().is_some());
}

#[test]
fn full_flow_over_ipc_applies_once_and_opens_in_play() {
    let tmp = TempDir::new("flow");
    let (app, w) = app();
    let (_src, dest) = choose(&app, &tmp);

    // Preparar con todos sin seleccionar para conocer los ID, y después con la selección.
    let preview = invoke(
        &w,
        "import_prepare",
        json!({ "profileIds": [], "settings": false }),
    )
    .unwrap();
    let all = ids(&preview);
    let plan = invoke(
        &w,
        "import_prepare",
        json!({ "profileIds": all[..2], "settings": true }),
    )
    .unwrap();
    assert_eq!(plan["summary"]["create"], 2);
    assert_eq!(plan["settings"]["status"], "apply");
    assert!(!dest.join("state.json").exists(), "preparar no escribe");

    // El token del primer plan ya no vale.
    let err = invoke(&w, "import_apply", json!({ "token": preview["token"] })).unwrap_err();
    assert_eq!(err["code"], "plan_expired");

    let token = plan["token"].clone();
    let done = invoke(&w, "import_apply", json!({ "token": token })).unwrap();
    assert_eq!(done["verified"], true);
    assert_eq!(done["created"].as_array().unwrap().len(), 2);
    assert_eq!(done["settingsApplied"], true);

    // Doble envío: no se vuelve a escribir.
    let before = fs::read(dest.join("state.json")).unwrap();
    let err = invoke(&w, "import_apply", json!({ "token": token })).unwrap_err();
    assert_eq!(err["code"], "plan_expired");
    assert_eq!(fs::read(dest.join("state.json")).unwrap(), before);

    // Jugar abre el destino importado.
    let lib = invoke(&w, "import_open_in_play", json!({})).unwrap();
    assert_eq!(lib["profiles"].as_array().unwrap().len(), 2);
    let again = invoke(&w, "reload_library", json!({})).unwrap();
    assert_eq!(again["revision"], lib["revision"]);
}

#[test]
fn cancel_and_reset_invalidate_the_token() {
    let tmp = TempDir::new("cancel");
    let (app, w) = app();
    let (src, dest) = choose(&app, &tmp);
    let plan = invoke(
        &w,
        "import_prepare",
        json!({ "profileIds": [], "settings": true }),
    )
    .unwrap();
    invoke(&w, "import_cancel", json!({})).unwrap();
    let err = invoke(&w, "import_apply", json!({ "token": plan["token"] })).unwrap_err();
    assert_eq!(err["code"], "plan_expired");

    let plan = invoke(
        &w,
        "import_prepare",
        json!({ "profileIds": [], "settings": true }),
    )
    .unwrap();
    invoke(&w, "import_reset", json!({})).unwrap();
    let err = invoke(&w, "import_apply", json!({ "token": plan["token"] })).unwrap_err();
    assert_eq!(err["code"], "plan_expired");
    assert!(!dest.join("state.json").exists());
    assert!(src.join("Data").join("perfiles.json").exists());
    // Sin importación guardada, Jugar no recibe nada.
    assert_eq!(
        invoke(&w, "import_open_in_play", json!({})).unwrap(),
        Value::Null
    );
}

#[test]
fn locked_destination_reports_the_checked_state() {
    let tmp = TempDir::new("locked");
    let (app, w) = app();
    let (_src, dest) = choose(&app, &tmp);
    let plan = invoke(
        &w,
        "import_prepare",
        json!({ "profileIds": [], "settings": true }),
    )
    .unwrap();
    fs::write(
        dest.join("kero-store.lock"),
        "pid=1 host=otro created_unix_nanos=0",
    )
    .unwrap();
    let err = invoke(&w, "import_apply", json!({ "token": plan["token"] })).unwrap_err();
    assert_eq!(err["code"], "locked");
    assert!(err["checkedState"]
        .as_str()
        .unwrap()
        .contains("no se guardó nada"));
    assert!(!dest.join("state.json").exists());
}

#[test]
fn the_frontend_cannot_send_paths_or_call_removed_commands() {
    let tmp = TempDir::new("paths");
    let (app, w) = app();
    let (_src, dest) = choose(&app, &tmp);
    // Argumentos de ruta extra se ignoran: el destino es siempre el elegido con el diálogo.
    let elsewhere = tmp.join("otra");
    let plan = invoke(
        &w,
        "import_prepare",
        json!({ "profileIds": [], "settings": true, "dest": elsewhere, "source": elsewhere }),
    )
    .unwrap();
    assert_eq!(plan["destFolder"], dest.display().to_string());
    // Los comandos de la vista previa anterior ya no existen.
    for cmd in [
        "choose_legacy_folder",
        "reload_legacy_preview",
        "apply_import",
    ] {
        assert!(invoke(&w, cmd, json!({})).is_err(), "{cmd}");
    }
}

#[test]
fn only_the_main_window_has_the_permissions() {
    let (app, _main) = app();
    let other = WebviewWindowBuilder::new(&app, "otra", Default::default())
        .build()
        .unwrap();
    for cmd in ["import_prepare", "import_apply", "reload_library"] {
        let err = invoke(
            &other,
            cmd,
            json!({ "profileIds": [], "settings": false, "token": "x" }),
        )
        .unwrap_err();
        assert!(err.to_string().contains("not allowed"), "{cmd}: {err}");
    }
}
