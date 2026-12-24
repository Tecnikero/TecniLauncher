//! Pruebas de los comandos Tauri con el runtime simulado (sin ventana ni webview real).
//!
//! Usan la configuración y los permisos reales de la app (`context()`), una ventana
//! «main» simulada y solo carpetas temporales con datos falsos. El diálogo de carpetas no se
//! puede abrir aquí: las pruebas eligen la carpeta directamente, igual que haría el diálogo.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{json, Value};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, MockRuntime, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tauri::{App, Manager, WebviewWindow, WebviewWindowBuilder};

use super::{builder, context, open_library, remember, Library, Prefs};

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

/// Clave y firma de PRUEBA (`tauri signer generate`, clave privada desechable que no está en el
/// repo). Firma `PAQUETE` ligado a la versión 0.9.0.
const TEST_UPDATER_PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDZCNzQ0RjNGN0RCRDAyRjEKUldUeEFyMTlQMDkwYTZxTFVtWldKOHpQaTdPSTlFK0V5d1N6QVZmR2hIaWRuSS9KZ2s0bEg0L2sK";
const TEST_SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUeEFyMTlQMDkwYTJBOFc3K2ZnWUhSZEtnbXRUTUlCSWFJakJlQzlJQml2NWhqUGh0d3k4UjhEczJMbmJ1NXUvREJ3TUJxKzhuaDl4Y3dGMnpYSHdJMXFES2krTDhMQ3d3PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk3NDM3NzczCWZpbGU6cGFxdWV0ZS5iaW4JdmVyc2lvbjowLjkuMAp0NjJ6eGFaNnR0OXZXMDdwMjhJLzVFVHFWSFlkUXRpbU5NaFpuS3RhdTI0d3RpWlZ5dXN1bFVPQXJ5QXJuNkphUUJ1QmJCZjlhbTNiV3hodEgxeWdBZz09Cg==";
const PAQUETE: &[u8] = b"instalador de prueba de KeroLauncher Next\n";

/// Diagnóstico manual: descarga y verifica sin ejecutar ni instalar el paquete.
#[tokio::test]
#[ignore = "requiere red y KERO_DIAGNOSTIC_MANIFEST / KERO_DIAGNOSTIC_PUBKEY"]
async fn diagnostico_descarga_actualizacion_publicada() {
    use tauri_plugin_updater::UpdaterExt;
    crate::update::ensure_tls_provider();
    let raw: Value = serde_json::from_slice(&fs::read(std::env::var("KERO_DIAGNOSTIC_MANIFEST").unwrap()).unwrap()).unwrap();
    let key = fs::read_to_string(std::env::var("KERO_DIAGNOSTIC_PUBKEY").unwrap()).unwrap();
    let mut ctx = context();
    ctx.package_info_mut().version = "0.1.9".parse().unwrap();
    let app = builder(mock_builder())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(ctx).unwrap();
    let mut update = app.updater_builder().pubkey(key.trim())
        .endpoints(vec!["https://raw.githubusercontent.com/Tecnikero/TecniLauncher-Data/refs/heads/main/LauncherUpdate/next/stable.json".parse().unwrap()]).unwrap()
        .target("windows-x86_64-nsis").build().unwrap()
        .restore_update(raw).unwrap().expect("versión de diagnóstico posterior a la actual");
    update.timeout = Some(std::time::Duration::from_secs(45));
    let start = std::time::Instant::now();
    let mut received = 0;
    let bytes = update.download(|size, total| {
        let before = received / (1024 * 1024);
        received += size;
        if received / (1024 * 1024) != before { eprintln!("Descargados {received} bytes de {total:?}"); }
    }, || eprintln!("Descarga terminada; verificando firma")).await;
    eprintln!("Tiempo: {:?}", start.elapsed());
    let bytes = bytes.expect("descarga y firma válidas");
    eprintln!("Verificados {} bytes; NO se ejecuta el instalador", bytes.len());
}

fn canal(version: &str) -> Value {
    let p = json!({ "url": "https://github.com/Tecnikero/TecniLauncher/releases/download/x/y", "signature": TEST_SIGNATURE });
    json!({
        "version": version,
        "notes": "- Uno",
        "platforms": {
            "windows-x86_64": p, "windows-x86_64-nsis": p, "linux-x86_64": p, "linux-x86_64-appimage": p,
            "darwin-aarch64": p, "darwin-x86_64": p
        },
        "kero": { "critical": false, "page": "https://github.com/Tecnikero/TecniLauncher/releases/tag/x" }
    })
}

