//! Lectura y guardado de `state.json`.
//!
//! Protocolo de guardado (con el bloqueo tomado):
//! 1. Releer `state.json` y comprobar que no cambió desde que se leyó la base (`Changed`).
//! 2. Escribir el estado nuevo completo en `state.json.tmp-<pid>-<nanos>` (`create_new`) y
//!    forzarlo a disco (`sync_all`).
//! 3. Releer ese temporal y comprobar que coincide con lo que se quería guardar.
//! 4. Si había estado anterior, copiarlo a `backups/state.r<revisión>-<nanos>.json` (forzado a disco).
//! 5. Renombrar el temporal sobre `state.json`. **Este es el único punto de confirmación.**
//! 6. En Linux/macOS, forzar a disco la carpeta para que el renombrado sobreviva a un corte.
//!
//! Si algo falla antes del paso 5, `state.json` queda intacto y se borra solo el temporal creado
//! en esta operación. Una copia en `backups/` creada antes de fallar se conserva (es inofensiva).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use md5::{Digest, Md5};
use serde_json::Value;

use crate::format::{StoreFile, OLDEST_READABLE_SCHEMA, SCHEMA_VERSION};
use crate::lock::StoreLock;
use crate::{StoreError, BACKUP_DIR, STATE_FILE, TEMP_PREFIX};

/// Tamaño máximo aceptado para `state.json`.
const MAX_STATE_BYTES: u64 = 64 * 1024 * 1024;

/// Huella usada cuando no existe `state.json`.
const ABSENT: &str = "absent";

/// Estado leído del destino, con la huella que permite detectar cambios posteriores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedStore {
    pub state: StoreFile,
    /// MD5 de los bytes de `state.json`, o `absent`.
    pub fingerprint: String,
    pub existed: bool,
}

/// Puntos donde una prueba puede provocar un fallo. Solo para pruebas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailPoint {
    /// Error tras escribir el temporal (antes de la copia y del renombrado).
    AfterTempWrite,
    /// Error tras crear la copia de seguridad, justo antes del renombrado.
    AfterBackup,
    /// Simula que el proceso muere tras escribir el temporal: no limpia nada.
    CrashAfterTempWrite,
}

#[derive(Debug, Clone, Default)]
pub struct CommitOptions {
    #[doc(hidden)]
    pub fail_at: Option<FailPoint>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitReport {
    pub revision: u64,
    pub state_path: PathBuf,
    /// Copia del estado anterior, si lo había.
    pub backup: Option<PathBuf>,
}

/// Lee el almacén de `dest` sin modificar nada. Sin `state.json` devuelve un estado vacío.
pub fn load(dest: &Path) -> Result<LoadedStore, StoreError> {
    let path = dest.join(STATE_FILE);
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(LoadedStore {
                state: StoreFile::empty(),
                fingerprint: ABSENT.to_owned(),
                existed: false,
            })
        }
        Err(e) => return Err(StoreError::io(&path, e)),
        Ok(m) if m.file_type().is_symlink() => return Err(StoreError::UnexpectedLink { path }),
        Ok(m) if !m.is_file() => {
            return Err(corrupt(dest, &path, "no es un archivo".to_owned()));
        }
        Ok(m) if m.len() > MAX_STATE_BYTES => {
            return Err(corrupt(dest, &path, "tamaño excesivo".to_owned()));
        }
        Ok(_) => {}
    }
    let bytes = fs::read(&path).map_err(|e| StoreError::io(&path, e))?;
    let state = parse(dest, &path, &bytes)?;
    Ok(LoadedStore {
        state,
        fingerprint: md5_hex(&bytes),
        existed: true,
    })
}

fn parse(dest: &Path, path: &Path, bytes: &[u8]) -> Result<StoreFile, StoreError> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|e| corrupt(dest, path, format!("JSON no válido: {e}")))?;
    let version = value
        .get("schema_version")
        .and_then(Value::as_u64)
        .ok_or_else(|| corrupt(dest, path, "falta schema_version".to_owned()))?;
    if version > u64::from(SCHEMA_VERSION) {
        return Err(StoreError::NewerSchema {
            path: path.to_path_buf(),
            found: version,
            supported: SCHEMA_VERSION,
        });
    }
    if version < u64::from(OLDEST_READABLE_SCHEMA) {
        return Err(corrupt(
            dest,
            path,
            format!("schema_version {version} no válido"),
        ));
    }
    if version < 2 && value.get("last_played").is_some() {
        return Err(corrupt(
            dest,
            path,
            "last_played no existe en el esquema 1".to_owned(),
        ));
    }
    let mut state: StoreFile = serde_json::from_value(value)
        .map_err(|e| corrupt(dest, path, format!("estructura no válida: {e}")))?;
    // Se guarda con el esquema actual en la siguiente escritura.
    state.schema_version = SCHEMA_VERSION;

    let mut ids = std::collections::HashSet::new();
    for p in &state.profiles {
        if !ids.insert(p.id.as_str()) {
            return Err(corrupt(
                dest,
                path,
                format!("ID de perfil repetido: {}", p.id),
            ));
        }
    }
    Ok(state)
}

