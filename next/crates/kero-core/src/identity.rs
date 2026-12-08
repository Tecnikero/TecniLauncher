//! Identidad de juego offline.
//!
//! Debe dar exactamente el mismo UUID que `AuthService.GenerarUuidOffline` del launcher WPF.
//! Si cambia, los jugadores offline pierden inventarios y datos de sus mundos.

use md5::{Digest, Md5};

/// Nombre offline que Next acepta para jugar y guardar: 3–16 letras ASCII, números o `_`, sin
/// espacios alrededor (es el formato de nombres de Minecraft). Devuelve el nombre recortado.
///
/// El WPF admitía otros caracteres; esos nombres se conservan al importar, pero Next pide uno
/// válido antes de jugar.
pub fn valid_offline_name(name: &str) -> Option<&str> {
    let n = name.trim();
    let ok =
        (3..=16).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    ok.then_some(n)
}

/// UUID offline en el formato del launcher WPF: 32 caracteres hex en minúsculas, sin guiones.
///
/// `MD5("OfflinePlayer:" + nombre)` con la versión (3) y la variante (RFC 4122) fijadas.
pub fn offline_uuid(player_name: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(b"OfflinePlayer:");
    hasher.update(player_name.as_bytes());
    let mut hash = [0u8; 16];
    hash.copy_from_slice(&hasher.finalize());

    hash[6] = (hash[6] & 0x0F) | 0x30;
    hash[8] = (hash[8] & 0x3F) | 0x80;

    let mut out = String::with_capacity(32);
    for b in hash {
        out.push(char::from_digit(u32::from(b >> 4), 16).unwrap());
        out.push(char::from_digit(u32::from(b & 0x0F), 16).unwrap());
    }
    out
}

/// UUID versión 3 (RFC 4122, basado en nombre con MD5), con guiones.
///
/// Es determinista: el mismo espacio de nombres y el mismo nombre dan siempre el mismo UUID.
/// Sirve para identidades estables sin generar números aleatorios.
pub fn name_uuid_v3(namespace: &[u8; 16], name: &[u8]) -> String {
    let mut hasher = Md5::new();
    hasher.update(namespace);
    hasher.update(name);
    let mut hash = [0u8; 16];
    hash.copy_from_slice(&hasher.finalize());
    hash[6] = (hash[6] & 0x0F) | 0x30;
    hash[8] = (hash[8] & 0x3F) | 0x80;
    hyphenate(&hex(&hash))
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(char::from_digit(u32::from(b >> 4), 16).unwrap());
        out.push(char::from_digit(u32::from(b & 0x0F), 16).unwrap());
    }
    out
}

fn hyphenate(s: &str) -> String {
    format!(
        "{}-{}-{}-{}-{}",
        &s[0..8],
        &s[8..12],
        &s[12..16],
        &s[16..20],
        &s[20..32]
    )
}

/// El mismo UUID con guiones (`8-4-4-4-12`).
pub fn offline_uuid_hyphenated(player_name: &str) -> String {
    let s = offline_uuid(player_name);
    format!(
        "{}-{}-{}-{}-{}",
        &s[0..8],
        &s[8..12],
        &s[12..16],
        &s[16..20],
        &s[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vectores calculados ejecutando una copia literal de `AuthService.GenerarUuidOffline`
    /// (TecniLauncher 1.6.3, .NET 10). `Notch` coincide además con el UUID offline público conocido.
    const VECTORS: &[(&str, &str)] = &[
        ("Notch", "b50ad385829d3141a2167e7d7539ba7f"),
        ("Player", "a01e3843e5213998958af459800e4d11"),
        ("Jugador", "e3b74ba8f0593c5e92c9e84f10defbf6"),
        ("Steve", "5627dd98e6be3c21b8a8e92344183641"),
        ("Ñandú_07", "e136ffceba303412a11c39be0b9d9bb1"),
        ("a", "52428a0e1e303cb1976ce728b2614047"),
        ("Kero Tecni", "04ad477c6a3a3be49fb46f228bdf2470"),
        ("日本語", "25cf9cc0278735448e74dc7d3cc0e673"),
    ];

    #[test]
    fn matches_wpf_launcher() {
        for (name, expected) in VECTORS {
            assert_eq!(offline_uuid(name), *expected, "nombre: {name}");
        }
    }

    #[test]
    fn hyphenated_format() {
        assert_eq!(
            offline_uuid_hyphenated("Notch"),
            "b50ad385-829d-3141-a216-7e7d7539ba7f"
        );
    }

    /// Vector de referencia: `uuid.uuid3(uuid.NAMESPACE_DNS, "python.org")` de Python.
    #[test]
    fn name_uuid_v3_reference() {
        const NAMESPACE_DNS: [u8; 16] = [
            0x6b, 0xa7, 0xb8, 0x10, 0x9d, 0xad, 0x11, 0xd1, 0x80, 0xb4, 0x00, 0xc0, 0x4f, 0xd4,
            0x30, 0xc8,
        ];
        assert_eq!(
            name_uuid_v3(&NAMESPACE_DNS, b"python.org"),
            "6fa459ea-ee8a-3ca4-894e-db77e160355e"
        );
    }

    #[test]
    fn is_version_3() {
        for (name, _) in VECTORS {
            assert_eq!(&offline_uuid(name)[12..13], "3");
        }
    }
}
