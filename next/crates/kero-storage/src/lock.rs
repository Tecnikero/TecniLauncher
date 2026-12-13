//! Bloqueos entre procesos (o ventanas) de Next.
//!
//! El bloqueo es del sistema operativo (archivo abierto en exclusiva en Windows, `flock` en Linux
//! y macOS), no la existencia del archivo: si Next se cierra o se cuelga a medias, el sistema lo
//! suelta solo y el archivo que quede no impide nada.

use std::fs::{self, File};
use std::io::{self, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{StoreError, LOCK_FILE};

/// Archivo bloqueado en exclusiva. Al soltarlo se borra.
#[derive(Debug)]
pub struct FileLock {
    path: PathBuf,
    file: Option<File>,
}

impl FileLock {
    /// Toma el bloqueo (crea el archivo si falta). `Ok(None)` si lo tiene otro.
    pub fn acquire(path: &Path) -> io::Result<Option<Self>> {
        let Some(mut file) = sys::open_locked(path)? else {
            return Ok(None);
        };
        // Solo informativo: quién lo tiene.
        let host = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "desconocido".to_owned());
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let owner = format!(
            "pid={} host={host} created_unix_nanos={nanos}\n",
            std::process::id()
        );
        let _ = file
            .set_len(0)
            .and_then(|_| file.rewind())
            .and_then(|_| file.write_all(owner.as_bytes()));
        Ok(Some(Self {
            path: path.to_path_buf(),
            file: Some(file),
        }))
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        // En Unix se borra antes de soltar (quien espere verá que el archivo ya no es ese). En
        // Windows no se puede borrar abierto: si otro lo toma justo después, el borrado falla.
        if cfg!(unix) {
            let _ = fs::remove_file(&self.path);
            self.file = None;
        } else {
            self.file = None;
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(windows)]
mod sys {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::Path;

    const FILE_SHARE_READ: u32 = 1;
    const ERROR_SHARING_VIOLATION: i32 = 32;

    /// Los demás pueden leerlo (para saber quién lo tiene), pero no abrirlo para escribir.
    pub fn open_locked(path: &Path) -> io::Result<Option<File>> {
        match OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(FILE_SHARE_READ)
            .open(path)
        {
            Ok(f) => Ok(Some(f)),
            Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

#[cfg(unix)]
mod sys {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    // Iguales en Linux y macOS.
    const LOCK_EX: i32 = 2;
    const LOCK_NB: i32 = 4;

    extern "C" {
        fn flock(fd: i32, operation: i32) -> i32;
    }

    pub fn open_locked(path: &Path) -> io::Result<Option<File>> {
        for _ in 0..10 {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(path)?;
            // SAFETY: `flock` solo usa el descriptor, válido mientras `file` vive.
            if unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) } != 0 {
                let e = io::Error::last_os_error();
                return if e.kind() == io::ErrorKind::WouldBlock {
                    Ok(None)
                } else {
                    Err(e)
                };
            }
            // Puede que el dueño anterior lo borrara entre abrirlo y bloquearlo: se comprueba que
            // sigue siendo el archivo que ven los demás.
            let mine = file.metadata()?;
            match std::fs::metadata(path) {
                Ok(m) if m.dev() == mine.dev() && m.ino() == mine.ino() => return Ok(Some(file)),
                _ => continue,
            }
        }
        Ok(None)
    }
}

/// Bloqueo de la carpeta `Data` durante un guardado: solo una operación a la vez.
#[derive(Debug)]
pub struct StoreLock {
    dir: PathBuf,
    _lock: FileLock,
}

impl StoreLock {
    /// Toma el bloqueo de `dir` (que debe existir).
    pub fn acquire(dir: &Path) -> Result<Self, StoreError> {
        let path = dir.join(LOCK_FILE);
        match FileLock::acquire(&path) {
            Ok(Some(lock)) => Ok(Self {
                dir: dir.to_path_buf(),
                _lock: lock,
            }),
            Ok(None) => {
                let owner = fs::read_to_string(&path)
                    .map(|s| s.trim().to_owned())
                    .unwrap_or_else(|_| "desconocido".to_owned());
                Err(StoreError::Locked { path, owner })
            }
            Err(e) => Err(StoreError::io(&path, e)),
        }
    }

    /// Carpeta bloqueada.
    pub fn dir(&self) -> &Path {
        &self.dir
    }
}
