//! Compartir un perfil con un código de 6 dígitos y crear uno desde un código, como el WPF
//! (`ShareService.cs`). El manifiesto se guarda en Supabase de TecniStudio con el mismo formato,
//! así que los códigos sirven entre el WPF y Next.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use kero_addons::curseforge;
use kero_addons::{Api, Kind, ModrinthHttp, Source, Target};
use kero_auth::tecnistudio::{ANON_KEY, SUPABASE_URL};
use kero_auth::{Body, HttpTransport, Request, Transport};
use kero_minecraft::{Cancel, Fetcher, HttpFetcher, McError, McErrorCode};
use kero_play::game_options::{self, GameOptions};
use kero_profiles::{
    create_profile, delete_profile, GameInput, IconInput, LoaderChoice, ProfileInput, SaveOptions,
};
use kero_storage::StoredLoader;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{Manager, Runtime, State};

use crate::addons::{api, blocking};
use crate::Library;

const MAX_MODS: usize = 500;
const MAX_OTHERS: usize = 200;

fn err(msg: impl Into<String>) -> McError {
    McError::new(McErrorCode::Network, msg)
}

fn key() -> Result<&'static str, McError> {
    ANON_KEY.filter(|k| !k.trim().is_empty()).ok_or_else(|| {
        McError::new(
            McErrorCode::NotPlayable,
            "Esta compilación de Next no incluye la conexión con TecniStudio.",
        )
    })
}

fn rpc(name: &str, body: Value) -> Result<(u16, Vec<u8>), McError> {
    let k = key()?;
    HttpTransport::new()
        .send(&Request {
            method: "POST",
            url: format!("{SUPABASE_URL}/rest/v1/rpc/{name}"),
            headers: vec![
                ("apikey".into(), k.into()),
                ("Authorization".into(), format!("Bearer {k}")),
            ],
            body: Body::Json(body),
        })
        .map_err(|e| err(format!("No se pudo conectar: {e}")))
}

pub fn valid_code(c: &str) -> bool {
    c.len() == 6 && c.bytes().all(|b| b.is_ascii_digit())
}

fn valid_version(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 48
        && v.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
}

fn loader_name(l: &StoredLoader) -> String {
    match l {
        StoredLoader::Vanilla => "Vanilla".into(),
        StoredLoader::Fabric => "Fabric".into(),
        StoredLoader::Quilt => "Quilt".into(),
        StoredLoader::Forge => "Forge".into(),
        StoredLoader::NeoForge => "NeoForge".into(),
        StoredLoader::Unknown(s) => s.clone(),
    }
}

// --- Compartir -----------------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ShareResult {
    pub code: String,
    pub mods: usize,
    pub shaders: usize,
    pub textures: usize,
    /// Archivos que no están en Modrinth ni en CurseForge.
    pub skipped: usize,
}

/// Entradas del manifiesto (`{ProjectId, VersionId, Fuente?}`) de una carpeta. Devuelve también
/// cuántos archivos no se reconocieron.
fn entries(game_dir: &std::path::Path, kind: Kind) -> Result<(Vec<Value>, usize), McError> {
    let files: Vec<_> = kero_addons::list_installed(game_dir, kind)
        .into_iter()
        .filter(|f| f.enabled)
        .collect();
    if files.is_empty() {
        return Ok((vec![], 0));
    }
    let mr = kero_addons::identify(&ModrinthHttp::new(), &files)
        .map_err(|_| err("No se pudo consultar Modrinth."))?;
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    let mut found = 0;
    for k in mr.values() {
        found += 1;
        if seen.insert(k.version_id.clone()) {
            out.push(json!({ "ProjectId": k.project_id, "VersionId": k.version_id }));
        }
    }
    let rest: Vec<_> = files.iter().filter(|f| !mr.contains_key(&f.file)).cloned().collect();
    if let (false, Ok(cf)) = (rest.is_empty(), api(Source::Curseforge)) {
        for k in curseforge::identify(cf.as_ref(), &rest).unwrap_or_default().values() {
            if k.version_id == "0" {
                continue;
            }
            found += 1;
            if seen.insert(format!("cf:{}", k.version_id)) {
                out.push(json!({ "ProjectId": k.project_id, "VersionId": k.version_id, "Fuente": "curseforge" }));
            }
        }
    }
    Ok((out, files.len().saturating_sub(found)))
}

