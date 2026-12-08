//! Estadísticas de uso **voluntarias**, con el mismo contrato que `TecniLauncher.Analytics` del WPF
//! (mismos eventos, rutas `v1/…` y formato). Desactivadas por defecto: sin consentimiento no se
//! guarda ni se envía nada. Nunca devuelve errores a quien llama ni bloquea: el envío va en un hilo.
//!
//! Next tiene su propia identidad de instalación (el token del WPF está cifrado con DPAPI y Next
//! no lee secretos del launcher anterior). El estado va en `analytics.json` y la cola en
//! `analytics-queue.json` de la carpeta de configuración de Next; el token, en el llavero.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// API de estadísticas (la del WPF).
pub const ENDPOINT: &str = "https://tecnilauncher-analytics-api.benjamin14johan.workers.dev/";
/// Página de privacidad que enlaza Ajustes.
pub const PRIVACY_URL: &str = "https://tecnistudio.online/privacidad.html";

const TOKEN_KEY: &str = "analytics_token";
const PENDING_TOKEN_KEY: &str = "analytics_pending_revocation_token";
const STATE_FILE: &str = "analytics.json";
const QUEUE_FILE: &str = "analytics-queue.json";
const CONSENT_VERSION: i64 = 1;
const MAX_QUEUE: usize = 500;
const BATCH: usize = 25;
const MAX_AGE_MS: u64 = 7 * 24 * 3600 * 1000;
const MAX_REVOKE: i64 = 5;
const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_SESSION_SECS: u64 = 604_800;

/// Dónde guarda el token (en la app, el llavero del sistema).
pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: &str, value: &str);
    fn delete(&self, key: &str);
}

/// Envío HTTP (POST JSON). Devuelve el código de estado; 503 si no hubo respuesta.
pub trait Transport: Send + Sync {
    fn post(&self, path: &str, body: &Value, bearer: Option<&str>) -> u16;
}

/// `ureq` sin redirecciones contra [`ENDPOINT`].
pub struct HttpTransport {
    agent: ureq::Agent,
    base: String,
}

impl HttpTransport {
    pub fn new(base: &str) -> Self {
        Self {
            agent: ureq::AgentBuilder::new()
                .timeout(TIMEOUT)
                .redirects(0)
                .user_agent("TecniLauncher-Analytics/1")
                .build(),
            base: if base.ends_with('/') {
                base.to_owned()
            } else {
                format!("{base}/")
            },
        }
    }
}