fn corrupt(dest: &Path, path: &Path, reason: String) -> StoreError {
    StoreError::Corrupt {
        path: path.to_path_buf(),
        reason,
        backups: list_backups(dest),
    }
}

/// Copias existentes, de la más antigua a la más reciente.
fn list_backups(dest: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dest.join(BACKUP_DIR))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    out.sort();
    out
}

/// Guarda `new_state` en el destino bloqueado por `lock`, partiendo de `base`.
///
/// `new_state.revision` debe ser `base.state.revision + 1`.
pub fn commit(
    lock: &StoreLock,
    base: &LoadedStore,
    new_state: &StoreFile,
    opts: &CommitOptions,
) -> Result<CommitReport, StoreError> {
    let dest = lock.dir();
    let state_path = dest.join(STATE_FILE);

    if new_state.schema_version != SCHEMA_VERSION || new_state.revision != base.state.revision + 1 {
        return Err(StoreError::VerifyFailed { path: state_path });
    }

    // 1. ¿Sigue igual que la base?
    let current = read_current(&state_path)?;
    let current_fp = current.as_deref().map(md5_hex);
    if current_fp.as_deref().unwrap_or(ABSENT) != base.fingerprint {
        return Err(StoreError::Changed);
    }
    let backups = dest.join(BACKUP_DIR);
    if let Ok(m) = fs::symlink_metadata(&backups) {
        if m.file_type().is_symlink() || !m.is_dir() {
            return Err(StoreError::UnexpectedLink { path: backups });
        }
    }

    let mut bytes = serde_json::to_vec_pretty(new_state).map_err(|e| StoreError::Io {
        path: state_path.clone(),
        source: std::io::Error::new(std::io::ErrorKind::InvalidData, e),
    })?;
    bytes.push(b'\n');

    // 2. Temporal completo y forzado a disco.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_path = dest.join(format!("{TEMP_PREFIX}{}-{nanos}", std::process::id()));
    let mut tmp = TempFile::create(&tmp_path)?;
    tmp.write_synced(&bytes)?;

    match opts.fail_at {
        Some(FailPoint::AfterTempWrite) => {
            return Err(StoreError::Injected(FailPoint::AfterTempWrite))
        }
        Some(FailPoint::CrashAfterTempWrite) => {
            tmp.keep();
            return Err(StoreError::Injected(FailPoint::CrashAfterTempWrite));
        }
        _ => {}
    }

    // 3. Verificación del temporal.
    let written = fs::read(&tmp_path).map_err(|e| StoreError::io(&tmp_path, e))?;
    match serde_json::from_slice::<StoreFile>(&written) {
        Ok(s) if &s == new_state => {}
        _ => return Err(StoreError::VerifyFailed { path: tmp_path }),
    }

    // 4. Copia del estado anterior.
    let backup = match &current {
        Some(old) => {
            fs::create_dir_all(&backups).map_err(|e| StoreError::io(&backups, e))?;
            let path = backups.join(format!("state.r{:06}-{nanos}.json", base.state.revision));
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|e| StoreError::io(&path, e))?;
            f.write_all(old)
                .and_then(|_| f.sync_all())
                .map_err(|e| StoreError::io(&path, e))?;
            Some(path)
        }
        None => None,
    };

    if opts.fail_at == Some(FailPoint::AfterBackup) {
        return Err(StoreError::Injected(FailPoint::AfterBackup));
    }

    // 5. Punto de confirmación.
    fs::rename(&tmp_path, &state_path).map_err(|e| StoreError::io(&state_path, e))?;
    tmp.keep();

    // 6. Durabilidad del renombrado (no disponible igual en Windows).
    #[cfg(unix)]
    {
        if let Ok(d) = fs::File::open(dest) {
            let _ = d.sync_all();
        }
    }

    Ok(CommitReport {
        revision: new_state.revision,
        state_path,
        backup,
    })
}

fn read_current(path: &Path) -> Result<Option<Vec<u8>>, StoreError> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(StoreError::io(path, e)),
        Ok(m) if m.file_type().is_symlink() => Err(StoreError::UnexpectedLink {
            path: path.to_path_buf(),
        }),
        Ok(_) => fs::read(path)
            .map(Some)
            .map_err(|e| StoreError::io(path, e)),
    }
}

pub(crate) fn md5_hex(bytes: &[u8]) -> String {
    Md5::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Temporal creado por esta operación. Se borra al soltarlo salvo que se llame a `keep`.
struct TempFile {
    path: PathBuf,
    file: Option<fs::File>,
    remove_on_drop: bool,
}

impl TempFile {
    fn create(path: &Path) -> Result<Self, StoreError> {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| StoreError::io(path, e))?;
        Ok(Self {
            path: path.to_path_buf(),
            file: Some(file),
            remove_on_drop: true,
        })
    }

    fn write_synced(&mut self, bytes: &[u8]) -> Result<(), StoreError> {
        let mut f = self.file.take().expect("temporal abierto");
        f.write_all(bytes)
            .and_then(|_| f.sync_all())
            .map_err(|e| StoreError::io(&self.path, e))
    }

    fn keep(&mut self) {
        self.remove_on_drop = false;
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        self.file.take();
        if self.remove_on_drop {
            let _ = fs::remove_file(&self.path);
        }
    }
}