fn upload(manifest: &Value) -> Result<Result<String, u16>, McError> {
    let (status, body) = rpc("crear_perfil_compartido", json!({ "p_manifest": manifest }))?;
    if !(200..300).contains(&status) {
        return Ok(Err(status));
    }
    let code: String = serde_json::from_slice(&body).unwrap_or_default();
    if !valid_code(&code) {
        return Err(err("El servidor devolvió un código no válido."));
    }
    Ok(Ok(code))
}

#[tauri::command]
pub async fn share_create<R: Runtime>(
    app: tauri::AppHandle<R>,
    profile_id: String,
    mods: bool,
    shaders: bool,
    textures: bool,
) -> Result<ShareResult, McError> {
    key()?;
    let p = profile(&app, &profile_id)?;
    blocking(move || {
        let dir = PathBuf::from(&p.game_dir.path);
        let pick = |on: bool, k: Kind| if on { entries(&dir, k) } else { Ok((vec![], 0)) };
        let (mut m, a) = pick(mods, Kind::Mod)?;
        let (mut s, b) = pick(shaders, Kind::Shader)?;
        let (mut t, c) = pick(textures, Kind::Resourcepack)?;
        let mut skipped = a + b + c;
        if m.len() + s.len() + t.len() == 0 {
            return Err(McError::new(McErrorCode::Rejected, "No hay nada que compartir."));
        }
        let build = |m: &Vec<Value>, s: &Vec<Value>, t: &Vec<Value>| {
            json!({
                "Formato": 1,
                "Nombre": p.name,
                "VersionMinecraft": p.minecraft_version,
                "Loader": loader_name(&p.loader),
                "VersionLoader": p.loader_version.clone().unwrap_or_default(),
                "Mods": m, "Shaders": s, "Texturas": t,
            })
        };
        let code = match upload(&build(&m, &s, &t))? {
            Ok(c) => c,
            // Como el WPF: si el servidor aún no acepta CurseForge, se comparte solo Modrinth.
            Err(st) if (400..500).contains(&st) => {
                let before = m.len() + s.len() + t.len();
                for l in [&mut m, &mut s, &mut t] {
                    l.retain(|x| x.get("Fuente").is_none());
                }
                let removed = before - (m.len() + s.len() + t.len());
                if removed == 0 || m.len() + s.len() + t.len() == 0 {
                    return Err(err(format!("El servidor respondió {st}.")));
                }
                skipped += removed;
                upload(&build(&m, &s, &t))?.map_err(|st| err(format!("El servidor respondió {st}.")))?
            }
            Err(st) => return Err(err(format!("El servidor respondió {st}."))),
        };
        Ok(ShareResult { code, mods: m.len(), shaders: s.len(), textures: t.len(), skipped })
    })
    .await
}

fn profile<R: Runtime>(
    app: &tauri::AppHandle<R>,
    id: &str,
) -> Result<kero_storage::StoredProfile, McError> {
    let folder = library(app)?;
    let store = kero_legacy::store::load_wpf(&folder)
        .map_err(|e| McError::new(McErrorCode::Io, e.to_string()))?;
    store
        .state
        .profiles
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| McError::new(McErrorCode::ProfileNotFound, "El perfil ya no existe."))
}

fn library<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<PathBuf, McError> {
    app.state::<Library>().0.lock().unwrap().clone().ok_or_else(|| {
        McError::new(McErrorCode::ProfileNotFound, "Elige primero la carpeta en Jugar.")
    })
}

// --- Importar ------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub source: Source,
    pub project_id: String,
    pub version_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub name: String,
    pub minecraft: String,
    pub loader: LoaderChoice,
    pub loader_version: String,
    pub files: Vec<(Kind, Entry)>,
}

/// Valor de `v[k]` sin distinguir mayúsculas (el WPF lee así).
fn field<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.as_object()?
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(k))
        .map(|(_, x)| x)
}