#[test]
fn el_actualizador_solo_acepta_la_firma_de_next_y_su_version() {
    use tauri_plugin_updater::UpdaterExt;
    let app = builder(mock_builder())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(context())
        .unwrap();
    let updater = |key: &str| {
        app.updater_builder()
            .pubkey(key)
            .endpoints(vec!["https://raw.githubusercontent.com/x/stable.json".parse().unwrap()])
            .unwrap()
            .build()
            .unwrap()
    };
    let up = updater(TEST_UPDATER_PUBKEY).restore_update(canal("0.9.0")).unwrap().expect("0.9.0 es más nueva");
    up.verify(PAQUETE).expect("firma buena");
    // Un byte cambiado: no se instala.
    let mut malo = PAQUETE.to_vec();
    malo[0] ^= 1;
    assert!(up.verify(&malo).is_err());
    // La firma de la 0.9.0 anunciada como 0.9.5 (para colar una vieja): no.
    let up = updater(TEST_UPDATER_PUBKEY).restore_update(canal("0.9.5")).unwrap().unwrap();
    assert!(up.verify(PAQUETE).is_err());
    // Con otra clave válida (otra de prueba): no.
    let otra = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IERDODIyMDkzNDY1MTJERUUKUldUdUxWRkdreUNDM0dQOVR0UHVSSkhlOUZZQmpHN3RNU3d3dkNBdi96ZllDR2I1bndPRTZKMHcK";
    let up = updater(otra).restore_update(canal("0.9.0")).unwrap().unwrap();
    assert!(up.verify(PAQUETE).is_err());
    // Lo que no es más nuevo que la versión instalada no es una actualización.
    assert!(updater(TEST_UPDATER_PUBKEY).restore_update(canal("0.1.0")).unwrap().is_none());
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
        // Nunca la carpeta real del usuario.
        .manage(crate::DefaultFolder(None))
        .manage(crate::accounts::Accounts::memory(
            Box::new(FakeAuth),
            Some("clave-de-prueba"),
        ))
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

/// Copia de `.TecniLauncher` con el fixture `normal` (datos falsos).
fn tecni(tmp: &TempDir, name: &str) -> PathBuf {
    let root = tmp.join(name);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../crates/kero-legacy/tests/fixtures/normal"),
        &root,
    );
    root
}

/// Lo que hace `choose_library_folder` tras el diálogo: abre la carpeta y la recuerda.
fn choose(app: &App<MockRuntime>, path: &Path) -> Result<Value, Value> {
    *app.state::<Library>().0.lock().unwrap() = Some(path.to_path_buf());
    let view = open_library(path).map_err(|e| serde_json::to_value(e).unwrap())?;
    let remember_error = remember(&app.state::<Prefs>(), &view);
    Ok(json!({ "library": view, "rememberError": remember_error }))
}

