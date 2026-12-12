//! Skin y capa de la cuenta (Ajustes › Personalización), como `SkinUtils` del WPF: perfil de
//! TecniStudio (Yggdrasil) o de Mojang, y la propiedad `textures` en base64.

use serde_json::Value;

use crate::tecnistudio::SUPABASE_URL;

/// Página donde se cambia la skin.
pub const TECNISTUDIO_SKIN_PAGE: &str = "https://tecnistudio.online/minecraft/skin/";
pub const MINECRAFT_SKIN_PAGE: &str = "https://www.minecraft.net/";
/// Visor 3D de la web de TecniStudio (el del WPF).
pub const VIEWER: &str = "https://tecnistudio.online/embed-skin.html";

/// Servidor de TecniStudio para authlib-injector: skins y capas, y quién entra a un mundo.
pub fn tecnistudio_skins_api() -> String {
    format!("{SUPABASE_URL}/functions/v1/sesiones")
}

/// URL del perfil público (sin tokens) para `uuid` sin guiones.
pub fn profile_url(tecnistudio: bool, uuid: &str) -> Option<String> {
    let id: String = uuid.chars().filter(|c| *c != '-').collect();
    if id.len() != 32 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(if tecnistudio {
        format!(
            "{SUPABASE_URL}/functions/v1/yggdrasil/sessionserver/session/minecraft/profile/{id}"
        )
    } else {
        format!("https://sessionserver.mojang.com/session/minecraft/profile/{id}")
    })
}

/// (skin, capa) de la respuesta del perfil. Solo URLs `https`/`http` válidas.
pub fn parse_textures(profile: &Value) -> (Option<String>, Option<String>) {
    let encoded = profile["properties"]
        .as_array()
        .and_then(|a| a.iter().find(|p| p["name"] == "textures"))
        .and_then(|p| p["value"].as_str());
    let Some(t) = encoded
        .and_then(b64)
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    else {
        return (None, None);
    };
    let url = |k: &str| {
        t["textures"][k]["url"]
            .as_str()
            .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
            .map(|u| u.replacen("http://", "https://", 1))
    };
    (url("SKIN"), url("CAPE"))
}

/// Descarga el perfil y devuelve (skin, capa).
pub fn fetch_textures(url: &str) -> Result<(Option<String>, Option<String>), String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(10))
        .redirects(0)
        .build();
    let r = agent.get(url).call().map_err(|e| match e {
        ureq::Error::Status(204, _) | ureq::Error::Status(404, _) => "Sin perfil".to_owned(),
        e => format!("No se pudo leer el perfil: {e}"),
    })?;
    if r.status() == 204 {
        return Ok((None, None));
    }
    let text = r.into_string().map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(parse_textures(&v))
}

fn b64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    };
    let bytes: Vec<u8> = s
        .bytes()
        .filter(|c| *c != b'=' && !c.is_ascii_whitespace())
        .collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= val(*c)? << (18 - 6 * i);
        }
        let take = chunk.len().saturating_sub(1);
        for i in 0..take {
            out.push((n >> (16 - 8 * i)) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_skin_and_cape_from_profile() {
        // {"textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/abc"},"CAPE":{"url":"https://x/c"}}}
        let inner = r#"{"textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/abc"},"CAPE":{"url":"https://x/c"}}}"#;
        let enc = {
            const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let b = inner.as_bytes();
            let mut o = String::new();
            for c in b.chunks(3) {
                let n = (c[0] as u32) << 16
                    | (*c.get(1).unwrap_or(&0) as u32) << 8
                    | *c.get(2).unwrap_or(&0) as u32;
                for k in 0..4 {
                    o.push(if k <= c.len() {
                        A[(n >> (18 - 6 * k) & 63) as usize] as char
                    } else {
                        '='
                    });
                }
            }
            o
        };
        let p = json!({"properties": [{"name": "textures", "value": enc}]});
        let (s, c) = parse_textures(&p);
        assert_eq!(
            s.as_deref(),
            Some("https://textures.minecraft.net/texture/abc")
        );
        assert_eq!(c.as_deref(), Some("https://x/c"));
        assert_eq!(parse_textures(&json!({})), (None, None));
        assert!(profile_url(false, "not-a-uuid").is_none());
        assert!(profile_url(true, "0123456789abcdef0123456789abcdef")
            .unwrap()
            .contains("yggdrasil"));
    }
}
