//! Clasificación de rutas por su forma de texto, sin depender del sistema donde se ejecuta.
//!
//! `std::path::Path::is_absolute` responde según el sistema actual: en Linux, `C:\Juegos` no es
//! absoluta. Para revisar datos que vienen de Windows hace falta mirar el texto.
//!
//! Reglas de comprobación ([`check_game_dir`]):
//! - Solo se mira el disco si la ruta es absoluta **y propia de este sistema**.
//! - Una ruta de Windows en Linux/macOS (o POSIX en Windows) es incompatible: nunca se
//!   reinterpreta como ruta local (en Linux, `C:\x` sería un nombre relativo válido).
//! - Las rutas de red (UNC) no se comprueban: hacerlo accedería a la red.
//! - Las relativas no se comprueban: dependerían de la carpeta actual.

use std::fmt;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathStyle {
    /// `C:\…`, `C:/…` o `\\?\C:\…`
    WindowsDrive,
    /// `\\servidor\recurso\…`, `\\?\UNC\…` o `\\.\…`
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
    if let Some(rest) = raw.strip_prefix(r"\\?\") {
        return if is_drive_absolute(rest) {
            PathStyle::WindowsDrive
        } else {
            PathStyle::WindowsUnc
        };
    }
    if is_drive_absolute(raw) {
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

fn is_drive_absolute(raw: &str) -> bool {
    let b = raw.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

/// Resultado de comprobar la carpeta de juego de un perfil en **este** equipo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathCheck {
    /// Ruta local de este sistema; la carpeta existe.
    Exists,
    /// Ruta local de este sistema; la carpeta no existe (o no es una carpeta).
    Missing,
    /// Ruta de otro sistema. No se interpreta ni se comprueba.
    Incompatible(PathStyle),
    /// Ruta de red (UNC). No se comprueba para no acceder a la red.
    NotChecked,
    /// Ruta relativa: ambigua, no se comprueba.
    Relative,
}

impl PathCheck {
    /// Se puede usar tal cual en este equipo.
    pub fn is_usable(self) -> bool {
        matches!(self, Self::Exists)
    }
}

impl fmt::Display for PathCheck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exists => f.write_str("existe en este equipo"),
            Self::Missing => f.write_str("no existe en este equipo"),
            Self::Incompatible(style) => write!(f, "incompatible con este sistema (ruta {style})"),
            Self::NotChecked => f.write_str("ruta de red: no se comprueba"),
            Self::Relative => f.write_str("ruta relativa: no se comprueba"),
        }
    }
}

/// Qué haría [`check_game_dir`] con una ruta de este estilo en un sistema dado, sin tocar el disco.
/// `None` = ruta local de ese sistema: hay que mirar el disco.
pub fn classify_for_host(style: PathStyle, host_is_windows: bool) -> Option<PathCheck> {
    match (style, host_is_windows) {
        (PathStyle::Relative, _) => Some(PathCheck::Relative),
        (PathStyle::WindowsDrive, true) | (PathStyle::Unix, false) => None,
        (PathStyle::WindowsUnc, true) => Some(PathCheck::NotChecked),
        (other, _) => Some(PathCheck::Incompatible(other)),
    }
}

/// Comprueba una carpeta de juego aplicando las reglas del módulo.
pub fn check_game_dir(path: &Path) -> PathCheck {
    let style = path_style(&path.to_string_lossy());
    match classify_for_host(style, cfg!(windows)) {
        Some(check) => check,
        None if path.is_dir() => PathCheck::Exists,
        None => PathCheck::Missing,
    }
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
            r"\\?\C:\Users\Kero\Instances\x",
        ] {
            assert_eq!(path_style(p), PathStyle::WindowsDrive, "{p}");
            assert!(path_style(p).is_windows_absolute());
        }
        for p in [
            r"\\NAS\juegos\Instances\x",
            r"\\?\UNC\NAS\juegos\x",
            r"\\.\pipe\x",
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

    /// Las reglas por sistema se prueban en cualquier sistema, sin tocar el disco.
    #[test]
    fn host_rules() {
        use PathCheck::{Incompatible, NotChecked};
        use PathStyle::{Unix, WindowsDrive, WindowsUnc};
        // En Windows
        assert_eq!(classify_for_host(WindowsDrive, true), None);
        assert_eq!(classify_for_host(WindowsUnc, true), Some(NotChecked));
        assert_eq!(classify_for_host(Unix, true), Some(Incompatible(Unix)));
        assert_eq!(
            classify_for_host(PathStyle::Relative, true),
            Some(PathCheck::Relative)
        );
        // En Linux y macOS
        assert_eq!(classify_for_host(Unix, false), None);
        assert_eq!(
            classify_for_host(WindowsDrive, false),
            Some(Incompatible(WindowsDrive))
        );
        assert_eq!(
            classify_for_host(WindowsUnc, false),
            Some(Incompatible(WindowsUnc))
        );
        assert_eq!(
            classify_for_host(PathStyle::Relative, false),
            Some(PathCheck::Relative)
        );
    }

    /// En Linux/macOS, `C:\…` sería un nombre relativo válido: debe salir incompatible sin mirar
    /// el disco. Las relativas nunca se comprueban.
    #[test]
    fn foreign_path_is_never_reinterpreted() {
        let p = Path::new(r"C:\Users\Kero\Instances\x");
        if cfg!(windows) {
            assert!(matches!(
                check_game_dir(p),
                PathCheck::Exists | PathCheck::Missing
            ));
        } else {
            assert_eq!(
                check_game_dir(p),
                PathCheck::Incompatible(PathStyle::WindowsDrive)
            );
            assert_eq!(
                check_game_dir(Path::new(r"\\NAS\juegos")),
                PathCheck::Incompatible(PathStyle::WindowsUnc)
            );
        }
        assert_eq!(
            check_game_dir(Path::new("Instances/x")),
            PathCheck::Relative
        );
    }

    #[test]
    fn unc_is_not_checked_on_windows() {
        if cfg!(windows) {
            assert_eq!(
                check_game_dir(Path::new(r"\\servidor-que-no-existe.invalid\x")),
                PathCheck::NotChecked
            );
        }
    }
}
