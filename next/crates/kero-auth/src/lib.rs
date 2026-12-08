//! Cuentas de KeroLauncher Next.
//!
//! - **Microsoft** (cuenta premium de Minecraft): inicio de sesión de Microsoft en una ventana
//!   (la app la abre y recoge el código de la redirección), luego Xbox Live, XSTS y Minecraft
//!   Services, como el launcher oficial y CmlLib en el WPF. Solo se ofrece en Windows por ahora.
//! - **TecniStudio**: correo y contraseña contra Supabase, como el WPF (`AuthService`). El nombre
//!   sale de la tabla `perfiles`.
//!
//! Este crate solo habla con los servidores y devuelve sesiones. No guarda nada: la app guarda el
//! *refresh token* en el almacén de credenciales del sistema y nunca lo muestra ni lo escribe en
//! registros. Los `Debug` de las sesiones ocultan los tokens.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod microsoft;
pub mod skin;
pub mod tecnistudio;

/// Tipo de cuenta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccountKind {
    Microsoft,
    Tecnistudio,
}

/// Sesión lista para jugar.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub kind: AccountKind,
    /// Nombre en el juego.
    pub name: String,
    /// UUID sin guiones.
    pub uuid: String,
    pub access_token: String,
    /// Para renovar sin volver a pedir la contraseña.
    pub refresh_token: String,
    /// Segundos Unix en los que caduca `access_token`.
    pub expires_at: u64,
    /// Xbox user id (solo Microsoft).
    pub xuid: Option<String>,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("uuid", &self.uuid)
            .field("access_token", &"<oculto>")
            .field("refresh_token", &"<oculto>")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

impl Session {
    /// ¿Sigue valiendo dentro de `margin` segundos?
    pub fn valid_for(&self, now: u64, margin: u64) -> bool {
        self.expires_at > now + margin
    }
    /// `user_type` de Minecraft.
    pub fn user_type(&self) -> &'static str {
        match self.kind {
            AccountKind::Microsoft => "msa",
            AccountKind::Tecnistudio => "mojang",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthErrorCode {
    /// Correo o contraseña incorrectos, o sesión caducada: hay que volver a entrar.
    InvalidCredentials,
    /// La cuenta de Microsoft no tiene Minecraft.
    NoMinecraft,
    /// La cuenta de Microsoft no tiene perfil de Xbox o es de menor sin permiso.
    Xbox,
    /// Sin conexión o servidor caído.
    Network,
    /// Respuesta inesperada del servidor.
    Server,
    /// El usuario cerró la ventana o canceló.
    Cancelled,
    /// No disponible en este sistema o en esta compilación.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthError {
    pub code: AuthErrorCode,
    pub message: String,
}

impl AuthError {
    pub fn new(code: AuthErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AuthError {}

/// Petición HTTP. Solo HTTPS.
#[derive(Debug, Clone)]
pub enum Body {
    None,
    Json(Value),
    Form(Vec<(String, String)>),
}

#[derive(Clone)]
pub struct Request {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Body,
}

impl fmt::Debug for Request {
    // Las cabeceras y los cuerpos llevan tokens o contraseñas: no se muestran.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.method, self.url)
    }
}

/// Respuesta: código y cuerpo.
pub type Response = (u16, Vec<u8>);

/// Transporte HTTP; en las pruebas se sustituye por uno falso.
pub trait Transport: Send + Sync {
    fn send(&self, req: &Request) -> Result<Response, AuthError>;
}

/// Transporte real (ureq + rustls).
pub struct HttpTransport {
    agent: ureq::Agent,
}

impl Default for HttpTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpTransport {
    pub fn new() -> Self {
        Self {
            agent: ureq::AgentBuilder::new()
                .timeout(std::time::Duration::from_secs(30))
                .redirects(0)
                .user_agent(concat!("KeroLauncherNext/", env!("CARGO_PKG_VERSION")))
                .build(),
        }
    }
}

impl Transport for HttpTransport {
    fn send(&self, req: &Request) -> Result<Response, AuthError> {
        if !req.url.starts_with("https://") {
            return Err(AuthError::new(AuthErrorCode::Server, "Solo se usa HTTPS."));
        }
        let mut r = self.agent.request(req.method, &req.url);
        for (k, v) in &req.headers {
            r = r.set(k, v);
        }
        let res = match &req.body {
            Body::None => r.call(),
            Body::Json(v) => r.send_string(&v.to_string()),
            Body::Form(pairs) => {
                let p: Vec<(&str, &str)> = pairs
                    .iter()
                    .map(|(a, b)| (a.as_str(), b.as_str()))
                    .collect();
                r.send_form(&p)
            }
        };
        let resp = match res {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(e) => {
                return Err(AuthError::new(
                    AuthErrorCode::Network,
                    format!("No se pudo conectar: {}", short_net(&e)),
                ))
            }
        };
        let status = resp.status();
        let mut buf = Vec::new();
        use std::io::Read;
        resp.into_reader()
            .take(4 * 1024 * 1024)
            .read_to_end(&mut buf)
            .map_err(|e| AuthError::new(AuthErrorCode::Network, e.to_string()))?;
        Ok((status, buf))
    }
}

fn short_net(e: &ureq::Error) -> String {
    match e {
        ureq::Error::Transport(t) => t.kind().to_string(),
        other => other.to_string(),
    }
}

pub(crate) fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(crate) fn parse(bytes: &[u8], what: &str) -> Result<Value, AuthError> {
    serde_json::from_slice(bytes).map_err(|_| {
        AuthError::new(
            AuthErrorCode::Server,
            format!("Respuesta no válida de {what}."),
        )
    })
}

pub(crate) fn str_field(v: &Value, path: &[&str], what: &str) -> Result<String, AuthError> {
    let mut cur = v;
    for p in path {
        cur = cur.get(p).unwrap_or(&Value::Null);
    }
    cur.as_str().map(str::to_owned).ok_or_else(|| {
        AuthError::new(
            AuthErrorCode::Server,
            format!("Falta un dato en la respuesta de {what}."),
        )
    })
}

pub(crate) fn json_req(method: &'static str, url: &str, body: Value) -> Request {
    Request {
        method,
        url: url.to_owned(),
        headers: vec![
            ("Accept".into(), "application/json".into()),
            ("Content-Type".into(), "application/json".into()),
        ],
        body: Body::Json(body),
    }
}
