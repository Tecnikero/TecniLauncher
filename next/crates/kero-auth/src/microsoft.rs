//! Cuenta Microsoft → Xbox Live → XSTS → Minecraft, como el launcher oficial (y CmlLib en el WPF).
//!
//! Inicio de sesión con **código de dispositivo**: Next muestra un código y abre
//! `microsoft.com/link` en el navegador del sistema, donde funcionan la contraseña, las llaves de
//! acceso (passkeys) y Windows Hello. Una ventana integrada no sirve: las passkeys de Microsoft
//! (`login.microsoft.com/consumers/fido`) se quedan en blanco en WebView2.
//!
//! 1. [`start_device`] pide el código.
//! 2. [`poll_device`] pregunta cada `interval` segundos hasta que el usuario termina.
//! 3. [`refresh`] renueva con el *refresh token* guardado, sin navegador.

use serde_json::{json, Value};

use crate::{
    json_req, now_unix, parse, str_field, AccountKind, AuthError, AuthErrorCode, Body, Request,
    Session, Transport,
};

/// Cliente público del launcher de Minecraft (el mismo que usan CmlLib y otros launchers).
pub const CLIENT_ID: &str = "00000000402b5328";
pub const SCOPE: &str = "service::user.auth.xboxlive.com::MBI_SSL";
const TOKEN_URL: &str = "https://login.live.com/oauth20_token.srf";
const XBL_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";

const DEVICE_URL: &str = "https://login.live.com/oauth20_connect.srf";

/// Código para que el usuario lo escriba en [`DeviceCode::verification_uri`].
#[derive(Clone)]
pub struct DeviceCode {
    pub user_code: String,
    pub verification_uri: String,
    /// Segundos entre consultas.
    pub interval: u64,
    pub expires_in: u64,
    device_code: String,
}

impl std::fmt::Debug for DeviceCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "DeviceCode({}, {})",
            self.user_code, self.verification_uri
        )
    }
}

/// Pide un código de dispositivo.
pub fn start_device(t: &dyn Transport) -> Result<DeviceCode, AuthError> {
    let (status, body) = t.send(&form_req(
        DEVICE_URL,
        vec![
            ("client_id", CLIENT_ID),
            ("scope", SCOPE),
            ("response_type", "device_code"),
        ],
    ))?;
    let v = ok_json(status, &body, "Microsoft")?;
    let uri = str_field(&v, &["verification_uri"], "Microsoft")?;
    if !uri.starts_with("https://") {
        return Err(AuthError::new(
            AuthErrorCode::Server,
            "Microsoft dio una dirección no válida.",
        ));
    }
    Ok(DeviceCode {
        user_code: str_field(&v, &["user_code"], "Microsoft")?,
        verification_uri: uri,
        interval: v
            .get("interval")
            .and_then(Value::as_u64)
            .unwrap_or(5)
            .clamp(1, 60),
        expires_in: v.get("expires_in").and_then(Value::as_u64).unwrap_or(900),
        device_code: str_field(&v, &["device_code"], "Microsoft")?,
    })
}

/// Una consulta: `Ok(None)` si el usuario aún no terminó.
pub fn poll_device(t: &dyn Transport, code: &DeviceCode) -> Result<Option<Session>, AuthError> {
    let (status, body) = t.send(&form_req(
        TOKEN_URL,
        vec![
            ("client_id", CLIENT_ID),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("device_code", &code.device_code),
        ],
    ))?;
    if status == 400 {
        let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        return match v.get("error").and_then(Value::as_str) {
            Some("authorization_pending") | Some("slow_down") => Ok(None),
            Some("authorization_declined") => Err(AuthError::new(
                AuthErrorCode::Cancelled,
                "Se rechazó el inicio de sesión en Microsoft.",
            )),
            Some("expired_token") => Err(AuthError::new(
                AuthErrorCode::Cancelled,
                "El código caducó. Vuelve a intentarlo.",
            )),
            _ => Err(AuthError::new(
                AuthErrorCode::Server,
                "Microsoft rechazó el código.",
            )),
        };
    }
    let v = ok_json(status, &body, "Microsoft")?;
    let live = LiveTokens {
        access: str_field(&v, &["access_token"], "Microsoft")?,
        refresh: str_field(&v, &["refresh_token"], "Microsoft")?,
    };
    finish(t, live).map(Some)
}

/// Renueva con el *refresh token* guardado.
pub fn refresh(t: &dyn Transport, refresh_token: &str) -> Result<Session, AuthError> {
    let (status, body) = t.send(&form_req(
        TOKEN_URL,
        vec![
            ("client_id", CLIENT_ID),
            ("scope", SCOPE),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
        ],
    ))?;
    if status == 400 || status == 401 {
        return Err(AuthError::new(
            AuthErrorCode::InvalidCredentials,
            "La sesión de Microsoft caducó. Vuelve a iniciar sesión.",
        ));
    }
    let v = ok_json(status, &body, "Microsoft")?;
    finish(
        t,
        LiveTokens {
            access: str_field(&v, &["access_token"], "Microsoft")?,
            refresh: str_field(&v, &["refresh_token"], "Microsoft")?,
        },
    )
}

