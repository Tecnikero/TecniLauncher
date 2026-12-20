//! Puente del KeroLauncher WPF a KeroLauncher Next (solo Windows).
//!
//! La última actualización del WPF (1.7.0) es un zip firmado con la clave de siempre que trae este
//! programa con el nombre `TecniLauncher.exe` y el instalador de Next (`KeroLauncher-Next-setup.exe`).
//! El actualizador del WPF copia los dos en su carpeta y abre `TecniLauncher.exe`, o sea, esto:
//!
//! 1. Si Next ya está instalado, lo abre y termina. Así los accesos directos «KeroLauncher» del WPF
//!    siguen sirviendo.
//! 2. Si no, avisa, ejecuta el instalador en modo pasivo (solo una barra de progreso) y abre Next.
//!
//! Next usa la misma carpeta `.TecniLauncher`: perfiles, mundos y ajustes siguen ahí. Las sesiones
//! del WPF están cifradas con DPAPI y Next no las lee, así que hay que volver a iniciar sesión.

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::{Path, PathBuf};

/// Nombre del instalador que viaja en el zip, junto a este exe.
pub const SETUP: &str = "KeroLauncher-Next-setup.exe";
/// Ejecutable principal de Next dentro de su carpeta de instalación.
pub const NEXT_EXE: &str = "kero-desktop.exe";

/// Nombres con los que se instala Next: «KeroLauncher» desde la 0.1.8 y «KeroLauncher Next» antes.
pub const NAMES: [&str; 2] = ["KeroLauncher", "KeroLauncher Next"];

/// Dónde puede estar Next, en orden: las carpetas que guarda su instalador en el registro (una por
/// nombre) y las de por defecto (`%LOCALAPPDATA%\<nombre>`).
pub fn candidates(registry_dirs: &[Option<String>], local_app_data: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for d in registry_dirs.iter().flatten().map(|d| d.trim().trim_matches('"')).filter(|d| !d.is_empty()) {
        out.push(Path::new(d).join(NEXT_EXE));
    }
    if let Some(l) = local_app_data {
        out.extend(NAMES.iter().map(|n| l.join(n).join(NEXT_EXE)));
    }
    out
}

/// Valor por defecto de una clave en la salida de `reg query <clave> /ve`.
pub fn parse_reg_default(output: &str) -> Option<String> {
    output.lines().find_map(|l| {
        let i = l.find("REG_SZ")?;
        let v = l[i + "REG_SZ".len()..].trim();
        (!v.is_empty()).then(|| v.to_owned())
    })
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const NO_WINDOW: u32 = 0x0800_0000;
    const MB_OK: u32 = 0x0;
    const MB_OKCANCEL: u32 = 0x1;
    const MB_ICONINFORMATION: u32 = 0x40;
    const MB_ICONERROR: u32 = 0x10;
    const IDOK: i32 = 1;

    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: *mut core::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn message(text: &str, kind: u32) -> i32 {
        let (t, c) = (wide(text), wide("KeroLauncher"));
        unsafe { MessageBoxW(core::ptr::null_mut(), t.as_ptr(), c.as_ptr(), kind) }
    }

    fn reg_dir(name: &str) -> Option<String> {
        Command::new("reg")
            .args(["query", &format!(r"HKCU\Software\TecniStudio\{name}"), "/ve"])
            .creation_flags(NO_WINDOW)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| parse_reg_default(&String::from_utf8_lossy(&o.stdout)))
    }

    fn find_next() -> Option<PathBuf> {
        let reg: Vec<Option<String>> = NAMES.iter().map(|n| reg_dir(n)).collect();
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        candidates(&reg, local.as_deref()).into_iter().find(|p| p.is_file())
    }

    fn open(exe: &Path) -> bool {
        Command::new(exe).current_dir(exe.parent().unwrap_or(Path::new("."))).spawn().is_ok()
    }

    pub fn run() {
        if let Some(exe) = find_next() {
            if open(&exe) {
                return;
            }
        }
        let setup = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join(SETUP)))
            .filter(|s| s.is_file());
        let Some(setup) = setup else {
            message(
                "No se encontró el instalador del nuevo KeroLauncher.\n\nDescárgalo desde https://tecnistudio.online/launcher/",
                MB_OK | MB_ICONERROR,
            );
            return;
        };
        let ok = message(
            "KeroLauncher se renovó: ahora es más rápido y ligero.\n\n\
             La versión nueva se va a instalar en un momento. Tus perfiles, mundos y ajustes se mantienen \
             (están en la misma carpeta .TecniLauncher). Solo tendrás que volver a iniciar sesión.",
            MB_OKCANCEL | MB_ICONINFORMATION,
        );
        if ok != IDOK {
            return;
        }
        // `/P`: modo pasivo del instalador de Tauri (barra de progreso, sin preguntas).
        let installed = Command::new(&setup).arg("/P").status().map(|s| s.success()).unwrap_or(false);
        match find_next() {
            Some(exe) if installed && open(&exe) => {}
            _ => {
                message(
                    "No se pudo instalar el nuevo KeroLauncher.\n\nDescárgalo desde https://tecnistudio.online/launcher/",
                    MB_OK | MB_ICONERROR,
                );
            }
        }
    }
}

fn main() {
    #[cfg(windows)]
    win::run();
    #[cfg(not(windows))]
    eprintln!("El puente del KeroLauncher WPF solo funciona en Windows.");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primero_el_registro_y_luego_la_carpeta_de_siempre() {
        let reg = [None, Some("\"C:\\Users\\A\\AppData\\Local\\KeroLauncher Next\"".to_owned())];
        let c = candidates(&reg, Some(Path::new("D:\\L")));
        assert_eq!(c[0], Path::new("C:\\Users\\A\\AppData\\Local\\KeroLauncher Next").join(NEXT_EXE));
        assert_eq!(c[1], Path::new("D:\\L").join("KeroLauncher").join(NEXT_EXE));
        assert_eq!(c[2], Path::new("D:\\L").join("KeroLauncher Next").join(NEXT_EXE));
        assert_eq!(candidates(&[Some("  ".to_owned())], None), Vec::<PathBuf>::new());
    }

    #[test]
    fn lee_la_salida_de_reg_query() {
        let out = "\r\nHKEY_CURRENT_USER\\Software\\TecniStudio\\KeroLauncher Next\r\n    (Predeterminado)    REG_SZ    C:\\Users\\A\\AppData\\Local\\KeroLauncher Next\r\n\r\n";
        assert_eq!(parse_reg_default(out).as_deref(), Some("C:\\Users\\A\\AppData\\Local\\KeroLauncher Next"));
        assert_eq!(parse_reg_default("ERROR: no se encuentra"), None);
    }
}