#[test]
fn the_frontend_cannot_send_paths_or_call_removed_commands() {
    let tmp = TempDir::new("paths");
    let (app, w) = app();
    let root = tecni(&tmp, "tecni");
    choose(&app, &root).unwrap();
    // Una ruta enviada desde la interfaz se ignora: se lee siempre la elegida.
    let v = invoke(&w, "reload_library", json!({ "folder": tmp.join("otra") })).unwrap();
    assert_eq!(v["folder"], root.display().to_string());
    // Ni la vista previa anterior ni el antiguo asistente de importación existen ya.
    for cmd in [
        "choose_legacy_folder",
        "reload_legacy_preview",
        "apply_import",
        "import_prepare",
        "import_apply",
        "import_choose_source",
        "import_open_in_play",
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
    for cmd in ["reload_library", "profile_create", "play_start"] {
        let err = invoke(&other, cmd, json!({})).unwrap_err();
        assert!(err.to_string().contains("not allowed"), "{cmd}: {err}");
    }
}

// --- Carpeta recordada entre aperturas -----------------------------------------------------------

fn startup(w: &WebviewWindow<MockRuntime>) -> Value {
    invoke(w, "startup_library", json!({})).unwrap()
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
        let (app, _w) = app_with_prefs(Some(prefs.clone()));
        let dest = tecni(&tmp, "tecni");
        let opened = choose(&app, &dest).unwrap();
        assert_eq!(opened["rememberError"], Value::Null);
        dest
    };
    // Solo se guarda la ruta, fuera de los datos del WPF.
    let saved: Value = serde_json::from_slice(&fs::read(&prefs).unwrap()).unwrap();
    assert_eq!(
        saved,
        json!({ "schema": 1, "libraryFolder": dest.display().to_string() })
    );
    assert!(!dest.join("preferences.json").exists());
    assert!(!dest.join("Data").join("preferences.json").exists());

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
    // Elegir otra.
    let dest = tecni(&tmp, "tecni");
    choose(&app, &dest).unwrap();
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

    // perfiles.json dañado: error y nada modificado.
    let bad = tmp.join("danada");
    fs::create_dir_all(bad.join("Data")).unwrap();
    fs::write(bad.join("Data").join("perfiles.json"), "{ roto").unwrap();
    kero_prefs::remember_library_folder(&prefs, &bad).unwrap();
    let (_app, w) = app_with_prefs(Some(prefs.clone()));
    let s = startup(&w);
    assert_eq!(s["error"]["code"], "store_corrupt");
    assert_eq!(
        fs::read_to_string(bad.join("Data").join("perfiles.json")).unwrap(),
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

    let (app, _w) = app_with_prefs(Some(prefs.clone()));
    let dest = tecni(&tmp, "tecni");
    // La carpeta elegida está dañada: error y la recordada sigue igual.
    fs::write(dest.join("Data").join("perfiles.json"), "{ roto").unwrap();
    let err = choose(&app, &dest).unwrap_err();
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

/// Al editar no se envía el juego: versión y loader no se cambian (como en el WPF).
fn edit(name: &str) -> Value {
    let mut v = profile(name);
    v["game"] = Value::Null;
    v
}

fn set_library(app: &App<MockRuntime>, dest: &Path) {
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
    let dest = tmp.join("tecni");
    fs::create_dir_all(&dest).unwrap();
    set_library(&app, &dest);
    let elsewhere = tmp.join("otra");

    let rev0 = invoke(&w, "reload_library", json!({})).unwrap()["revision"].clone();
    // Una ruta enviada desde la interfaz se ignora.
    let created = invoke(
        &w,
        "profile_create",
        json!({ "input": profile("Nuevo"), "baseRevision": rev0, "dest": elsewhere }),
    )
    .unwrap();
    assert_eq!(created["written"], true);
    let id = created["profileId"].as_str().unwrap().to_owned();
    assert_eq!(id, "Nuevo", "el ID es el nombre, como en el WPF");
    assert_eq!(created["library"]["profiles"][0]["id"], id.as_str());
    assert!(dest.join("Data").join("perfiles.json").exists());
    assert!(dest.join("Instances").join("Nuevo").is_dir());
    let rev1 = created["revision"].clone();
    assert!(!elsewhere.exists());

    // Datos no válidos: errores por campo y nada guardado.
    let mut bad = edit("");
    bad["memoryMb"] = json!(1);
    let err = invoke(
        &w,
        "profile_update",
        json!({ "id": id, "input": bad, "baseRevision": rev1 }),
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
        json!({ "id": id, "input": edit("Editado"), "baseRevision": rev1 }),
    )
    .unwrap();
    assert_ne!(edited["revision"], rev1);
    // Renombrar cambia el ID y mueve la carpeta, como el WPF.
    assert_eq!(edited["profileId"], "Editado");
    assert_eq!(edited["library"]["profiles"][0]["name"], "Editado");
    assert!(dest.join("Instances").join("Editado").is_dir());
    assert!(!dest.join("Instances").join("Nuevo").exists());

    // Revisión vieja: no se sobrescribe.
    let err = invoke(
        &w,
        "profile_update",
        json!({ "id": "Editado", "input": edit("Viejo"), "baseRevision": rev1 }),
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
    let err = invoke(&w, "play_start", json!({ "profileId": "x" })).unwrap_err();
    assert_eq!(err["code"], "profile_not_found");
}

/// Sin red: los perfiles que no se pueden jugar se rechazan antes de descargar nada.
#[test]
fn modded_profiles_need_a_loader_version() {
    let tmp = TempDir::new("play-rules");
    let (app, w) = app();
    let dest = tecni(&tmp, "tecni");
    let library = choose(&app, &dest).unwrap();
    // Los perfiles del WPF son de Next: los Vanilla no tienen bloqueo.
    let profiles = library["library"]["profiles"].as_array().unwrap();
    // (Las rutas del fixture son de Windows: en Linux y macOS no son válidas.)
    let vanilla = profiles.iter().find(|p| p["loader"] == "Vanilla").unwrap();
    if cfg!(windows) {
        assert_eq!(vanilla["playBlock"], Value::Null);
    } else {
        assert_eq!(vanilla["playBlock"]["code"], "external_folder");
    }
    let forge = profiles
        .iter()
        .find(|p| p["loader"] == "Forge")
        .unwrap()
        .clone();
    // Con versión del loader se puede jugar; sin ella, no.
    let has_version = forge["loaderVersion"]
        .as_str()
        .map_or(false, |v| !v.is_empty());
    assert_eq!(
        forge["playBlock"]["code"] == "loader",
        !has_version,
        "{forge}"
    );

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

    for p in [&modded] {
        let err = invoke(&w, "play_start", json!({ "profileId": p["id"] })).unwrap_err();
        assert_eq!(err["code"], "not_playable", "{p}");
        assert!(!err["message"].as_str().unwrap().is_empty());
    }
    // Nombre offline: se valida en Rust y se guarda en la carpeta abierta.
    let rev = invoke(&w, "reload_library", json!({})).unwrap()["revision"].clone();
    let err = invoke(
        &w,
        "account_set_offline_name",
        json!({ "name": "con espacio", "baseRevision": rev }),
    )
    .unwrap_err();
    assert_eq!(err["code"], "invalid");
    assert_eq!(err["fields"][0]["field"], "offlineName");
    let saved = invoke(
        &w,
        "account_set_offline_name",
        json!({ "name": "Kero_01", "baseRevision": rev }),
    )
    .unwrap();
    assert_eq!(saved["library"]["offlineName"], "Kero_01");
    // UUID offline del WPF para «Kero_01» (MD5 de "OfflinePlayer:Kero_01", versión 3).
    let uuid = saved["library"]["offlineUuid"].as_str().unwrap();
    assert_eq!(uuid.len(), 36);
    assert_eq!(&uuid[14..15], "3");
    assert!(!dest.join("Global").exists(), "nada descargado");
    let config = fs::read_to_string(dest.join("Data").join("config.json")).unwrap();
    assert!(config.contains("\"UltimoNombreOffline\": \"Kero_01\""));
    assert_eq!(
        invoke(&w, "play_status", json!({})).unwrap()["state"],
        "idle"
    );
}

/// TecniStudio falso: acepta «a@b.c» / «bien».
struct FakeAuth;

impl kero_auth::Transport for FakeAuth {
    fn send(&self, req: &kero_auth::Request) -> Result<kero_auth::Response, kero_auth::AuthError> {
        if req.url.contains("/auth/v1/token") {
            let ok = match &req.body {
                kero_auth::Body::Json(v) => {
                    v["password"] == "bien" || v.get("refresh_token").is_some()
                }
                _ => false,
            };
            if !ok {
                return Ok((400, b"{}".to_vec()));
            }
            let body = json!({"access_token": "a", "refresh_token": "r2", "expires_in": 3600,
                              "user": {"id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"}});
            return Ok((200, body.to_string().into_bytes()));
        }
        if req.url.contains("/rest/v1/perfiles") {
            return Ok((200, br#"[{"username":"TecniKero"}]"#.to_vec()));
        }
        if req.url.ends_with("/sesiones/pase") {
            return Ok((200, br#"{"pase":"kp_prueba"}"#.to_vec()));
        }
        Ok((404, b"{}".to_vec()))
    }
}

/// Como `FakeAuth`, pero el servidor de pases no responde.
struct NoPass;

impl kero_auth::Transport for NoPass {
    fn send(&self, req: &kero_auth::Request) -> Result<kero_auth::Response, kero_auth::AuthError> {
        if req.url.ends_with("/pase") {
            return Ok((500, b"{}".to_vec()));
        }
        FakeAuth.send(req)
    }
}

#[test]
fn minecraft_recibe_el_pase_y_nunca_el_token_de_la_cuenta() {
    for (t, expected) in [
        (Box::new(FakeAuth) as Box<dyn kero_auth::Transport>, "kp_prueba"),
        (Box::new(NoPass), "0"),
    ] {
        let a = crate::accounts::Accounts::memory(t, Some("clave-de-prueba"));
        a.login_tecnistudio("a@b.c", "bien").unwrap();
        let account = a.for_play().unwrap().unwrap();
        assert_eq!(account.access_token, expected);
        assert!(account.skins_api.is_some());
    }
}

#[test]
fn tecnistudio_account_login_use_and_logout() {
    let (_app, w) = app();
    let v = invoke(&w, "account_status", json!({})).unwrap();
    assert_eq!(v["active"], "offline");
    assert_eq!(v["tecnistudio"], Value::Null);
    assert_eq!(v["tecnistudioAvailable"], true);

    let e = invoke(
        &w,
        "account_login_tecnistudio",
        json!({"email": "a@b.c", "password": "mal"}),
    )
    .unwrap_err();
    assert_eq!(e["code"], "invalid_credentials");
    let e = invoke(&w, "account_use", json!({"active": "tecnistudio"})).unwrap_err();
    assert_eq!(e["code"], "invalid_credentials");

    let v = invoke(
        &w,
        "account_login_tecnistudio",
        json!({"email": "a@b.c", "password": "bien"}),
    )
    .unwrap();
    assert_eq!(v["active"], "tecnistudio");
    assert_eq!(v["tecnistudio"]["name"], "TecniKero");
    // Nunca se devuelven tokens a la interfaz.
    assert!(!v.to_string().contains("r2"));

    let v = invoke(&w, "account_use", json!({"active": "offline"})).unwrap();
    assert_eq!(v["active"], "offline");
    let v = invoke(&w, "account_logout", json!({"kind": "tecnistudio"})).unwrap();
    assert_eq!(v["tecnistudio"], Value::Null);
    assert_eq!(v["active"], "offline");
}

#[test]
fn without_a_chosen_folder_the_wpf_folder_is_opened() {
    let tmp = TempDir::new("default");
    let wpf = tmp.join(".TecniLauncher");
    let app = builder(mock_builder())
        .manage(Prefs(Some(tmp.join("config").join("preferences.json"))))
        .manage(crate::DefaultFolder(Some(wpf.clone())))
        .manage(crate::accounts::Accounts::memory(Box::new(FakeAuth), Some("clave-de-prueba")))
        .build(context())
        .unwrap();
    let w = WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();
    let s = startup(&w);
    assert_eq!(s["folder"], json!(wpf.display().to_string()));
    assert!(wpf.is_dir(), "se crea como en el WPF");
    assert!(!tmp.join("config").exists(), "no se guarda como elegida");
}

/// Sin red hasta que se cancela: deja la partida en «Preparando».
struct Waiting;

impl kero_minecraft::Fetcher for Waiting {
    fn fetch(
        &self,
        _: &str,
        _: u64,
        _: &mut dyn std::io::Write,
        cancel: &kero_minecraft::Cancel,
    ) -> Result<(), kero_minecraft::McError> {
        while !cancel.is_cancelled() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        cancel.check()
    }
}

#[test]
fn a_profile_in_use_is_not_deleted_nor_renamed_and_next_does_not_update() {
    let tmp = TempDir::new("in-use");
    let (app, w) = app();
    let dest = tmp.join("tecni");
    fs::create_dir_all(&dest).unwrap();
    set_library(&app, &dest);
    let rev = |w: &WebviewWindow<MockRuntime>| invoke(w, "reload_library", json!({})).unwrap()["revision"].clone();
    for name in ["Jugando", "Otro"] {
        let mut p = profile(name);
        p["game"] = json!({ "minecraftVersion": "1.21.1", "loader": "vanilla", "loaderVersion": null });
        invoke(&w, "profile_create", json!({ "input": p, "baseRevision": rev(&w) })).unwrap();
    }
    invoke(&w, "account_set_offline_name", json!({ "name": "Kero_01", "baseRevision": rev(&w) })).unwrap();
    let play = app.state::<super::Play>();
    play.0
        .start(
            &dest,
            "Jugando",
            None,
            kero_play::PlayConfig {
                fetcher: std::sync::Arc::new(Waiting),
                platform: kero_minecraft::Platform::current().unwrap(),
                spawn: kero_minecraft::GameProcess::spawn,
                join: None,
            },
        )
        .unwrap();

    let e = invoke(&w, "profile_delete", json!({ "id": "Jugando", "baseRevision": rev(&w) })).unwrap_err();
    assert_eq!(e["code"], "in_use");
    let e = invoke(&w, "profile_update", json!({ "id": "Jugando", "input": edit("Nuevo"), "baseRevision": rev(&w) })).unwrap_err();
    assert_eq!(e["code"], "in_use");
    assert!(dest.join("Instances/Jugando").is_dir());
    // Cambiar icono o RAM sí se puede, y otro perfil se puede borrar.
    invoke(&w, "profile_update", json!({ "id": "Jugando", "input": edit("Jugando"), "baseRevision": rev(&w) })).unwrap();
    invoke(&w, "profile_delete", json!({ "id": "Otro", "baseRevision": rev(&w) })).unwrap();
    // Actualizar cerraría Next a media descarga.
    if cfg!(windows) {
        let e = invoke(&w, "update_install", json!({})).unwrap_err();
        assert_eq!(e["code"], "busy");
    }

    play.0.cancel();
    while play.0.status().is_busy() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    invoke(&w, "profile_delete", json!({ "id": "Jugando", "baseRevision": rev(&w) })).unwrap();
    assert!(!dest.join("Instances/Jugando").exists());
}

/// Renovar el token tarda lo que se le diga: avisa al empezar y espera permiso para acabar.
struct SlowRefresh {
    started: std::sync::mpsc::SyncSender<()>,
    go: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
    refreshes: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl kero_auth::Transport for SlowRefresh {
    fn send(&self, req: &kero_auth::Request) -> Result<kero_auth::Response, kero_auth::AuthError> {
        let refresh = matches!(&req.body, kero_auth::Body::Json(v) if v.get("refresh_token").is_some());
        if req.url.contains("/auth/v1/token") {
            let (token, expires) = if refresh {
                self.refreshes.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let _ = self.started.send(());
                let _ = self.go.lock().unwrap().recv();
                ("r3", 3600)
            } else {
                // Entra ya caducada: lo siguiente la renueva.
                ("r2", 1)
            };
            let body = json!({"access_token": "a", "refresh_token": token, "expires_in": expires,
                              "user": {"id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"}});
            return Ok((200, body.to_string().into_bytes()));
        }
        FakeAuth.send(req)
    }
}

#[test]
fn renewing_the_token_does_not_undo_what_the_player_chose() {
    use crate::accounts::{Accounts, Active};
    use kero_auth::AccountKind::Tecnistudio;
    let (tx, started) = std::sync::mpsc::sync_channel(10);
    let (go, rx) = std::sync::mpsc::channel();
    let refreshes = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let t = SlowRefresh { started: tx, go: std::sync::Mutex::new(rx), refreshes: refreshes.clone() };
    let a = Accounts::memory(Box::new(t), Some("clave-de-prueba"));
    a.login_tecnistudio("a@b.c", "bien").unwrap();

    // Dos a la vez: una sola renovación. Mientras, el jugador pasa a offline y así se queda.
    std::thread::scope(|s| {
        let one = s.spawn(|| a.session_for(Tecnistudio));
        let two = s.spawn(|| a.session_for(Tecnistudio));
        started.recv().unwrap();
        a.set_active(Active::Offline).unwrap();
        go.send(()).unwrap();
        assert!(one.join().unwrap().is_ok() && two.join().unwrap().is_ok());
    });
    assert_eq!(refreshes.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(a.active(), Active::Offline);

    // Cerrar sesión a media renovación: no vuelve sola.
    a.login_tecnistudio("a@b.c", "bien").unwrap();
    std::thread::scope(|s| {
        let one = s.spawn(|| a.session_for(Tecnistudio));
        started.recv().unwrap();
        a.logout(Tecnistudio);
        go.send(()).unwrap();
        assert!(one.join().unwrap().is_err());
    });
    assert!(a.view().tecnistudio.is_none());
    assert_eq!(a.active(), Active::Offline);
}
