//! `kero-inspect`: vista previa de migración del launcher WPF, **solo lectura**.
//!
//! Uso:
//!   cargo run -p kero-legacy --bin kero-inspect -- --legacy-root "RUTA"
//!
//! Códigos de salida:
//!   0  vista previa generada
//!   2  argumentos incorrectos
//!   3  la carpeta no existe o no contiene `Data/`
//!   4  la carpeta existe, pero no hay perfiles ni configuración legibles
//!   5  error de lectura del sistema (permisos, disco…)

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use kero_legacy::{read_legacy, report, LegacyError};

const EXIT_USAGE: u8 = 2;
const EXIT_NOT_FOUND: u8 = 3;
const EXIT_NO_VALID_DATA: u8 = 4;
const EXIT_IO: u8 = 5;

const USAGE: &str = "\
Uso: kero-inspect --legacy-root <RUTA>

Muestra qué se importaría del launcher anterior (carpeta .TecniLauncher)
sin crear, modificar, mover ni borrar ningún archivo.

Opciones:
  --legacy-root <RUTA>  Carpeta raíz antigua (la que contiene Data/, Global/, Instances/)
  -h, --help            Muestra esta ayuda";

fn main() -> ExitCode {
    let root = match parse_args(std::env::args_os().skip(1)) {
        Ok(Args::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(Args::Run(root)) => absolute(root),
        Err(msg) => {
            eprintln!("error: {msg}\n\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };

    let preview = match read_legacy(&root) {
        Ok(p) => p,
        Err(e @ LegacyError::NotFound(_)) => {
            eprintln!("error: {e}");
            eprintln!("Resumen: {}.", report::READ_ONLY_SUMMARY);
            return ExitCode::from(EXIT_NOT_FOUND);
        }
        Err(e @ LegacyError::Io { .. }) => {
            eprintln!("error: {e}");
            eprintln!("Resumen: {}.", report::READ_ONLY_SUMMARY);
            return ExitCode::from(EXIT_IO);
        }
    };

    print!("{}", report::render(&preview));

    if !preview.has_valid_data() {
        eprintln!("error: la carpeta no contiene perfiles ni configuración legibles");
        return ExitCode::from(EXIT_NO_VALID_DATA);
    }
    ExitCode::SUCCESS
}

/// Ruta absoluta para que el informe muestre rutas completas. Solo consulta la carpeta actual.
fn absolute(root: PathBuf) -> PathBuf {
    if root.is_absolute() {
        return root;
    }
    match std::env::current_dir() {
        Ok(cwd) => cwd.join(root),
        Err(_) => root,
    }
}

enum Args {
    Help,
    Run(PathBuf),
}

fn parse_args(args: impl Iterator<Item = OsString>) -> Result<Args, String> {
    let mut root: Option<PathBuf> = None;
    let mut args = args;

    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy();
        if text == "-h" || text == "--help" {
            return Ok(Args::Help);
        }

        let value = if text == "--legacy-root" {
            args.next()
                .ok_or("falta la ruta después de --legacy-root")?
        } else if let Some(v) = text.strip_prefix("--legacy-root=") {
            // Solo para rutas representables como texto; la forma con espacio admite cualquier ruta.
            OsString::from(v)
        } else {
            return Err(format!("argumento desconocido: {text}"));
        };

        if root.is_some() {
            return Err("--legacy-root solo se puede indicar una vez".to_owned());
        }
        if value.is_empty() {
            return Err("la ruta de --legacy-root está vacía".to_owned());
        }
        root = Some(PathBuf::from(value));
    }

    root.map(Args::Run)
        .ok_or_else(|| "falta --legacy-root".to_owned())
}
