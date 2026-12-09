//! Amigos v1: habla con la Edge Function `social` de TecniStudio con la cuenta activa.
//!
//! - TecniStudio: manda el access token de Supabase.
//! - Microsoft: manda el access token de Minecraft; el servidor le pregunta a Mojang de quién es
//!   (UUID y nombre). Next nunca manda un UUID suelto: no se podría confiar en él.
//! - Offline: no hay Amigos.
//!
//! La interfaz solo elige una acción de la lista; los tokens no salen de Rust.

use kero_auth::tecnistudio::{ANON_KEY, SUPABASE_URL};
use kero_auth::{AccountKind, Body, HttpTransport, Request, Transport};
use kero_minecraft::{McError, McErrorCode};
use serde_json::{Map, Value};
use tauri::{Manager, Runtime};

use crate::accounts::Accounts;

const ACTIONS: &[&str] = &[
    "overview", "find", "send", "respond", "cancel", "remove", "block", "unblock", "heartbeat",
    "settings", "chat_send", "chat_list", "chat_unread", "report",
];

fn fail(code: McErrorCode, msg: impl Into<String>) -> McError {
    McError::new(code, msg)
}

/// Mensaje para cada código de error de la función `social`.
pub fn message(code: &str) -> &'static str {
    match code {
        "unauthorized" => "Tu sesión caducó. Vuelve a iniciar sesión.",
        "no_profile" => "Tu cuenta TecniStudio no tiene nombre de usuario.",
        "cannot_send" => "No se puede enviar la solicitud a esa persona.",
        "already" => "Ya son amigos o ya le enviaste una solicitud.",
        "limit" => "Enviaste demasiadas solicitudes. Prueba mañana.",
        "not_found" => "Esa solicitud ya no existe.",
        "bad_message" => "El mensaje está vacío o pasa de 500 caracteres.",
        "not_friends" => "Solo puedes escribir a tus amigos.",
        "slow_down" => "Vas muy rápido. Espera un momento.",
        "mojang" => "Mojang no responde. Prueba en un rato.",
        _ => "No se pudo conectar con Amigos. Prueba en un rato.",
    }
}

/// Comprueba la petición de la interfaz y la deja lista para enviar.
pub fn build_body(action: &str, args: Value) -> Result<Value, McError> {
    if !ACTIONS.contains(&action) {
        return Err(fail(McErrorCode::NotPlayable, "Acción no válida."));
    }
    let mut map = match args {
        Value::Object(m) => m,
        Value::Null => Map::new(),
        _ => return Err(fail(McErrorCode::NotPlayable, "Acción no válida.")),
    };
    map.insert("action".into(), Value::String(action.into()));
    Ok(Value::Object(map))
}

fn call(accounts: &Accounts, action: &str, args: Value) -> Result<Value, McError> {
    let body = build_body(action, args)?;
    let Some(kind) = accounts.active_online() else {
        return Err(fail(
            McErrorCode::NotPlayable,
            "Para usar Amigos elige una cuenta Microsoft o TecniStudio.",
        ));
    };
    let key = ANON_KEY.filter(|k| !k.trim().is_empty()).ok_or_else(|| {
        fail(
            McErrorCode::NotPlayable,
            "Esta compilación de Next no incluye la conexión con TecniStudio.",
        )
    })?;
    let session = accounts
        .session_for(kind)
        .map_err(|e| fail(McErrorCode::NotPlayable, e.message))?;
    let account = match kind {
        AccountKind::Microsoft => "microsoft",
        AccountKind::Tecnistudio => "tecnistudio",
    };
    let (status, bytes) = HttpTransport::new()
        .send(&Request {
            method: "POST",
            url: format!("{SUPABASE_URL}/functions/v1/social"),
            headers: vec![
                ("apikey".into(), key.into()),
                ("Authorization".into(), format!("Bearer {}", session.access_token)),
                ("x-kero-account".into(), account.into()),
            ],
            body: Body::Json(body),
        })
        .map_err(|_| fail(McErrorCode::Network, message("server")))?;
    let value: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    if (200..300).contains(&status) {
        return Ok(value);
    }
    let code = value.get("error").and_then(Value::as_str).unwrap_or("server");
    Err(fail(McErrorCode::Network, message(code)))
}

#[tauri::command]
pub async fn friends_call<R: Runtime>(
    app: tauri::AppHandle<R>,
    action: String,
    args: Option<Value>,
) -> Result<Value, McError> {
    tauri::async_runtime::spawn_blocking(move || {
        call(&app.state::<Accounts>(), &action, args.unwrap_or(Value::Null))
    })
    .await
    .map_err(|_| fail(McErrorCode::Network, message("server")))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn solo_acciones_conocidas() {
        assert!(build_body("borrar_todo", Value::Null).is_err());
        assert!(build_body("send", json!("x")).is_err());
        let b = build_body("send", json!({ "target": "abc", "action": "block" })).unwrap();
        assert_eq!(b["action"], "send");
        assert_eq!(b["target"], "abc");
    }

    #[test]
    fn errores_genericos() {
        assert_eq!(message("cannot_send"), message("cannot_send"));
        assert!(message("raro").contains("Amigos"));
    }
}
