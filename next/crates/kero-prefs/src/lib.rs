//! Preferencias locales de la app de escritorio de KeroLauncher Next.
//!
//! Hoy solo guardan **la carpeta `.TecniLauncher`** que el usuario eligió en Jugar, para abrirla
//! al iniciar sin volver a preguntar. Nada más: ni sesiones, ni credenciales, ni perfiles.
//!
//! - El archivo es distinto de los datos del launcher (`Data/`) y vive en la carpeta de configuración de la app (la
//!   app de escritorio decide la ruta; estas funciones la reciben).
//! - Guardar escribe un temporal en la misma carpeta y lo renombra: nunca queda un archivo a
//!   medias. Si `preferences.json` es un enlace, no se sigue ni se sustituye.
//! - Leer no crea nada. Un archivo que falta es «primer inicio», no un error.
//! - Un archivo de una versión más nueva no se sobrescribe.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Nombre del archivo dentro de la carpeta de configuración de la app.
pub const FILE_NAME: &str = "preferences.json";
/// Versión del formato que escribe esta versión.
pub const SCHEMA: u32 = 1;
/// Límite de tamaño: el archivo solo guarda una ruta.
const MAX_BYTES: u64 = 64 * 1024;

/// Contenido de `preferences.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub schema: u32,
    /// Carpeta de datos de Next elegida en Jugar (ruta absoluta).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_folder: Option<PathBuf>,
    /// Ajustes › «Ocultar el launcher al jugar». En el WPF no se guardaba; aquí sí.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_on_play: bool,
    /// Ajustes › «RAM predeterminada» para perfiles nuevos (MB). `None` = 4 GB, como el WPF.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_memory_mb: Option<u32>,
    /// Ajustes › Minecraft: opciones de `options.txt` para perfiles nuevos, solo las elegidas. Las
    /// valida `kero_play::game_options`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub game_options: BTreeMap<String, String>,
    /// Ajustes › «Recibir versiones beta»: el actualizador mira el canal Beta además de Stable.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub beta_updates: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            schema: SCHEMA,
            library_folder: None,
            hide_on_play: false,
            default_memory_mb: None,
            game_options: BTreeMap::new(),
            beta_updates: false,
        }
    }
}

#[derive(Debug)]
pub enum PrefsError {
    /// El archivo no se entiende (JSON inválido, demasiado grande, ruta relativa…).
    Corrupt { path: PathBuf, reason: String },
    /// Lo escribió una versión más nueva de Next: no se toca.
    NewerSchema { path: PathBuf, found: u32 },
    /// `preferences.json` es un enlace (o no es un archivo normal): no se sigue.
    UnexpectedLink { path: PathBuf },
    /// Error del sistema (permisos, disco…).
    Io { path: PathBuf, source: io::Error },
}

impl fmt::Display for PrefsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Corrupt { path, reason } => write!(
                f,
                "las preferencias de {} están dañadas ({reason})",
                path.display()
            ),
            Self::NewerSchema { path, found } => write!(
                f,
                "las preferencias de {} son de una versión más nueva de Next (formato {found}); \
                 no se modifican",
                path.display()
            ),
            Self::UnexpectedLink { path } => write!(
                f,
                "{} no es un archivo normal (¿enlace?); no se sigue ni se sustituye",
                path.display()
            ),
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

impl std::error::Error for PrefsError {}

fn io_err(path: &Path, source: io::Error) -> PrefsError {
    PrefsError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Lee las preferencias. `Ok(None)` si el archivo no existe (primer inicio). No crea nada.
pub fn load(file: &Path) -> Result<Option<Preferences>, PrefsError> {
    let meta = match fs::symlink_metadata(file) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_err(file, e)),
    };
    if !meta.file_type().is_file() {
        return Err(PrefsError::UnexpectedLink {
            path: file.to_path_buf(),
        });
    }
    if meta.len() > MAX_BYTES {
        return Err(PrefsError::Corrupt {
            path: file.to_path_buf(),
            reason: format!("ocupa {} bytes", meta.len()),
        });
    }
    let bytes = fs::read(file).map_err(|e| io_err(file, e))?;
    let corrupt = |reason: String| PrefsError::Corrupt {
        path: file.to_path_buf(),
        reason,
    };
    // Primero el formato, para no confundir un archivo más nuevo con uno dañado.
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| corrupt(format!("JSON no válido: {e}")))?;
    let schema = value
        .get("schema")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| corrupt("falta «schema»".into()))?;
    if schema > u64::from(SCHEMA) {
        return Err(PrefsError::NewerSchema {
            path: file.to_path_buf(),
            found: u32::try_from(schema).unwrap_or(u32::MAX),
        });
    }
    if schema != u64::from(SCHEMA) {
        return Err(corrupt(format!("formato {schema} desconocido")));
    }
    let prefs: Preferences =
        serde_json::from_value(value).map_err(|e| corrupt(format!("contenido no válido: {e}")))?;
    if let Some(folder) = &prefs.library_folder {
        if !folder.is_absolute() {
            return Err(corrupt(
                "la carpeta guardada no es una ruta absoluta".into(),
            ));
        }
    }
    Ok(Some(prefs))
}

