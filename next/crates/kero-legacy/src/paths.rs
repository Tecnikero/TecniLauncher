//! Clasificación de rutas por su forma de texto, sin depender del sistema donde se ejecuta.
//!
//! `std::path::Path::is_absolute` responde según el sistema actual: en Linux, `C:\Juegos` no es
//! absoluta. Para revisar datos que vienen de Windows hace falta mirar el texto.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathStyle {
    /// `C:\…` o `C:/…`
    WindowsDrive,
    /// `\\servidor\recurso\…` o `\\?\…`
    WindowsUnc,
    /// `/…` (Linux y macOS)
    Unix,
    /// Cualquier otra cosa: relativa, `~/…` sin expandir, `C:carpeta` (relativa a la unidad), vacía.
    Relative,
}

impl PathStyle {
    pub fn is_windows_absolute(self) -> bool {
        matches!(self, Self::WindowsDrive | Self::WindowsUnc)
    }

    pub fn is_absolute(self) -> bool {
        !matches!(self, Self::Relative)
    }
}

impl fmt::Display for PathStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::WindowsDrive => "Windows (unidad)",
            Self::WindowsUnc => "Windows (red/UNC)",
            Self::Unix => "Unix (Linux/macOS)",
            Self::Relative => "relativa",
        })
    }
}

/// Clasifica una ruta por su texto.
pub fn path_style(raw: &str) -> PathStyle {
    let b = raw.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
    {
        return PathStyle::WindowsDrive;
    }
    if raw.starts_with(r"\\") {
        return PathStyle::WindowsUnc;
    }
    if raw.starts_with('/') {
        return PathStyle::Unix;
    }
    PathStyle::Relative
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows() {
        for p in [
            r"C:\Users\Kero\AppData\Roaming\.TecniLauncher\Instances\Survival",
            r"d:\Juegos\Minecraft",
            "C:/Users/Kero/Instances/Pack Ñandú",
            r"Z:\",
        ] {
            assert_eq!(path_style(p), PathStyle::WindowsDrive, "{p}");
            assert!(path_style(p).is_windows_absolute());
        }
        for p in [
            r"\\NAS\juegos\Instances\x",
            r"\\?\C:\Users\Kero\Instances\x",
        ] {
            assert_eq!(path_style(p), PathStyle::WindowsUnc, "{p}");
            assert!(path_style(p).is_windows_absolute());
        }
    }

    #[test]
    fn linux() {
        for p in [
            "/home/kero/.local/share/KeroLauncher/instances/Survival",
            "/mnt/c/Users/Kero/AppData/Roaming/.TecniLauncher",
            "//servidor/compartido",
        ] {
            assert_eq!(path_style(p), PathStyle::Unix, "{p}");
            assert!(!path_style(p).is_windows_absolute());
        }
    }

    #[test]
    fn macos() {
        for p in [
            "/Users/kero/Library/Application Support/KeroLauncher/instances/Pack Ñandú",
            "/Volumes/Externo/Minecraft",
        ] {
            assert_eq!(path_style(p), PathStyle::Unix, "{p}");
        }
    }

    #[test]
    fn relative() {
        for p in [
            "Instances/Survival",
            r"Instances\Survival",
            "~/Minecraft",
            "C:carpeta",
            "C:",
            "",
            ".TecniLauncher",
        ] {
            assert_eq!(path_style(p), PathStyle::Relative, "{p:?}");
            assert!(!path_style(p).is_absolute());
        }
    }
}
