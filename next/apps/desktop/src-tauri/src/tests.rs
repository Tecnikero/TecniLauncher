//! Pruebas de los comandos Tauri con el runtime simulado (sin ventana ni webview real).
//!
//! Usan la configuración y los permisos reales de la app (`context()`), una ventana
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

use super::{builder, context, Library, Prefs, Wizard};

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
    app_with_prefs(None)
}

/// App simulada con las preferencias en `prefs` (siempre una carpeta temporal, nunca la real).
fn app_with_prefs(prefs: Option<PathBuf>) -> (App<MockRuntime>, WebviewWindow<MockRuntime>) {
    let app = builder(mock_builder())
        .manage(Prefs(prefs))
        .build(context())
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
    let opened = invoke(&w, "import_open_in_play", json!({})).unwrap();
    let lib = &opened["library"];
    assert_eq!(lib["profiles"].as_array().unwrap().len(), 2);
    // Sin carpeta de configuración no se recuerda, y se explica.
    assert!(opened["rememberError"].is_string());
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

// --- Carpeta recordada entre aperturas -----------------------------------------------------------

fn startup(w: &WebviewWindow<MockRuntime>) -> Value {
    invoke(w, "startup_library", json!({})).unwrap()
}

/// Importa el fixture en `dest` con el asistente y lo abre en Jugar (que lo recuerda).
fn import_and_open(w: &WebviewWindow<MockRuntime>) -> Value {
    let plan = invoke(
        w,
        "import_prepare",
        json!({ "profileIds": [], "settings": true }),
    )
    .unwrap();
    let all = ids(&plan);
    let plan = invoke(
        w,
        "import_prepare",
        json!({ "profileIds": all, "settings": true }),
    )
    .unwrap();
    invoke(w, "import_apply", json!({ "token": plan["token"] })).unwrap();
    invoke(w, "import_open_in_play", json!({})).unwrap()
}

#[test]
fn first_start_shows_nothing_and_writes_nothing() {
    let tmp = TempDir::new("first");
    let prefs = tmp.join("config").join("preferences.json");
    let (_app, w) = app_with_prefs(Some(prefs.clone()));
    let s = startup(&w);
    assert_eq!(s["folder"], Value::Null);
    assert_eq!(s["library"], Value::Null);
    assert_eq!(s["error"], Value::Null);
    assert!(!tmp.join("config").exists(), "iniciar no crea nada");
    assert_eq!(
        invoke(&w, "reload_library", json!({})).unwrap(),
        Value::Null
    );
}

#[test]
fn the_chosen_folder_is_opened_again_after_a_restart() {
    let tmp = TempDir::new("restart");
    let prefs = tmp.join("config").join("preferences.json");
    let dest = {
        let (app, w) = app_with_prefs(Some(prefs.clone()));
        let (_src, dest) = choose(&app, &tmp);
        let opened = import_and_open(&w);
        assert_eq!(opened["rememberError"], Value::Null);
        dest
    };
    // Solo se guarda la ruta, separada de state.json.
    let saved: Value = serde_json::from_slice(&fs::read(&prefs).unwrap()).unwrap();
    assert_eq!(
        saved,
        json!({ "schema": 1, "libraryFolder": dest.display().to_string() })
    );
    assert!(!dest.join("preferences.json").exists());

    // «Reinicio»: app nueva con las mismas preferencias.
    let (_app, w) = app_with_prefs(Some(prefs.clone()));
    let s = startup(&w);
    assert_eq!(s["error"], Value::Null);
    assert_eq!(s["folder"], dest.display().to_string());
    assert_eq!(s["library"]["profiles"].as_array().unwrap().len(), 5);
    let again = invoke(&w, "reload_library", json!({})).unwrap();
    assert_eq!(again["revision"], s["library"]["revision"]);
}

#[test]
fn changing_the_folder_replaces_the_remembered_one() {
    let tmp = TempDir::new("change");
    let prefs = tmp.join("preferences.json");
    let first = tmp.join("primera");
    fs::create_dir_all(&first).unwrap();
    kero_prefs::remember_library_folder(&prefs, &first).unwrap();

    let (app, w) = app_with_prefs(Some(prefs.clone()));
    assert_eq!(startup(&w)["folder"], first.display().to_string());
    // Elegir otra (aquí, el destino de una importación abierto en Jugar).
    let (_src, dest) = choose(&app, &tmp);
    import_and_open(&w);
    let loaded = kero_prefs::load(&prefs).unwrap().unwrap();
    assert_eq!(loaded.library_folder, Some(dest.clone()));
    drop((app, w));

    let (_app, w) = app_with_prefs(Some(prefs));
    assert_eq!(startup(&w)["folder"], dest.display().to_string());
}

#[test]
fn a_missing_or_damaged_folder_shows_a_clear_error_and_can_be_retried() {
    let tmp = TempDir::new("errors");
    let prefs = tmp.join("preferences.json");

    // La carpeta ya no existe.
    let gone = tmp.join("borrada");
    kero_prefs::remember_library_folder(&prefs, &gone).unwrap();
    let (_app, w) = app_with_prefs(Some(prefs.clone()));
    let s = startup(&w);
    assert_eq!(s["folder"], gone.display().to_string());
    assert_eq!(s["library"], Value::Null);
    assert_eq!(s["error"]["code"], "folder_not_found");
    // Al volver a leer se reintenta la misma carpeta (p. ej. tras conectar el disco).
    fs::create_dir_all(&gone).unwrap();
    let back = invoke(&w, "reload_library", json!({})).unwrap();
    assert_eq!(back["hasData"], false);

    // state.json dañado: error y nada modificado.
    let bad = tmp.join("danada");
    fs::create_dir_all(&bad).unwrap();
    fs::write(bad.join("state.json"), "{ roto").unwrap();
    kero_prefs::remember_library_folder(&prefs, &bad).unwrap();
    let (_app, w) = app_with_prefs(Some(prefs.clone()));
    let s = startup(&w);
    assert_eq!(s["error"]["code"], "store_corrupt");
    assert_eq!(
        fs::read_to_string(bad.join("state.json")).unwrap(),
        "{ roto"
    );

    // Un archivo en lugar de carpeta.
    let file = tmp.join("archivo");
    fs::write(&file, "x").unwrap();
    kero_prefs::remember_library_folder(&prefs, &file).unwrap();
    let (_app, w) = app_with_prefs(Some(prefs.clone()));
    assert_eq!(startup(&w)["error"]["code"], "not_a_folder");

    // Las preferencias dañadas se informan y no se tocan.
    fs::write(&prefs, "{no es json").unwrap();
    let (_app, w) = app_with_prefs(Some(prefs.clone()));
    let s = startup(&w);
    assert_eq!(s["error"]["code"], "prefs_unreadable");
    assert_eq!(s["folder"], Value::Null);
    assert_eq!(fs::read_to_string(&prefs).unwrap(), "{no es json");
}

#[test]
fn a_damaged_choice_is_shown_but_not_remembered() {
    let tmp = TempDir::new("notremembered");
    let prefs = tmp.join("preferences.json");
    let good = tmp.join("buena");
    fs::create_dir_all(&good).unwrap();
    kero_prefs::remember_library_folder(&prefs, &good).unwrap();

    let (app, w) = app_with_prefs(Some(prefs.clone()));
    let (_src, dest) = choose(&app, &tmp);
    let plan = invoke(
        &w,
        "import_prepare",
        json!({ "profileIds": [], "settings": true }),
    )
    .unwrap();
    invoke(&w, "import_apply", json!({ "token": plan["token"] })).unwrap();
    // El destino se daña antes de abrirlo en Jugar: error y la recordada sigue igual.
    fs::write(dest.join("state.json"), "{ roto").unwrap();
    let err = invoke(&w, "import_open_in_play", json!({})).unwrap_err();
    assert_eq!(err["code"], "store_corrupt");
    assert_eq!(
        kero_prefs::load(&prefs).unwrap().unwrap().library_folder,
        Some(good)
    );
}

// --- Crear y editar perfiles --------------------------------------------------------------------

fn profile(name: &str) -> Value {
    json!({
        "name": name,
        "game": { "minecraftVersion": "1.21.1", "loader": "fabric", "loaderVersion": null },
        "memoryMb": 4096,
        "icon": { "kind": "builtin", "index": 2 }
    })
}

fn open_library(app: &App<MockRuntime>, dest: &Path) {
    *app.state::<Library>().0.lock().unwrap() = Some(dest.to_path_buf());
}

#[test]
fn profiles_need_an_open_folder() {
    let (_app, w) = app();
    let err = invoke(
        &w,
        "profile_create",
        json!({ "input": profile("X"), "baseRevision": 0 }),
    )
    .unwrap_err();
    assert_eq!(err["code"], "no_folder");
}

#[test]
fn create_and_edit_over_ipc_write_only_the_open_folder() {
    let tmp = TempDir::new("profiles");
    let (app, w) = app();
    let dest = tmp.join("next");
    fs::create_dir_all(&dest).unwrap();
    open_library(&app, &dest);
    let elsewhere = tmp.join("otra");

    // Una ruta enviada desde la interfaz se ignora.
    let created = invoke(
        &w,
        "profile_create",
        json!({ "input": profile("Nuevo"), "baseRevision": 0, "dest": elsewhere }),
    )
    .unwrap();
    assert_eq!(created["written"], true);
    assert_eq!(created["revision"], 1);
    let id = created["profileId"].as_str().unwrap().to_owned();
    assert_eq!(created["library"]["profiles"][0]["id"], id.as_str());
    assert!(dest.join("state.json").exists());
    assert!(!elsewhere.exists());

    // Datos no válidos: errores por campo y nada guardado.
    let mut bad = profile("");
    bad["memoryMb"] = json!(1);
    let err = invoke(
        &w,
        "profile_update",
        json!({ "id": id, "input": bad, "baseRevision": 1 }),
    )
    .unwrap_err();
    assert_eq!(err["code"], "invalid");
    let fields: Vec<&str> = err["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["field"].as_str().unwrap())
        .collect();
    assert!(fields.contains(&"name") && fields.contains(&"memoryMb"));

    let edited = invoke(
        &w,
        "profile_update",
        json!({ "id": id, "input": profile("Editado"), "baseRevision": 1 }),
    )
    .unwrap();
    assert_eq!(edited["revision"], 2);
    assert_eq!(edited["profileId"], id.as_str());
    assert_eq!(edited["library"]["profiles"][0]["name"], "Editado");

    // Revisión vieja: no se sobrescribe.
    let err = invoke(
        &w,
        "profile_update",
        json!({ "id": id, "input": profile("Viejo"), "baseRevision": 1 }),
    )
    .unwrap_err();
    assert_eq!(err["code"], "changed");
    assert_eq!(
        invoke(&w, "reload_library", json!({})).unwrap()["profiles"][0]["name"],
        "Editado"
    );
}

// --- Jugar ---------------------------------------------------------------------------------------

#[test]
fn play_needs_a_folder_and_starts_idle() {
    let (_app, w) = app();
    assert_eq!(
        invoke(&w, "play_status", json!({})).unwrap()["state"],
        "idle"
    );
    assert_eq!(
        invoke(&w, "play_cancel", json!({})).unwrap()["state"],
        "idle"
    );
    let err = invoke(
        &w,
        "play_start",
        json!({ "profileId": "x", "playerName": "Kero_01" }),
    )
    .unwrap_err();
    assert_eq!(err["code"], "profile_not_found");
}

/// Sin red: los perfiles que no se pueden jugar se rechazan antes de descargar nada.
#[test]
fn imported_and_modded_profiles_cannot_be_played() {
    let tmp = TempDir::new("play-rules");
    let (app, w) = app();
    let (_src, dest) = choose(&app, &tmp);
    let library = import_and_open(&w);
    let imported = library["library"]["profiles"][0].clone();
    assert_eq!(imported["imported"], true);
    assert_eq!(imported["playBlock"]["code"], "imported");

    let created = invoke(
        &w,
        "profile_create",
        json!({ "input": profile("Con Fabric"), "baseRevision": library["library"]["revision"] }),
    )
    .unwrap();
    let modded = created["library"]["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == created["profileId"])
        .unwrap()
        .clone();
    assert_eq!(modded["playBlock"]["code"], "loader");

    for p in [&imported, &modded] {
        let err = invoke(
            &w,
            "play_start",
            json!({ "profileId": p["id"], "playerName": "Kero_01" }),
        )
        .unwrap_err();
        assert_eq!(err["code"], "not_playable", "{p}");
        assert!(!err["message"].as_str().unwrap().is_empty());
    }
    let err = invoke(
        &w,
        "play_start",
        json!({ "profileId": modded["id"], "playerName": "con espacio" }),
    )
    .unwrap_err();
    assert_eq!(err["code"], "invalid_player_name");
    assert!(!dest.join("minecraft").exists(), "nada descargado");
    assert!(!dest.join("instances").exists());
    assert_eq!(
        invoke(&w, "play_status", json!({})).unwrap()["state"],
        "idle"
    );
}
