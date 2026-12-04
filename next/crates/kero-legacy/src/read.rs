use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Tamaño máximo que se acepta para `perfiles.json` o `config.json`.
/// Un archivo mayor no es del launcher: se trata como dañado.
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

pub(crate) enum ReadOutcome {
    Missing,
    Unreadable(String),
    Json(serde_json::Value),
}

/// Abre un archivo **solo para lectura** y lo interpreta como JSON (UTF-8, con o sin BOM).
pub(crate) fn read_json(path: &Path) -> ReadOutcome {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return ReadOutcome::Missing,
        Err(e) => return ReadOutcome::Unreadable(e.to_string()),
    };

    let mut bytes = Vec::new();
    if let Err(e) = file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes) {
        return ReadOutcome::Unreadable(e.to_string());
    }
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return ReadOutcome::Unreadable(format!("ocupa más de {MAX_FILE_BYTES} bytes"));
    }

    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    if body.iter().all(u8::is_ascii_whitespace) {
        return ReadOutcome::Unreadable("está vacío".to_owned());
    }

    match serde_json::from_slice(body) {
        Ok(v) => ReadOutcome::Json(v),
        Err(e) => ReadOutcome::Unreadable(format!("JSON no válido: {e}")),
    }
}