fn form_req(url: &str, pairs: Vec<(&str, &str)>) -> Request {
    Request {
        method: "POST",
        url: url.to_owned(),
        headers: vec![("Accept".into(), "application/json".into())],
        body: Body::Form(
            pairs
                .into_iter()
                .map(|(a, b)| (a.to_owned(), b.to_owned()))
                .collect(),
        ),
    }
}

struct LiveTokens {
    access: String,
    refresh: String,
}

fn finish(t: &dyn Transport, live: LiveTokens) -> Result<Session, AuthError> {
    // Xbox Live. Con este cliente el ticket va tal cual; algunos servidores piden «t=».
    let mut xbl = None;
    for ticket in [live.access.clone(), format!("t={}", live.access)] {
        let (status, body) = t.send(&json_req(
            "POST",
            XBL_URL,
            json!({
                "Properties": {
                    "AuthMethod": "RPS",
                    "SiteName": "user.auth.xboxlive.com",
                    "RpsTicket": ticket
                },
                "RelyingParty": "http://auth.xboxlive.com",
                "TokenType": "JWT"
            }),
        ))?;
        if status == 200 {
            xbl = Some(parse(&body, "Xbox Live")?);
            break;
        }
    }
    let xbl = xbl.ok_or_else(|| {
        AuthError::new(
            AuthErrorCode::Xbox,
            "Xbox Live rechazó la cuenta de Microsoft.",
        )
    })?;
    let xbl_token = str_field(&xbl, &["Token"], "Xbox Live")?;

    // XSTS para Minecraft.
    let (status, body) = t.send(&json_req(
        "POST",
        XSTS_URL,
        json!({
            "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl_token] },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }),
    ))?;
    if status == 401 {
        let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        return Err(xsts_error(v.get("XErr").and_then(Value::as_u64)));
    }
    let xsts = ok_json(status, &body, "Xbox (XSTS)")?;
    let xsts_token = str_field(&xsts, &["Token"], "Xbox (XSTS)")?;
    let uhs = xsts
        .pointer("/DisplayClaims/xui/0/uhs")
        .and_then(Value::as_str)
        .ok_or_else(|| AuthError::new(AuthErrorCode::Server, "Falta el usuario de Xbox."))?
        .to_owned();
    let xuid = xsts
        .pointer("/DisplayClaims/xui/0/xid")
        .and_then(Value::as_str)
        .map(str::to_owned);

    // Minecraft.
    let (status, body) = t.send(&json_req(
        "POST",
        MC_LOGIN_URL,
        json!({ "identityToken": format!("XBL3.0 x={uhs};{xsts_token}") }),
    ))?;
    let mc = ok_json(status, &body, "Minecraft")?;
    let mc_token = str_field(&mc, &["access_token"], "Minecraft")?;
    let expires_in = mc.get("expires_in").and_then(Value::as_u64).unwrap_or(3600);

    let (status, body) = t.send(&Request {
        method: "GET",
        url: MC_PROFILE_URL.into(),
        headers: vec![
            ("Accept".into(), "application/json".into()),
            ("Authorization".into(), format!("Bearer {mc_token}")),
        ],
        body: Body::None,
    })?;
    if status == 404 {
        return Err(AuthError::new(
            AuthErrorCode::NoMinecraft,
            "Esta cuenta de Microsoft no tiene Minecraft: Java Edition (o aún no creó su perfil \
             en minecraft.net).",
        ));
    }
    let profile = ok_json(status, &body, "el perfil de Minecraft")?;
    Ok(Session {
        kind: AccountKind::Microsoft,
        name: str_field(&profile, &["name"], "el perfil de Minecraft")?,
        uuid: str_field(&profile, &["id"], "el perfil de Minecraft")?.replace('-', ""),
        access_token: mc_token,
        refresh_token: live.refresh,
        expires_at: now_unix() + expires_in,
        xuid,
    })
}

fn xsts_error(xerr: Option<u64>) -> AuthError {
    let msg = match xerr {
        Some(2_148_916_233) => {
            "Esta cuenta de Microsoft no tiene perfil de Xbox. Créalo en xbox.com e inténtalo de nuevo."
        }
        Some(2_148_916_235) => "Xbox Live no está disponible en tu país o región.",
        Some(2_148_916_236) | Some(2_148_916_237) => {
            "La cuenta necesita verificar la edad en xbox.com antes de jugar."
        }
        Some(2_148_916_238) => {
            "Es una cuenta de menor: un adulto debe añadirla a una familia de Microsoft."
        }
        _ => "Xbox Live rechazó la cuenta.",
    };
    AuthError::new(AuthErrorCode::Xbox, msg)
}

fn ok_json(status: u16, body: &[u8], what: &str) -> Result<Value, AuthError> {
    if status == 429 {
        return Err(AuthError::new(
            AuthErrorCode::Network,
            format!("{what} pide esperar un poco antes de reintentar."),
        ));
    }
    if !(200..300).contains(&status) {
        return Err(AuthError::new(
            AuthErrorCode::Server,
            format!("{what} respondió {status}."),
        ));
    }
    parse(body, what)
}