/// Guarda las preferencias de forma atómica (temporal + renombrado). Crea la carpeta de
/// configuración si falta. No sustituye un enlace ni un archivo de una versión más nueva; un
/// archivo dañado sí se sustituye (solo guarda una ruta y el usuario la acaba de elegir).
pub fn save(file: &Path, prefs: &Preferences) -> Result<(), PrefsError> {
    match load(file) {
        Ok(_) | Err(PrefsError::Corrupt { .. }) => {}
        Err(e) => return Err(e),
    }
    if let Some(folder) = &prefs.library_folder {
        if !folder.is_absolute() {
            return Err(PrefsError::Corrupt {
                path: file.to_path_buf(),
                reason: "la carpeta a guardar no es una ruta absoluta".into(),
            });
        }
    }
    let dir = file
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .ok_or_else(|| PrefsError::Corrupt {
            path: file.to_path_buf(),
            reason: "ruta de preferencias sin carpeta".into(),
        })?;
    fs::create_dir_all(dir).map_err(|e| io_err(dir, e))?;

    let mut body = serde_json::to_vec_pretty(prefs).map_err(|e| PrefsError::Corrupt {
        path: file.to_path_buf(),
        reason: e.to_string(),
    })?;
    body.push(b'\n');

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = dir.join(format!("{FILE_NAME}.tmp-{}-{nanos}", std::process::id()));
    let write = || -> io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(&body)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, file)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        io_err(file, e)
    })
}

/// Recuerda `folder` como carpeta de datos de Jugar, conservando el resto de preferencias.
pub fn remember_library_folder(file: &Path, folder: &Path) -> Result<(), PrefsError> {
    let mut prefs = match load(file) {
        Ok(p) => p.unwrap_or_default(),
        Err(PrefsError::Corrupt { .. }) => Preferences::default(),
        Err(e) => return Err(e),
    };
    prefs.library_folder = Some(folder.to_path_buf());
    save(file, &prefs)
}

/// Guarda «Ocultar el launcher al jugar», conservando el resto de preferencias.
pub fn remember_hide_on_play(file: &Path, hide: bool) -> Result<(), PrefsError> {
    let mut prefs = match load(file) {
        Ok(p) => p.unwrap_or_default(),
        Err(PrefsError::Corrupt { .. }) => Preferences::default(),
        Err(e) => return Err(e),
    };
    prefs.hide_on_play = hide;
    save(file, &prefs)
}

/// Guarda las opciones de Minecraft para perfiles nuevos, conservando el resto de preferencias.
pub fn remember_game_options(
    file: &Path,
    options: BTreeMap<String, String>,
) -> Result<(), PrefsError> {
    let mut prefs = match load(file) {
        Ok(p) => p.unwrap_or_default(),
        Err(PrefsError::Corrupt { .. }) => Preferences::default(),
        Err(e) => return Err(e),
    };
    prefs.game_options = options;
    save(file, &prefs)
}

/// Guarda si se reciben las versiones beta de Next.
pub fn remember_beta_updates(file: &Path, beta: bool) -> Result<(), PrefsError> {
    let mut prefs = match load(file) {
        Ok(p) => p.unwrap_or_default(),
        Err(PrefsError::Corrupt { .. }) => Preferences::default(),
        Err(e) => return Err(e),
    };
    prefs.beta_updates = beta;
    save(file, &prefs)
}

/// Guarda la RAM predeterminada para perfiles nuevos.
pub fn remember_default_memory(file: &Path, mb: u32) -> Result<(), PrefsError> {
    let mut prefs = match load(file) {
        Ok(p) => p.unwrap_or_default(),
        Err(PrefsError::Corrupt { .. }) => Preferences::default(),
        Err(e) => return Err(e),
    };
    prefs.default_memory_mb = Some(mb);
    save(file, &prefs)
}
