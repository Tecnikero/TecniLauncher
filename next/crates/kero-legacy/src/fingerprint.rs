//! Huella del origen: detecta si los datos del WPF cambiaron entre la vista previa y la escritura.
//!
//! Solo lee los archivos que también lee el importador. Nunca abre sesiones ni secretos.
//! MD5 se usa como suma de comprobación para detectar cambios, no como protección criptográfica.

use std::io::Read;
use std::path::Path;

use md5::{Digest, Md5};

use crate::read::MAX_FILE_BYTES;

/// Archivos de `Data/` que forman la huella (los únicos que lee el importador).
pub const SOURCE_FILES: [&str; 3] = ["perfiles.json", "perfiles.json.bak", "config.json"];

/// Huella hexadecimal de `Data/perfiles.json`, `Data/perfiles.json.bak` y `Data/config.json`
/// (contenido o ausencia de cada uno). Solo lectura.
pub fn source_fingerprint(root: &Path) -> std::io::Result<String> {
    let data = root.join("Data");
    let mut hasher = Md5::new();
    hasher.update(b"kero-legacy-source-v1\n");
    for name in SOURCE_FILES {
        hasher.update(name.as_bytes());
        match std::fs::File::open(data.join(name)) {
            Ok(file) => {
                let mut bytes = Vec::new();
                file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
                hasher.update(b"\x01");
                hasher.update((bytes.len() as u64).to_le_bytes());
                hasher.update(&bytes);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => hasher.update(b"\x00"),
            Err(e) => return Err(e),
        }
    }
    Ok(hex(&hasher.finalize()))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
