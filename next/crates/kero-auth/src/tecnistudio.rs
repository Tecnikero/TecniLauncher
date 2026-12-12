//! Cuenta de TecniStudio (Supabase), igual que `AuthService.LoginTecniStudioAsync` del WPF.
//!
//! La clave pública (*anon key*) no está en el código: se pasa al compilar la app con la variable
//! `KERO_SUPABASE_ANON_KEY` (ver [`ANON_KEY`]). Sin ella, TecniStudio no está disponible.

use serde_json::{json, Value};

use crate::{
    json_req, now_unix, parse, str_field, AccountKind, AuthError, AuthErrorCode, Body, Request,
    Session, Transport,
};

pub const SUPABASE_URL: &str = "https://kfxffvjakkcjbwkpvxtr.supabase.co";
/// Clave pública de Supabase incluida al compilar, o `None`.
pub const ANON_KEY: Option<&str> = option_env!("KERO_SUPABASE_ANON_KEY");
/// Nombre si el perfil no tiene uno (como el WPF).
pub const DEFAULT_NAME: &str = "JugadorTecni";

/// ¿Esta compilación puede iniciar sesión en TecniStudio?
pub fn available() -> bool {
    ANON_KEY.map_or(false, |k| !k.trim().is_empty())
}

fn key(anon_key: Option<&str>) -> Result<&str, AuthError> {
    anon_key
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .ok_or_else(|| {
            AuthError::new(
                AuthErrorCode::Unavailable,
                "Esta compilación de Next no incluye la conexión con TecniStudio.",
            )
        })
}

/// Correo y contraseña → sesión.
pub fn login(
    t: &dyn Transport,
    anon_key: Option<&str>,
    email: &str,
    password: &str,
) -> Result<Session, AuthError> {
    let email = email.trim();
    if email.is_empty() || password.is_empty() {
        return Err(AuthError::new(
            AuthErrorCode::InvalidCredentials,
            "Escribe tu correo y tu contraseña de TecniStudio.",
        ));
    }
    token(
        t,
        key(anon_key)?,
        "password",
        json!({ "email": email, "password": password }),
    )
}

/// Renueva con el *refresh token* (Supabase lo cambia en cada uso: hay que guardar el nuevo).
pub fn refresh(
    t: &dyn Transport,
    anon_key: Option<&str>,
    refresh_token: &str,
) -> Result<Session, AuthError> {
    token(
        t,
        key(anon_key)?,
        "refresh_token",
        json!({ "refresh_token": refresh_token }),
    )
}

/// Pase de juego: dura 24 h y solo sirve para entrar a mundos. Minecraft y los mods reciben esto y
/// no el token de la cuenta, que caduca en 1 h.
pub fn game_pass(t: &dyn Transport, access_token: &str) -> Result<String, AuthError> {
    let mut req = json_req(
        "POST",
        &format!("{}/pase", crate::skin::tecnistudio_skins_api()),
        json!({}),
    );
    req.headers
        .push(("Authorization".into(), format!("Bearer {access_token}")));
    let (status, bytes) = t.send(&req)?;
    if status != 200 {
        return Err(AuthError::new(
            AuthErrorCode::Server,
            format!("TecniStudio respondió {status}."),
        ));
    }
    str_field(&parse(&bytes, "TecniStudio")?, &["pase"], "TecniStudio")
}

/// Invalida la sesión en el servidor (si falla, la sesión local se borra igualmente).
pub fn logout(t: &dyn Transport, anon_key: Option<&str>, access_token: &str) {
    if let Ok(k) = key(anon_key) {
        let _ = t.send(&Request {
            method: "POST",
            url: format!("{SUPABASE_URL}/auth/v1/logout"),
            headers: vec![
                ("apikey".into(), k.to_owned()),
                ("Authorization".into(), format!("Bearer {access_token}")),
            ],
            body: Body::None,
        });
    }
}

fn token(t: &dyn Transport, key: &str, grant: &str, body: Value) -> Result<Session, AuthError> {
    let mut req = json_req(
        "POST",
        &format!("{SUPABASE_URL}/auth/v1/token?grant_type={grant}"),
        body,
    );
    req.headers.push(("apikey".into(), key.to_owned()));
    let (status, bytes) = t.send(&req)?;
    if status == 400 || status == 401 {
        return Err(AuthError::new(
            AuthErrorCode::InvalidCredentials,
            if grant == "password" {
                "Correo o contraseña incorrectos."
            } else {
                "La sesión de TecniStudio caducó. Vuelve a iniciar sesión."
            },
        ));
    }
    if !(200..300).contains(&status) {
        return Err(AuthError::new(
            AuthErrorCode::Server,
            format!("TecniStudio respondió {status}."),
        ));
    }
    let v = parse(&bytes, "TecniStudio")?;
    let access = str_field(&v, &["access_token"], "TecniStudio")?;
    let refresh = str_field(&v, &["refresh_token"], "TecniStudio")?;
    let user_id = str_field(&v, &["user", "id"], "TecniStudio")?;
    let expires_in = v.get("expires_in").and_then(Value::as_u64).unwrap_or(3600);
    let name = username(t, key, &access, &user_id).unwrap_or_else(|| DEFAULT_NAME.to_owned());
    Ok(Session {
        kind: AccountKind::Tecnistudio,
        name,
        uuid: user_id.replace('-', ""),
        access_token: access,
        refresh_token: refresh,
        expires_at: now_unix() + expires_in,
        xuid: None,
    })
}

fn username(t: &dyn Transport, key: &str, access: &str, user_id: &str) -> Option<String> {
    if !user_id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return None;
    }
    let (status, bytes) = t
        .send(&Request {
            method: "GET",
            url: format!("{SUPABASE_URL}/rest/v1/perfiles?id=eq.{user_id}&select=username"),
            headers: vec![
                ("apikey".into(), key.to_owned()),
                ("Authorization".into(), format!("Bearer {access}")),
                ("Accept".into(), "application/json".into()),
            ],
            body: Body::None,
        })
        .ok()?;
    if status != 200 {
        return None;
    }
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    v.get(0)?
        .get("username")?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}
