//! Identidad de juego offline.
//!
//! Debe dar exactamente el mismo UUID que `AuthService.GenerarUuidOffline` del launcher WPF.
//! Si cambia, los jugadores offline pierden inventarios y datos de sus mundos.

use md5::{Digest, Md5};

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

    #[test]
    fn is_version_3() {
        for (name, _) in VECTORS {
            assert_eq!(&offline_uuid(name)[12..13], "3");
        }
    }
}
