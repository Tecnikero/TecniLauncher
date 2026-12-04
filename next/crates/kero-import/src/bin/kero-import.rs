//! `kero-import`: importa perfiles y ajustes del launcher WPF a un almacén de KeroLauncher Next.
//!
//! Sin `--confirm` solo muestra el plan (vista previa) y no escribe nada.
//! Con `--confirm <CÓDIGO>` aplica el plan solo si el código coincide con el plan actual.
//!
//! Uso:
//!   cargo run -p kero-import --bin kero-import -- --legacy-root "ORIGEN" --dest "DESTINO" [opciones]
//!
//! Códigos de salida:
//!   0   vista previa generada, o plan aplicado (o nada que aplicar)
//!   2   argumentos incorrectos (incluye IDs de perfil desconocidos)
//!   3   el origen no existe o no contiene `Data/`
//!   4   el origen no tiene perfiles ni configuración legibles
//!   5   error de lectura del sistema (permisos, disco…)
//!   6   el plan ya no vale: el origen o el destino cambiaron, o el código no coincide
//!   7   destino prohibido (es el origen, está dentro, lo contiene, o es una carpeta de juego)
//!   8   el almacén de destino no se puede usar (dañado, versión más nueva, enlace)
//!   9   el destino está bloqueado por otra importación
//!   10  falló la escritura; el estado anterior sigue intacto

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use kero_import::{apply, plan, report, ApplyOptions, ImportError, ProfileSelection, Selection};
use kero_legacy::LegacyError;
use kero_storage::StoreError;

const EXIT_USAGE: u8 = 2;
const EXIT_NOT_FOUND: u8 = 3;
const EXIT_NO_VALID_DATA: u8 = 4;
const EXIT_IO: u8 = 5;
const EXIT_STALE: u8 = 6;
const EXIT_FORBIDDEN: u8 = 7;
const EXIT_STORE_UNUSABLE: u8 = 8;
const EXIT_LOCKED: u8 = 9;
const EXIT_WRITE_FAILED: u8 = 10;

const USAGE: &str = "\
Uso: kero-import --legacy-root <RUTA> --dest <RUTA> [opciones]

Importa perfiles y ajustes del launcher anterior a una carpeta de KeroLauncher Next.
Sin --confirm solo muestra el plan: no escribe nada.
Nunca modifica el origen, las instancias, los mundos ni los mods.
No lee sesiones, tokens, contraseñas ni secretos.

Opciones:
  --legacy-root <RUTA>  Carpeta antigua (la que contiene Data/). Solo se lee.
  --dest <RUTA>         Carpeta de datos de Next. Obligatoria: no hay destino por defecto.
  --profile <ID>        Importa el perfil con ese ID (se ve en la vista previa). Repetible.
  --all-profiles        Importa todos los perfiles del origen.
  --settings            Importa también los ajustes compatibles.
  --confirm <CÓDIGO>    Aplica el plan cuyo código se mostró en la vista previa.
  -h, --help            Muestra esta ayuda

Códigos de salida: 0 bien · 2 uso · 3 origen no encontrado · 4 sin datos válidos ·
5 error de lectura · 6 plan desactualizado o código distinto · 7 destino prohibido ·
8 almacén de destino inutilizable · 9 destino bloqueado · 10 falló la escritura (estado intacto)";

#[derive(Debug, Default)]
struct Args {
    legacy_root: Option<PathBuf>,
    dest: Option<PathBuf>,
    profiles: Vec<String>,
    all_profiles: bool,
    settings: bool,
    confirm: Option<String>,
}

