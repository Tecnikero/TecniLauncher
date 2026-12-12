//! Cadena de inicio de sesión con servidores falsos (sin red).

use std::sync::Mutex;

use kero_auth::{
    microsoft, tecnistudio, AccountKind, AuthError, AuthErrorCode, Body, Request, Response,
    Transport,
};
use serde_json::{json, Value};

/// Responde según el principio de la URL; guarda las peticiones.
struct Fake {
    routes: Vec<(&'static str, u16, Value)>,
    seen: Mutex<Vec<Request>>,
}

impl Fake {
    fn new(routes: Vec<(&'static str, u16, Value)>) -> Self {
        Self {
            routes,
            seen: Mutex::new(Vec::new()),
        }
    }
}

impl Transport for Fake {
    fn send(&self, req: &Request) -> Result<Response, AuthError> {
        self.seen.lock().unwrap().push(req.clone());
        for (prefix, status, body) in &self.routes {
            if req.url.starts_with(prefix) {
                return Ok((*status, body.to_string().into_bytes()));
            }
        }
        Ok((404, b"{}".to_vec()))
    }
}

fn ms_routes(profile_status: u16) -> Vec<(&'static str, u16, Value)> {
    vec![
        (
            "https://login.live.com/oauth20_connect.srf",
            200,
            json!({"user_code": "ABCD1234", "device_code": "dev", "verification_uri": "https://www.microsoft.com/link", "interval": 5, "expires_in": 900}),
        ),
        (
            "https://login.live.com/oauth20_token.srf",
            200,
            json!({"access_token": "live-a", "refresh_token": "live-r"}),
        ),
        (
            "https://user.auth.xboxlive.com",
            200,
            json!({"Token": "xbl", "DisplayClaims": {"xui": [{"uhs": "U"}]}}),
        ),
        (
            "https://xsts.auth.xboxlive.com",
            200,
            json!({"Token": "xsts", "DisplayClaims": {"xui": [{"uhs": "U", "xid": "123"}]}}),
        ),
        (
            "https://api.minecraftservices.com/authentication",
            200,
            json!({"access_token": "mc-token", "expires_in": 86400}),
        ),
        (
            "https://api.minecraftservices.com/minecraft/profile",
            profile_status,
            json!({"id": "0123456789abcdef0123456789abcdef", "name": "Kero"}),
        ),
    ]
}

#[test]
fn microsoft_chain_gives_a_minecraft_session() {
    let t = Fake::new(ms_routes(200));
    let code = microsoft::start_device(&t).unwrap();
    assert_eq!(code.user_code, "ABCD1234");
    assert!(!format!("{code:?}").contains("dev\""));
    let s = microsoft::poll_device(&t, &code).unwrap().unwrap();
    assert_eq!(s.kind, AccountKind::Microsoft);
    assert_eq!(s.name, "Kero");
    assert_eq!(s.access_token, "mc-token");
    assert_eq!(s.refresh_token, "live-r");
    assert_eq!(s.xuid.as_deref(), Some("123"));
    assert_eq!(s.user_type(), "msa");
    // Los tokens no salen en Debug.
    assert!(!format!("{s:?}").contains("mc-token"));
    let seen = t.seen.lock().unwrap();
    let Body::Json(mc) = &seen[4].body else {
        panic!()
    };
    assert_eq!(mc["identityToken"], "XBL3.0 x=U;xsts");
    let Body::Form(form) = &seen[1].body else {
        panic!()
    };
    assert!(form.contains(&("device_code".into(), "dev".into())));
}

#[test]
fn microsoft_without_minecraft_or_xbox_is_explained() {
    let e = microsoft::refresh(&Fake::new(ms_routes(404)), "r").unwrap_err();
    assert_eq!(e.code, AuthErrorCode::NoMinecraft);
    let mut routes = ms_routes(200);
    routes[3] = (
        "https://xsts.auth.xboxlive.com",
        401,
        json!({"XErr": 2148916233u64}),
    );
    let e = microsoft::refresh(&Fake::new(routes), "r").unwrap_err();
    assert_eq!(e.code, AuthErrorCode::Xbox);
    let mut routes = ms_routes(200);
    routes[1].1 = 400;
    let e = microsoft::refresh(&Fake::new(routes), "r").unwrap_err();
    assert_eq!(e.code, AuthErrorCode::InvalidCredentials);
}

fn tecni_routes(status: u16) -> Vec<(&'static str, u16, Value)> {
    vec![
        (
            "https://kfxffvjakkcjbwkpvxtr.supabase.co/auth/v1/token",
            status,
            json!({"access_token": "sa", "refresh_token": "sr", "expires_in": 3600,
                   "user": {"id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"}}),
        ),
        (
            "https://kfxffvjakkcjbwkpvxtr.supabase.co/rest/v1/perfiles",
            200,
            json!([{"username": "TecniKero"}]),
        ),
    ]
}

#[test]
fn tecnistudio_login_uses_the_profile_name() {
    let t = Fake::new(tecni_routes(200));
    let s = tecnistudio::login(&t, Some("k"), " a@b.c ", "pw").unwrap();
    assert_eq!(s.kind, AccountKind::Tecnistudio);
    assert_eq!(s.name, "TecniKero");
    assert_eq!(s.uuid, "aaaaaaaabbbbccccddddeeeeeeeeeeee");
    assert_eq!(s.user_type(), "mojang");
    let seen = t.seen.lock().unwrap();
    assert!(seen[0].url.ends_with("grant_type=password"));
    assert!(seen[0].headers.contains(&("apikey".into(), "k".into())));
}

#[test]
fn tecnistudio_game_pass() {
    let url = "https://kfxffvjakkcjbwkpvxtr.supabase.co/functions/v1/sesiones/pase";
    let t = Fake::new(vec![(url, 200, json!({"pase": "kp_x"}))]);
    assert_eq!(tecnistudio::game_pass(&t, "token").unwrap(), "kp_x");
    let seen = t.seen.lock().unwrap();
    assert_eq!(seen[0].method, "POST");
    assert!(seen[0]
        .headers
        .contains(&("Authorization".into(), "Bearer token".into())));
    assert!(tecnistudio::game_pass(&Fake::new(vec![(url, 403, json!({}))]), "t").is_err());
    assert!(tecnistudio::game_pass(&Fake::new(vec![(url, 200, json!({}))]), "t").is_err());
}

#[test]
fn tecnistudio_errors() {
    let e = tecnistudio::login(&Fake::new(tecni_routes(400)), Some("k"), "a@b.c", "x").unwrap_err();
    assert_eq!(e.code, AuthErrorCode::InvalidCredentials);
    let e = tecnistudio::login(&Fake::new(tecni_routes(200)), None, "a@b.c", "x").unwrap_err();
    assert_eq!(e.code, AuthErrorCode::Unavailable);
    let e = tecnistudio::login(&Fake::new(vec![]), Some("k"), "", "").unwrap_err();
    assert_eq!(e.code, AuthErrorCode::InvalidCredentials);
}

#[test]
fn device_code_waits_while_pending() {
    let mut routes = ms_routes(200);
    routes[1] = (
        "https://login.live.com/oauth20_token.srf",
        400,
        json!({"error": "authorization_pending"}),
    );
    let t = Fake::new(routes);
    let code = microsoft::start_device(&t).unwrap();
    assert!(microsoft::poll_device(&t, &code).unwrap().is_none());
}