fn text(v: &Value, k: &str) -> String {
    match field(v, k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn bad(msg: &str) -> McError {
    McError::new(McErrorCode::Rejected, format!("El código no es válido: {msg}"))
}

/// Revisa el manifiesto como `ShareService.Validar` del WPF.
pub fn parse_manifest(v: &Value) -> Result<Manifest, McError> {
    if field(v, "Formato").and_then(Value::as_i64) != Some(1) {
        return Err(bad("formato no soportado."));
    }
    let minecraft = text(v, "VersionMinecraft");
    if !valid_version(&minecraft) {
        return Err(bad("versión de Minecraft inválida."));
    }
    let loader = match text(v, "Loader").to_ascii_lowercase().as_str() {
        "vanilla" => LoaderChoice::Vanilla,
        "fabric" => LoaderChoice::Fabric,
        "forge" => LoaderChoice::Forge,
        "neoforge" => LoaderChoice::NeoForge,
        "quilt" => LoaderChoice::Quilt,
        _ => return Err(bad("loader no soportado.")),
    };
    let loader_version = text(v, "VersionLoader");
    if !loader_version.is_empty() && !valid_version(&loader_version) {
        return Err(bad("versión de loader inválida."));
    }
    let mut files = vec![];
    for (k, kind, max) in [
        ("Mods", Kind::Mod, MAX_MODS),
        ("Shaders", Kind::Shader, MAX_OTHERS),
        ("Texturas", Kind::Resourcepack, MAX_OTHERS),
    ] {
        let list = field(v, k).and_then(Value::as_array).cloned().unwrap_or_default();
        if list.len() > max {
            return Err(bad("demasiados archivos."));
        }
        let mut seen = std::collections::HashSet::new();
        for e in &list {
            let (pid, vid, src) = (text(e, "ProjectId"), text(e, "VersionId"), text(e, "Fuente"));
            let digits = |s: &str| (1..=10).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
            let source = if src.eq_ignore_ascii_case("curseforge") {
                if !digits(&pid) || !digits(&vid) {
                    continue;
                }
                Source::Curseforge
            } else if src.is_empty() {
                if vid.len() != 8 || !vid.bytes().all(|b| b.is_ascii_alphanumeric()) {
                    continue;
                }
                Source::Modrinth
            } else {
                continue;
            };
            let key = format!("{source:?}:{}", vid.to_ascii_lowercase());
            if seen.insert(key) {
                files.push((kind, Entry { source, project_id: pid, version_id: vid }));
            }
        }
    }
    let mut name: String = text(v, "Nombre")
        .trim()
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect();
    name = name.trim_matches(|c| c == '.' || c == ' ').to_owned();
    if name.is_empty() {
        name = "Instancia importada".into();
    }
    name = name.chars().take(48).collect();
    Ok(Manifest { name, minecraft, loader, loader_version, files })
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub profile_id: String,
    pub name: String,
    pub installed: usize,
    /// Archivos que no se pudieron bajar.
    pub failed: Vec<String>,
}

/// Avance de la importación en marcha: archivos del código ya tratados.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportProgress {
    pub done: usize,
    pub total: usize,
    pub cancelling: bool,
}

/// Importación por código en marcha (una a la vez).
#[derive(Default)]
pub struct ShareImport(Mutex<Option<(ImportProgress, Cancel)>>);

impl ShareImport {
    fn begin(&self) -> Result<Cancel, McError> {
        let mut st = self.0.lock().unwrap();
        if st.is_some() {
            return Err(McError::new(McErrorCode::Busy, "Ya se está importando un código."));
        }
        let cancel = Cancel::new();
        *st = Some((ImportProgress::default(), cancel.clone()));
        Ok(cancel)
    }
    fn set(&self, done: usize, total: usize) {
        if let Some((p, _)) = self.0.lock().unwrap().as_mut() {
            (p.done, p.total) = (done, total);
        }
    }
    fn end(&self) {
        *self.0.lock().unwrap() = None;
    }
    pub fn is_busy(&self) -> bool {
        self.0.lock().unwrap().is_some()
    }
    fn view(&self) -> Option<ImportProgress> {
        self.0.lock().unwrap().as_ref().map(|(p, _)| p.clone())
    }
    fn cancel(&self) -> Option<ImportProgress> {
        if let Some((p, c)) = self.0.lock().unwrap().as_mut() {
            p.cancelling = true;
            c.cancel();
        }
        self.view()
    }
}

/// `null` si no se está importando nada.
#[tauri::command]
pub fn share_import_status(state: State<'_, ShareImport>) -> Option<ImportProgress> {
    state.view()
}

#[tauri::command]
pub fn share_import_cancel(state: State<'_, ShareImport>) -> Option<ImportProgress> {
    state.cancel()
}

/// Crea un perfil desde un código: baja el manifiesto, crea el perfil (nombre libre, 4 GB como el
/// WPF) y baja cada archivo con su hash. Si falla antes de crear el perfil, o se cancela, no queda
/// nada. El avance se consulta con `share_import_status`.
#[tauri::command]
pub async fn share_import<R: Runtime>(
    app: tauri::AppHandle<R>,
    code: String,
) -> Result<ImportResult, McError> {
    let code = code.trim().to_owned();
    if !valid_code(&code) {
        return Err(McError::new(McErrorCode::Rejected, "El código debe tener 6 dígitos."));
    }
    key()?;
    let dest = library(&app)?;
    let mem = crate::options::default_memory(&app.state::<crate::Prefs>());
    let options = crate::options::game_options(&app.state::<crate::Prefs>());
    let cancel = app.state::<ShareImport>().begin()?;
    let bg = app.clone();
    let result = blocking(move || {
        let (status, body) = rpc("obtener_perfil_compartido", json!({ "p_codigo": code }))?;
        cancel.check()?;
        if !(200..300).contains(&status) {
            return Err(err(format!("El servidor respondió {status}.")));
        }
        let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        if v.is_null() {
            return Err(McError::new(McErrorCode::ProfileNotFound, "El código no existe o ya expiró."));
        }
        let state = bg.state::<ShareImport>();
        fill(&dest, &parse_manifest(&v)?, mem, &options, &api, &HttpFetcher::new(), &cancel, &|d, t| {
            state.set(d, t)
        })
    })
    .await;
    app.state::<ShareImport>().end();
    result
}

/// Crea el perfil del manifiesto y baja sus archivos. Si se cancela, borra el perfil y su carpeta.
fn fill(
    dest: &Path,
    m: &Manifest,
    mem: u32,
    options: &GameOptions,
    api: &dyn Fn(Source) -> Result<Box<dyn Api>, McError>,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
    on: &dyn Fn(usize, usize),
) -> Result<ImportResult, McError> {
    let store = kero_legacy::store::load_wpf(dest)
        .map_err(|e| McError::new(McErrorCode::Io, e.to_string()))?;
    let taken = |n: &str| {
        kero_legacy::store::instance_dir(dest, n).exists()
            || store.state.profiles.iter().any(|p| p.name.eq_ignore_ascii_case(n))
    };
    let mut name = m.name.clone();
    let mut i = 1;
    while taken(&name) {
        name = format!("{} ({i})", m.name);
        i += 1;
    }
    let input = ProfileInput {
        name: name.clone(),
        game: Some(GameInput {
            minecraft_version: m.minecraft.clone(),
            loader: m.loader,
            loader_version: (!m.loader_version.is_empty()).then(|| m.loader_version.clone()),
        }),
        memory_mb: Some(mem),
        icon: IconInput::Default,
    };
    let saved = create_profile(dest, store.state.revision, &input, &SaveOptions::default())
        .map_err(|e| McError::new(McErrorCode::Rejected, e.message))?;
    let game_dir = kero_legacy::store::instance_dir(dest, &saved.profile_id);
    let _ = game_options::write_new(&game_dir, &m.minecraft, options);
    let loader = match m.loader {
        LoaderChoice::Vanilla => None,
        LoaderChoice::Fabric => Some("fabric"),
        LoaderChoice::Forge => Some("forge"),
        LoaderChoice::NeoForge => Some("neoforge"),
        LoaderChoice::Quilt => Some("quilt"),
    };
    let total = m.files.len();
    let mut installed = 0;
    let mut failed = vec![];
    for (n, (kind, e)) in m.files.iter().enumerate() {
        if cancel.is_cancelled() {
            break;
        }
        on(n, total);
        let t = Target { kind: *kind, minecraft: &m.minecraft, loader };
        let r = api(e.source).and_then(|a| {
            kero_addons::install(
                a.as_ref(),
                e.source,
                fetcher,
                &game_dir,
                &t,
                &e.project_id,
                Some(&e.version_id),
                cancel,
            )
        });
        match r {
            Ok(rep) => installed += rep.installed.len(),
            Err(x) => failed.push(format!("{} ({})", e.project_id, x.message)),
        }
    }
    on(total, total);
    if let Err(cancelled) = cancel.check() {
        // El perfil lo acabamos de crear aquí: borrarlo no toca nada del usuario.
        let revision = kero_legacy::store::load_wpf(dest)
            .map_err(|e| McError::new(McErrorCode::Io, e.to_string()))?
            .state
            .revision;
        delete_profile(dest, revision, &saved.profile_id, &SaveOptions::default())
            .map_err(|e| McError::new(McErrorCode::Io, e.message))?;
        // `delete_profile` solo borra la carpeta si el perfil ya la tenía apuntada.
        if game_dir.exists() {
            std::fs::remove_dir_all(&game_dir)
                .map_err(|e| McError::io("No se pudo borrar la carpeta", &e))?;
        }
        return Err(cancelled);
    }
    Ok(ImportResult { profile_id: saved.profile_id, name, installed, failed })
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn manifest_del_wpf() {
        let v = json!({
            "formato": 1, "Nombre": "Mi/pack.", "VersionMinecraft": "1.20.1", "Loader": "fabric",
            "VersionLoader": "0.15.0",
            "Mods": [
                {"ProjectId": "AANobbMI", "VersionId": "abcdEFGH"},
                {"ProjectId": "AANobbMI", "VersionId": "abcdEFGH"},
                {"ProjectId": "1850273", "VersionId": "555", "Fuente": "curseforge"},
                {"ProjectId": "x", "VersionId": "../../etc"},
                {"ProjectId": "1", "VersionId": "2", "Fuente": "otro"}
            ],
            "Texturas": [{"ProjectId": "p", "VersionId": "12345678"}]
        });
        let m = parse_manifest(&v).unwrap();
        assert_eq!(m.name, "Mi_pack");
        assert_eq!(m.loader, LoaderChoice::Fabric);
        assert_eq!(m.files.len(), 3);
        assert_eq!(m.files[1].1.source, Source::Curseforge);
        assert_eq!(m.files[2].0, Kind::Resourcepack);
        assert!(parse_manifest(&json!({"Formato": 2})).is_err());
        assert!(parse_manifest(&json!({"Formato": 1, "VersionMinecraft": "1.20", "Loader": "rift"})).is_err());
        assert!(valid_code("012345") && !valid_code("12a456") && !valid_code("1234567"));
    }

    struct NoApi;
    impl Api for NoApi {
        fn get(&self, _: &str) -> Result<Vec<u8>, McError> {
            Err(err("404"))
        }
        fn post_json(&self, _: &str, _: &Value) -> Result<Vec<u8>, McError> {
            Err(err("404"))
        }
    }
    impl Fetcher for NoApi {
        fn fetch(&self, _: &str, _: u64, _: &mut dyn std::io::Write, _: &Cancel) -> Result<(), McError> {
            Err(err("404"))
        }
    }

    #[test]
    fn avance_y_cancelar_sin_dejar_nada() {
        let dir = std::env::temp_dir().join(format!("kero-share-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Data")).unwrap();
        let m = parse_manifest(&json!({
            "Formato": 1, "Nombre": "Pack", "VersionMinecraft": "1.21.1", "Loader": "fabric",
            "VersionLoader": "0.16.5",
            "Mods": [
                {"ProjectId": "a", "VersionId": "11111111"},
                {"ProjectId": "b", "VersionId": "22222222"},
                {"ProjectId": "c", "VersionId": "33333333"}
            ]
        }))
        .unwrap();
        let api = |_: Source| Ok(Box::new(NoApi) as Box<dyn Api>);
        let seen = Mutex::new(vec![]);
        let cancel = Cancel::new();
        // Se cancela al empezar el segundo archivo.
        let e = fill(&dir, &m, 4096, &GameOptions::new(), &api, &NoApi, &cancel, &|d, t| {
            seen.lock().unwrap().push((d, t));
            if d == 1 {
                cancel.cancel();
            }
        })
        .unwrap_err();
        assert_eq!(e.code, McErrorCode::Cancelled, "{}", e.message);
        assert_eq!(seen.lock().unwrap()[..2], [(0, 3), (1, 3)]);
        assert!(kero_legacy::store::load_wpf(&dir).unwrap().state.profiles.is_empty());
        assert!(!kero_legacy::store::instance_dir(&dir, "Pack").exists());

        // Sin cancelar: el perfil queda y los que fallan se cuentan.
        let options = [("guiScale".to_owned(), "3".to_owned())].into();
        let r = fill(&dir, &m, 4096, &options, &api, &NoApi, &Cancel::new(), &|_, _| {}).unwrap();
        assert_eq!((r.name.as_str(), r.failed.len()), ("Pack", 3));
        let game_dir = kero_legacy::store::instance_dir(&dir, "Pack");
        assert_eq!(game_options::read(&game_dir).unwrap(), Some(options));
        assert_eq!(kero_legacy::store::load_wpf(&dir).unwrap().state.profiles.len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn una_importacion_a_la_vez() {
        let s = ShareImport::default();
        assert_eq!(s.view(), None);
        let c = s.begin().unwrap();
        assert_eq!(s.begin().unwrap_err().code, McErrorCode::Busy);
        s.set(2, 5);
        assert_eq!(s.cancel().unwrap(), ImportProgress { done: 2, total: 5, cancelling: true });
        assert!(c.is_cancelled());
        s.end();
        assert!(s.begin().is_ok());
    }
}