#[derive(Clone, Copy)]
enum Phase {
    Plan,
    Apply,
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args_os().skip(1)) {
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(Some(a)) => a,
        Err(msg) => {
            eprintln!("error: {msg}\n\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let source = absolute(args.legacy_root.expect("validado"));
    let dest = absolute(args.dest.expect("validado"));
    let selection = Selection {
        profiles: if args.all_profiles {
            ProfileSelection::All
        } else if args.profiles.is_empty() {
            ProfileSelection::None
        } else {
            ProfileSelection::Ids(args.profiles)
        },
        settings: args.settings,
    };

    let plan = match plan(&source, &dest, &selection) {
        Ok(p) => p,
        Err(e) => return fail(&e, Phase::Plan),
    };
    print!("{}", report::render_plan(&plan));

    let Some(code) = args.confirm else {
        println!("\nResumen: {}.", report::PREVIEW_SUMMARY);
        return ExitCode::SUCCESS;
    };
    if !code.trim().eq_ignore_ascii_case(&plan.code) {
        eprintln!(
            "error: el código «{}» no coincide con el plan actual ({}). \
             Revisa la vista previa de arriba y confirma con su código. No se escribió nada.",
            code.trim(),
            plan.code
        );
        return ExitCode::from(EXIT_STALE);
    }

    match apply(&plan, &ApplyOptions::default()) {
        Ok(r) => {
            print!("{}", report::render_applied(&r));
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e, Phase::Apply),
    }
}

fn fail(e: &ImportError, phase: Phase) -> ExitCode {
    eprintln!("error: {e}");
    let code = match e {
        ImportError::Legacy(LegacyError::NotFound(_)) => EXIT_NOT_FOUND,
        ImportError::Legacy(LegacyError::Io { .. }) => EXIT_IO,
        ImportError::NoValidData => EXIT_NO_VALID_DATA,
        ImportError::UnknownProfiles(_) => EXIT_USAGE,
        ImportError::SourceChangedDuringRead | ImportError::StalePlan(_) => EXIT_STALE,
        ImportError::Store(s) => match s {
            StoreError::ForbiddenDestination { .. } => EXIT_FORBIDDEN,
            StoreError::Corrupt { .. }
            | StoreError::NewerSchema { .. }
            | StoreError::UnexpectedLink { .. } => EXIT_STORE_UNUSABLE,
            StoreError::Locked { .. } => EXIT_LOCKED,
            StoreError::Changed => EXIT_STALE,
            StoreError::VerifyFailed { .. } | StoreError::Injected(_) => EXIT_WRITE_FAILED,
            StoreError::Io { .. } => match phase {
                Phase::Plan => EXIT_IO,
                Phase::Apply => EXIT_WRITE_FAILED,
            },
        },
        ImportError::Io { .. } => match phase {
            Phase::Plan => EXIT_IO,
            Phase::Apply => EXIT_WRITE_FAILED,
        },
    };
    if code == EXIT_WRITE_FAILED {
        eprintln!(
            "state.json no se sustituyó: sigue siendo el anterior. \
             Vuelve a generar el plan e inténtalo otra vez."
        );
    } else if code == EXIT_LOCKED {
        eprintln!(
            "No se escribió nada. El bloqueo indica el proceso (pid), el equipo (host) y la hora \
             (created_unix_nanos). Bórralo solo si en ese equipo ya no existe ese proceso, o si el \
             equipo se reinició después de esa hora. Si hay dudas, espera. Después genera un plan nuevo."
        );
    } else {
        eprintln!("No se escribió nada.");
    }
    ExitCode::from(code)
}

/// Ruta absoluta respecto a la carpeta actual. Solo consulta la carpeta actual.
fn absolute(p: PathBuf) -> PathBuf {
    if p.is_absolute() {
        return p;
    }
    match std::env::current_dir() {
        Ok(cwd) => cwd.join(p),
        Err(_) => p,
    }
}

/// `Ok(None)` = ayuda.
fn parse_args(args: impl Iterator<Item = OsString>) -> Result<Option<Args>, String> {
    let mut a = Args::default();
    let mut args = args;
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy().into_owned();
        let mut value = |name: &str| -> Result<OsString, String> {
            let v = args
                .next()
                .ok_or_else(|| format!("falta el valor después de {name}"))?;
            if v.is_empty() {
                return Err(format!("el valor de {name} está vacío"));
            }
            Ok(v)
        };
        match text.as_str() {
            "-h" | "--help" => return Ok(None),
            "--legacy-root" => {
                if a.legacy_root.is_some() {
                    return Err("--legacy-root solo se puede indicar una vez".into());
                }
                a.legacy_root = Some(PathBuf::from(value("--legacy-root")?));
            }
            "--dest" => {
                if a.dest.is_some() {
                    return Err("--dest solo se puede indicar una vez".into());
                }
                a.dest = Some(PathBuf::from(value("--dest")?));
            }
            "--profile" => {
                let id = value("--profile")?.to_string_lossy().trim().to_lowercase();
                if !a.profiles.contains(&id) {
                    a.profiles.push(id);
                }
            }
            "--all-profiles" => a.all_profiles = true,
            "--settings" => a.settings = true,
            "--confirm" => {
                if a.confirm.is_some() {
                    return Err("--confirm solo se puede indicar una vez".into());
                }
                a.confirm = Some(value("--confirm")?.to_string_lossy().into_owned());
            }
            other => return Err(format!("argumento desconocido: {other}")),
        }
    }
    if a.legacy_root.is_none() {
        return Err("falta --legacy-root".into());
    }
    if a.dest.is_none() {
        return Err("falta --dest (no hay destino por defecto)".into());
    }
    if a.all_profiles && !a.profiles.is_empty() {
        return Err("usa --all-profiles o --profile, no los dos".into());
    }
    if a.confirm.is_some() && !a.all_profiles && a.profiles.is_empty() && !a.settings {
        return Err(
            "--confirm necesita una selección: --profile, --all-profiles o --settings".into(),
        );
    }
    Ok(Some(a))
}