impl Transport for HttpTransport {
    fn post(&self, path: &str, body: &Value, bearer: Option<&str>) -> u16 {
        let mut req = self
            .agent
            .post(&format!("{}{path}", self.base))
            .set("Content-Type", "application/json");
        if let Some(t) = bearer {
            req = req.set("Authorization", &format!("Bearer {t}"));
        }
        match req.send_string(&body.to_string()) {
            Ok(r) => r.status(),
            Err(ureq::Error::Status(code, _)) => code,
            Err(_) => 503,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
struct State {
    #[serde(default = "unknown")]
    consent: String,
    #[serde(default)]
    consent_version: i64,
    #[serde(default)]
    install_id: Option<String>,
    #[serde(default)]
    registered: bool,
    #[serde(default)]
    last_version_seen: Option<String>,
    #[serde(default)]
    pending_revocation_install_id: Option<String>,
    #[serde(default)]
    pending_revocation_attempts: i64,
}

fn unknown() -> String {
    "unknown".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Queued {
    event_id: String,
    event_type: String,
    session_id: String,
    app_version: String,
    os_family: String,
    occurred_at: String,
    properties: Map<String, Value>,
}

struct Inner {
    state: State,
    queue: Vec<Queued>,
}

/// Cliente de estadísticas. Barato de clonar.
#[derive(Clone)]
pub struct Analytics {
    dir: PathBuf,
    app_version: String,
    os_family: &'static str,
    session_id: String,
    started: SystemTime,
    secrets: Arc<dyn SecretStore>,
    http: Arc<dyn Transport>,
    inner: Arc<Mutex<Inner>>,
    /// Un envío a la vez (los demás esperan su turno).
    flushing: Arc<Mutex<()>>,
}

/// `windows`, `linux` o `macos`.
pub fn os_family() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

impl Analytics {
    pub fn new(
        dir: &Path,
        app_version: &str,
        secrets: Arc<dyn SecretStore>,
        http: Arc<dyn Transport>,
    ) -> Self {
        let mut state: State = read_json(&dir.join(STATE_FILE)).unwrap_or_default();
        if !["granted", "denied", "unknown"].contains(&state.consent.as_str()) {
            state.consent = unknown();
        }
        let queue: Vec<Queued> = read_json(&dir.join(QUEUE_FILE)).unwrap_or_default();
        let a = Self {
            dir: dir.to_path_buf(),
            app_version: app_version.to_owned(),
            os_family: os_family(),
            session_id: uuid(),
            started: SystemTime::now(),
            secrets,
            http,
            inner: Arc::new(Mutex::new(Inner { state, queue })),
            flushing: Arc::new(Mutex::new(())),
        };
        {
            let mut i = a.inner.lock().unwrap();
            if normalize(&mut i.queue) {
                a.save_queue(&i);
            }
        }
        a
    }

    pub fn enabled(&self) -> bool {
        self.inner.lock().unwrap().state.consent == "granted"
    }

    /// Al abrir el launcher: aviso de actualización, `launcher_started` y envío de lo pendiente.
    pub fn start(&self) {
        {
            let mut i = self.inner.lock().unwrap();
            let prev = i.state.last_version_seen.clone();
            if let Some(prev) = prev {
                if prev != self.app_version && i.state.consent == "granted" {
                    self.enqueue(
                        &mut i,
                        "launcher_updated",
                        json!({"previous_version": prev}),
                    );
                }
            }
            i.state.last_version_seen = Some(self.app_version.clone());
            self.save_state(&i);
        }
        self.track("launcher_started", json!({}));
        let me = self.clone();
        std::thread::spawn(move || {
            me.try_revoke();
            me.flush();
        });
    }

    /// El usuario activa las estadísticas en Ajustes.
    pub fn enable(&self) {
        {
            let mut i = self.inner.lock().unwrap();
            let reuse = i.state.consent == "granted"
                && i.state.install_id.is_some()
                && self.secrets.get(TOKEN_KEY).is_some_and(|t| !t.is_empty());
            i.state.consent = "granted".into();
            i.state.consent_version = CONSENT_VERSION;
            if !reuse {
                self.new_identity(&mut i);
            }
            self.save_state(&i);
            self.enqueue(
                &mut i,
                "consent_changed",
                json!({"consent_state": "enabled"}),
            );
        }
        self.flush_in_background();
    }

    /// Desactiva en el acto (vacía la cola) y pide al servidor borrar lo enviado. Devuelve `true`
    /// si el servidor confirmó el borrado (o no había nada que borrar).
    pub fn disable(&self) -> bool {
        let pending = {
            let mut i = self.inner.lock().unwrap();
            i.state.consent = "denied".into();
            i.state.consent_version = CONSENT_VERSION;
            i.queue.clear();
            self.save_queue(&i);
            if i.state.install_id.is_some() {
                if let Some(t) = self.secrets.get(TOKEN_KEY).filter(|t| !t.is_empty()) {
                    i.state.pending_revocation_install_id = i.state.install_id.clone();
                    i.state.pending_revocation_attempts = 0;
                    self.secrets.set(PENDING_TOKEN_KEY, &t);
                }
                self.secrets.delete(TOKEN_KEY);
            }
            i.state.install_id = None;
            i.state.registered = false;
            self.save_state(&i);
            i.state.pending_revocation_install_id.is_some()
        };
        !pending || self.try_revoke()
    }

    /// Al cerrar el launcher (solo encola).
    pub fn session_ended(&self) {
        let secs = SystemTime::now()
            .duration_since(self.started)
            .map(|d| d.as_secs())
            .unwrap_or(0)
            .min(MAX_SESSION_SECS);
        self.track("session_ended", json!({"duration_seconds": secs}));
    }

    pub fn game_launch_requested(&self, minecraft: &str, loader: &str) {
        self.track(
            "game_launch_requested",
            json!({"minecraft_version": map_version(minecraft), "loader_type": map_loader(loader)}),
        );
        self.flush_in_background();
    }

    pub fn game_process_started(&self) {
        self.track("game_process_started", json!({}));
        self.flush_in_background();
    }

    /// `category`: una de [`ERROR_CATEGORIES`]; otra cosa se envía como `unknown`.
    pub fn game_launch_failed(&self, category: &str) {
        let c = if ERROR_CATEGORIES.contains(&category) {
            category
        } else {
            "unknown"
        };
        self.track("game_launch_failed", json!({"error_category": c}));
        self.flush_in_background();
    }

    fn track(&self, kind: &str, props: Value) {
        let mut i = self.inner.lock().unwrap();
        if i.state.consent == "granted" {
            self.enqueue(&mut i, kind, props);
        }
    }

    fn enqueue(&self, i: &mut Inner, kind: &str, props: Value) {
        i.queue.push(Queued {
            event_id: uuid(),
            event_type: kind.into(),
            session_id: self.session_id.clone(),
            app_version: self.app_version.clone(),
            os_family: self.os_family.into(),
            occurred_at: timestamp(now_ms()),
            properties: props.as_object().cloned().unwrap_or_default(),
        });
        normalize(&mut i.queue);
        self.save_queue(i);
    }

    fn new_identity(&self, i: &mut Inner) {
        i.state.install_id = Some(uuid());
        i.state.registered = false;
        self.secrets.set(TOKEN_KEY, &token());
    }

    fn flush_in_background(&self) {
        let me = self.clone();
        std::thread::spawn(move || me.flush());
    }

    /// Envía la cola por lotes. Uno a la vez.
    pub fn flush(&self) {
        let _turn = self.flushing.lock().unwrap_or_else(|e| e.into_inner());
        self.flush_inner();
    }

    fn flush_inner(&self) {
        if !self.enabled() || !self.ensure_registered() {
            return;
        }
        let mut reregistered = false;
        for _ in 0..(MAX_QUEUE / BATCH + 2) {
            let (batch, id, tok) = {
                let mut i = self.inner.lock().unwrap();
                if i.state.consent != "granted" {
                    return;
                }
                if normalize(&mut i.queue) {
                    self.save_queue(&i);
                }
                let b: Vec<Queued> = i.queue.iter().take(BATCH).cloned().collect();
                (b, i.state.install_id.clone(), self.secrets.get(TOKEN_KEY))
            };
            let (Some(id), Some(tok)) = (id, tok) else {
                return;
            };
            if batch.is_empty() {
                return;
            }
            let events: Vec<Value> = batch.iter().map(|e| wire(e, &id)).collect();
            let body = json!({"schema_version": 1, "install_id": id, "events": events});
            match self.http.post("v1/events", &body, Some(&tok)) {
                200 => {
                    let mut i = self.inner.lock().unwrap();
                    i.queue
                        .retain(|e| !batch.iter().any(|b| b.event_id == e.event_id));
                    self.save_queue(&i);
                }
                401 if !reregistered => {
                    reregistered = true;
                    {
                        let mut i = self.inner.lock().unwrap();
                        if i.state.consent != "granted" {
                            return;
                        }
                        self.new_identity(&mut i);
                        self.save_state(&i);
                    }
                    if !self.ensure_registered() {
                        return;
                    }
                }
                _ => return,
            }
        }
    }

    fn ensure_registered(&self) -> bool {
        for attempt in 0..2 {
            let (id, tok) = {
                let mut i = self.inner.lock().unwrap();
                if i.state.consent != "granted" {
                    return false;
                }
                if i.state.registered {
                    return true;
                }
                if i.state.install_id.is_none()
                    || self.secrets.get(TOKEN_KEY).map_or(true, |t| t.is_empty())
                {
                    self.new_identity(&mut i);
                    self.save_state(&i);
                }
                (i.state.install_id.clone(), self.secrets.get(TOKEN_KEY))
            };
            let (Some(id), Some(tok)) = (id, tok) else {
                return false;
            };
            let body = json!({
                "schema_version": 1, "install_id": id, "revocation_token": tok,
                "app_version": self.app_version, "consent_version": CONSENT_VERSION,
            });
            match self.http.post("v1/installations/register", &body, None) {
                201 => {
                    let mut i = self.inner.lock().unwrap();
                    if i.state.consent != "granted" || i.state.install_id.as_ref() != Some(&id) {
                        return false;
                    }
                    i.state.registered = true;
                    self.save_state(&i);
                    return true;
                }
                409 if attempt == 0 => {
                    let mut i = self.inner.lock().unwrap();
                    if i.state.consent != "granted" || i.state.install_id.as_ref() != Some(&id) {
                        return false;
                    }
                    self.new_identity(&mut i);
                    self.save_state(&i);
                }
                _ => return false,
            }
        }
        false
    }

    /// Un intento de borrar en el servidor la instalación desactivada.
    fn try_revoke(&self) -> bool {
        let (id, tok) = {
            let mut i = self.inner.lock().unwrap();
            let Some(id) = i.state.pending_revocation_install_id.clone() else {
                return false;
            };
            let tok = self
                .secrets
                .get(PENDING_TOKEN_KEY)
                .filter(|t| !t.is_empty());
            if tok.is_none() || i.state.pending_revocation_attempts >= MAX_REVOKE {
                self.clear_revocation(&mut i);
                return false;
            }
            i.state.pending_revocation_attempts += 1;
            self.save_state(&i);
            (id, tok.unwrap())
        };
        let code = self.http.post(
            "v1/installations/revoke",
            &json!({"schema_version": 1, "install_id": id}),
            Some(&tok),
        );
        let mut i = self.inner.lock().unwrap();
        if i.state.pending_revocation_install_id.as_ref() != Some(&id) {
            return code == 200;
        }
        if code == 200 || code == 401 || i.state.pending_revocation_attempts >= MAX_REVOKE {
            // 401 o sin intentos: se abandona (el servidor borra los datos a los 30 días).
            self.clear_revocation(&mut i);
        }
        code == 200
    }

    fn clear_revocation(&self, i: &mut Inner) {
        i.state.pending_revocation_install_id = None;
        i.state.pending_revocation_attempts = 0;
        self.secrets.delete(PENDING_TOKEN_KEY);
        self.save_state(i);
    }

    fn save_state(&self, i: &Inner) {
        write_json(&self.dir.join(STATE_FILE), &i.state);
    }

    fn save_queue(&self, i: &Inner) {
        write_json(&self.dir.join(QUEUE_FILE), &i.queue);
    }
}

fn wire(e: &Queued, install_id: &str) -> Value {
    json!({
        "schema_version": 1, "event_id": e.event_id, "event_type": e.event_type,
        "install_id": install_id, "session_id": e.session_id, "app_version": e.app_version,
        "os_family": e.os_family, "occurred_at": e.occurred_at, "properties": e.properties,
    })
}

/// Quita caducados, repetidos y los más viejos por encima del máximo. `true` si cambió algo.
fn normalize(q: &mut Vec<Queued>) -> bool {
    let before = q.len();
    let limit = now_ms().saturating_sub(MAX_AGE_MS);
    let mut seen = std::collections::HashSet::new();
    q.retain(|e| {
        !e.event_id.is_empty()
            && parse_timestamp(&e.occurred_at).is_some_and(|t| t >= limit)
            && seen.insert(e.event_id.clone())
    });
    if q.len() > MAX_QUEUE {
        let extra = q.len() - MAX_QUEUE;
        q.drain(..extra);
    }
    q.len() != before
}

pub const ERROR_CATEGORIES: [&str; 7] = [
    "authentication",
    "java_missing",
    "invalid_configuration",
    "download_failure",
    "process_start_failure",
    "timeout",
    "unknown",
];

pub fn map_loader(loader: &str) -> &'static str {
    match loader.trim().to_lowercase().as_str() {
        "" => "unknown",
        "vanilla" => "vanilla",
        "forge" => "forge",
        "neoforge" => "neoforge",
        "fabric" => "fabric",
        "quilt" => "quilt",
        _ => "other",
    }
}

/// `1.21`, `1.21.1`, `1.21-pre1`, `1.21-rc-2`, `24w14a`; otra cosa → `other`.
pub fn map_version(v: &str) -> String {
    fn num(s: &str) -> bool {
        (1..=2).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
    }
    let ok = (|| {
        let b = v.as_bytes();
        if b.len() == 6
            && b[..2].iter().all(u8::is_ascii_digit)
            && b[2] == b'w'
            && b[3..5].iter().all(u8::is_ascii_digit)
            && b[5].is_ascii_lowercase()
        {
            return true;
        }
        let (main, suffix) = match v.split_once('-') {
            Some((m, s)) => (m, Some(s)),
            None => (v, None),
        };
        let parts: Vec<&str> = main.split('.').collect();
        if !(2..=3).contains(&parts.len()) || !parts.iter().all(|p| num(p)) {
            return false;
        }
        match suffix {
            None => true,
            Some(s) => ["pre", "rc", "snapshot"].iter().any(|k| {
                s.strip_prefix(k)
                    .map(|r| r.strip_prefix('-').unwrap_or(r))
                    .is_some_and(num)
            }),
        }
    })();
    if ok {
        v.to_owned()
    } else {
        "other".into()
    }
}

fn read_json<T: for<'de> Deserialize<'de>>(p: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}

fn write_json<T: Serialize>(p: &Path, v: &T) {
    let _ = (|| -> std::io::Result<()> {
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(v).map_err(std::io::Error::other)?)?;
        std::fs::rename(&tmp, p)
    })();
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    let _ = getrandom::getrandom(&mut b);
    b
}

fn uuid() -> String {
    let mut b: [u8; 16] = random();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

/// 32 bytes aleatorios en base64url sin relleno (como `Base64Url.EncodeToString`).
fn token() -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let b: [u8; 32] = random();
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..=c.len() {
            out.push(A[(n >> (18 - 6 * k) & 63) as usize] as char);
        }
    }
    out
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// `yyyy-MM-ddTHH:mm:ss.fffZ` en UTC.
fn timestamp(ms: u64) -> String {
    let (secs, milli) = (ms / 1000, ms % 1000);
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    // Días desde 1970 → fecha civil (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{milli:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn parse_timestamp(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() != 24 || b[23] != b'Z' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (hh, mm, ss, ms) = (n(11..13)?, n(14..16)?, n(17..19)?, n(20..23)?);
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let total = ((days * 86_400 + hh * 3600 + mm * 60 + ss) * 1000 + ms).max(0);
    Some(total as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Mem(Mutex<HashMap<String, String>>);
    impl SecretStore for Mem {
        fn get(&self, k: &str) -> Option<String> {
            self.0.lock().unwrap().get(k).cloned()
        }
        fn set(&self, k: &str, v: &str) {
            self.0.lock().unwrap().insert(k.into(), v.into());
        }
        fn delete(&self, k: &str) {
            self.0.lock().unwrap().remove(k);
        }
    }

    #[derive(Default)]
    struct Fake(Mutex<Vec<(String, Value, Option<String>)>>);
    impl Transport for Fake {
        fn post(&self, path: &str, body: &Value, bearer: Option<&str>) -> u16 {
            self.0
                .lock()
                .unwrap()
                .push((path.into(), body.clone(), bearer.map(Into::into)));
            match path {
                "v1/installations/register" => 201,
                _ => 200,
            }
        }
    }

    fn dir() -> PathBuf {
        std::env::temp_dir().join(format!(
            "kero-analytics-{}-{}",
            std::process::id(),
            now_ms()
        ))
    }

    #[test]
    fn nothing_is_stored_or_sent_without_consent() {
        let d = dir();
        let http = Arc::new(Fake::default());
        let a = Analytics::new(&d, "1.0.0", Arc::new(Mem::default()), http.clone());
        a.game_launch_requested("1.21.1", "Fabric");
        a.flush();
        assert!(http.0.lock().unwrap().is_empty());
        assert!(!a.enabled());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn enable_registers_sends_and_disable_revokes() {
        let d = dir();
        let http = Arc::new(Fake::default());
        let secrets = Arc::new(Mem::default());
        let a = Analytics::new(&d, "1.0.0", secrets.clone(), http.clone());
        a.enable();
        a.game_launch_requested("1.21.1", "Fabric");
        a.game_launch_failed("raro");
        a.flush();
        {
            let calls = http.0.lock().unwrap();
            let reg = calls
                .iter()
                .find(|c| c.0 == "v1/installations/register")
                .unwrap();
            assert!(reg.2.is_none(), "el registro va sin token en la cabecera");
            let tok = secrets.get(TOKEN_KEY).unwrap();
            assert_eq!(reg.1["revocation_token"], tok.as_str());
            let events: Vec<&Value> = calls
                .iter()
                .filter(|c| c.0 == "v1/events")
                .flat_map(|c| c.1["events"].as_array().unwrap())
                .collect();
            let kinds: Vec<&str> = events
                .iter()
                .map(|e| e["event_type"].as_str().unwrap())
                .collect();
            assert!(kinds.contains(&"consent_changed"));
            let req = events
                .iter()
                .find(|e| e["event_type"] == "game_launch_requested")
                .unwrap();
            assert_eq!(req["properties"]["loader_type"], "fabric");
            assert_eq!(req["properties"]["minecraft_version"], "1.21.1");
            let fail = events
                .iter()
                .find(|e| e["event_type"] == "game_launch_failed")
                .unwrap();
            assert_eq!(fail["properties"]["error_category"], "unknown");
            assert_eq!(
                parse_timestamp(req["occurred_at"].as_str().unwrap()).is_some(),
                true
            );
        }
        assert!(a.disable());
        assert!(!a.enabled());
        assert!(secrets.get(TOKEN_KEY).is_none());
        assert!(secrets.get(PENDING_TOKEN_KEY).is_none());
        assert!(http
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.0 == "v1/installations/revoke"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn mappings_and_time_format() {
        assert_eq!(map_version("1.20.1"), "1.20.1");
        assert_eq!(map_version("1.21-pre1"), "1.21-pre1");
        assert_eq!(map_version("1.21-rc-2"), "1.21-rc-2");
        assert_eq!(map_version("24w14a"), "24w14a");
        assert_eq!(map_version("1.8.9-forge"), "other");
        assert_eq!(map_loader("NeoForge"), "neoforge");
        assert_eq!(map_loader("liteloader"), "other");
        assert_eq!(timestamp(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(timestamp(1_709_251_200_123), "2024-03-01T00:00:00.123Z");
        assert_eq!(
            parse_timestamp("2024-03-01T00:00:00.123Z"),
            Some(1_709_251_200_123)
        );
        assert_eq!(token().len(), 43);
        assert_eq!(uuid().len(), 36);
    }
}
