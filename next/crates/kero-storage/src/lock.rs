//! Bloqueo del destino durante un guardado.
//!
//! Se crea `kero-store.lock` con `create_new` (falla si ya existe): solo una operación a la vez.
//! Al soltarlo se borra **solo si su contenido sigue siendo el nuestro**.
//! Si el proceso muere, el archivo queda: el siguiente intento falla con `Locked` y explica
//! cómo seguir. No se rompen bloqueos automáticamente.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{StoreError, LOCK_FILE};

#[derive(Debug)]
pub struct StoreLock {
    path: PathBuf,
    dir: PathBuf,
    token: String,
}

impl StoreLock {
    /// Toma el bloqueo de `dir` (que debe existir).
    pub fn acquire(dir: &Path) -> Result<Self, StoreError> {
        let path = dir.join(LOCK_FILE);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        // Equipo, si se conoce: un destino en red lo puede bloquear otro equipo.
        let host = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "desconocido".to_owned());
        let token = format!(
            "pid={} host={host} created_unix_nanos={nanos}\n",
            std::process::id()
        );

        let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let owner = fs::read_to_string(&path)
                    .map(|s| s.trim().to_owned())
                    .unwrap_or_else(|_| "desconocido".to_owned());
                return Err(StoreError::Locked { path, owner });
            }
            Err(e) => return Err(StoreError::io(&path, e)),
        };
        let written = file
            .write_all(token.as_bytes())
            .and_then(|_| file.sync_all());
        if let Err(e) = written {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(StoreError::io(&path, e));
        }
        Ok(Self {
            path,
            dir: dir.to_path_buf(),
            token,
        })
    }

    /// Carpeta bloqueada.
    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

impl Drop for StoreLock {
    fn drop(&mut self) {
        if fs::read_to_string(&self.path).ok().as_deref() == Some(self.token.as_str()) {
            let _ = fs::remove_file(&self.path);
        }
    }
}
