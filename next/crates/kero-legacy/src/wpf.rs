//! Lectura y escritura **en el sitio** de `Data/perfiles.json` y `Data/config.json` del launcher
//! WPF, con su mismo formato (D3 revisada, `docs/architecture/kero-next-foundation.md` §5).
//!
//! - El archivo se guarda como un [`Value`] con el orden de claves original: los campos que Next
//!   no conoce se conservan tal cual.
//! - [`to_wpf_bytes`] escribe como `System.Text.Json` con `WriteIndented = true` y el codificador
//!   por defecto: dos espacios, `"clave": valor`, saltos CRLF, sin BOM ni salto final; comillas,
//!   `&'+<>` y todo lo no ASCII como `\uXXXX` en mayúsculas. Así, sin cambios, los bytes son
//!   idénticos (comprobado con los archivos reales anonimizados).
//! - [`WpfFile::save`] no escribe si nada cambió. Si cambió, escribe como `Core.EscribirAtomico`
//!   del WPF: `<archivo>.tmp`, después el original pasa a `<archivo>.bak` y el `.tmp` ocupa su
//!   lugar. Nunca borra datos del usuario.
//! - Un archivo que no se puede leer como JSON **no se reescribe nunca** ([`WpfError::Damaged`]).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::read::MAX_FILE_BYTES;

pub const PROFILES_FILE: &str = "perfiles.json";
pub const CONFIG_FILE: &str = "config.json";

#[derive(Debug)]
pub enum WpfError {
    /// No se pudo leer o escribir el archivo.
    Io { path: PathBuf, message: String },
    /// El archivo existe pero no es el JSON que se espera. No se toca.
    Damaged { path: PathBuf, message: String },
}

impl std::fmt::Display for WpfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io { path, message } => write!(f, "{}: {message}", path.display()),
            Self::Damaged { path, message } => {
                write!(
                    f,
                    "{} está dañado y no se modificará: {message}",
                    path.display()
                )
            }
        }
    }
}

impl std::error::Error for WpfError {}

/// Lee JSON aceptando un BOM UTF-8 inicial, como `File.ReadAllText` de .NET. Al guardar se
/// escribe sin BOM, igual que el WPF.
fn parse(raw: &[u8]) -> serde_json::Result<Value> {
    serde_json::from_slice(raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(raw))
}

/// Un archivo JSON del WPF abierto para leer y, si cambia, guardar.
#[derive(Debug, Clone)]
pub struct WpfFile {
    path: PathBuf,
    /// Bytes tal como estaban en disco (`None` si el archivo no existía).
    original: Option<Vec<u8>>,
    /// Valor de partida cuando el archivo no existía.
    empty: Value,
    pub value: Value,
}

impl WpfFile {
    /// Abre `path`. Si no existe, empieza con `empty` (no se crea hasta [`Self::save`]).
    pub fn open(path: &Path, empty: Value) -> Result<Self, WpfError> {
        let io = |e: std::io::Error| WpfError::Io {
            path: path.to_path_buf(),
            message: e.to_string(),
        };
        let raw = match fs::metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    path: path.to_path_buf(),
                    original: None,
                    empty: empty.clone(),
                    value: empty,
                })
            }
            Err(e) => return Err(io(e)),
            Ok(m) if m.len() > MAX_FILE_BYTES => {
                return Err(WpfError::Damaged {
                    path: path.to_path_buf(),
                    message: format!("ocupa {} bytes, más de lo esperado", m.len()),
                })
            }
            Ok(_) => fs::read(path).map_err(io)?,
        };
        let value: Value = parse(&raw).map_err(|e| WpfError::Damaged {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
        if std::mem::discriminant(&value) != std::mem::discriminant(&empty) {
            return Err(WpfError::Damaged {
                path: path.to_path_buf(),
                message: "el contenido no tiene la forma esperada".into(),
            });
        }
        Ok(Self {
            path: path.to_path_buf(),
            original: Some(raw),
            empty,
            value,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Bytes que se escribirían ahora.
    pub fn bytes(&self) -> Vec<u8> {
        to_wpf_bytes(&self.value)
    }

    /// `true` si [`Self::save`] escribiría algo.
    pub fn changed(&self) -> bool {
        match &self.original {
            // Un archivo que no existía solo se crea si recibió algo.
            None => self.value != self.empty,
            // Se compara el contenido, no los bytes: un archivo con otro formato (p. ej. escrito
            // a mano) no se reescribe solo por estar formateado de otra manera.
            Some(raw) => parse(raw).ok().as_ref() != Some(&self.value),
        }
    }

    /// Guarda si algo cambió. Devuelve `true` si escribió.
    pub fn save(&mut self) -> Result<bool, WpfError> {
        if !self.changed() {
            return Ok(false);
        }
        let bytes = self.bytes();
        write_atomic(&self.path, &bytes)?;
        self.original = Some(bytes);
        Ok(true)
    }
}

/// Escribe como `Core.EscribirAtomico` del WPF: `.tmp` sincronizado y reemplazo con `.bak`.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), WpfError> {
    let io = |e: std::io::Error| WpfError::Io {
        path: path.to_path_buf(),
        message: e.to_string(),
    };
    let tmp = sibling(path, ".tmp");
    let bak = sibling(path, ".bak");
    {
        let mut f = fs::File::create(&tmp).map_err(io)?;
        f.write_all(bytes).map_err(io)?;
        f.sync_all().map_err(io)?;
    }
    if path.exists() {
        // El original se conserva como .bak antes de reemplazarlo.
        fs::copy(path, &bak).map_err(io)?;
    }
    fs::rename(&tmp, path).map_err(io)
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Serializa como `System.Text.Json` (`WriteIndented`, `JavaScriptEncoder.Default`).
pub fn to_wpf_bytes(v: &Value) -> Vec<u8> {
    let mut out = String::new();
    write_value(v, 0, &mut out);
    out.into_bytes()
}

fn write_value(v: &Value, depth: usize, out: &mut String) {
    fn newline(depth: usize, out: &mut String) {
        out.push_str("\r\n");
        for _ in 0..depth {
            out.push_str("  ");
        }
    }
    match v {
        Value::Object(m) if m.is_empty() => out.push_str("{}"),
        Value::Array(a) if a.is_empty() => out.push_str("[]"),
        Value::Object(m) => {
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(depth + 1, out);
                write_string(k, out);
                out.push_str(": ");
                write_value(x, depth + 1, out);
            }
            newline(depth, out);
            out.push('}');
        }
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(depth + 1, out);
                write_value(x, depth + 1, out);
            }
            newline(depth, out);
            out.push(']');
        }
        Value::String(s) => write_string(s, out),
        other => out.push_str(&other.to_string()),
    }
}

fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '"' | '&' | '\'' | '+' | '<' | '>' | '`' => {
                out.push_str(&format!("\\u{:04X}", c as u32))
            }
            c if (c as u32) < 0x20 || (c as u32) > 0x7E => {
                let mut units = [0u16; 2];
                for u in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{u:04X}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// `perfiles.json`: lista de perfiles del WPF. La clave de cada uno es `Nombre`.
#[derive(Debug, Clone)]
pub struct WpfProfiles(pub WpfFile);

impl WpfProfiles {
    pub fn open(data_dir: &Path) -> Result<Self, WpfError> {
        WpfFile::open(&data_dir.join(PROFILES_FILE), Value::Array(vec![])).map(Self)
    }

    pub fn list(&self) -> &[Value] {
        self.0.value.as_array().map(Vec::as_slice).unwrap_or(&[])
    }

    fn list_mut(&mut self) -> &mut Vec<Value> {
        if !self.0.value.is_array() {
            self.0.value = Value::Array(vec![]);
        }
        self.0.value.as_array_mut().expect("es una lista")
    }

    /// El perfil con ese `Nombre`.
    pub fn get(&self, name: &str) -> Option<&Map<String, Value>> {
        self.list()
            .iter()
            .filter_map(Value::as_object)
            .find(|p| p.get("Nombre").and_then(Value::as_str) == Some(name))
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut Map<String, Value>> {
        self.list_mut()
            .iter_mut()
            .filter_map(Value::as_object_mut)
            .find(|p| p.get("Nombre").and_then(Value::as_str) == Some(name))
    }

    /// Añade un perfil al final (como hace el WPF). `false` si ya hay uno con ese nombre.
    pub fn push(&mut self, mut profile: Map<String, Value>) -> bool {
        let Some(name) = profile
            .get("Nombre")
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            return false;
        };
        if self.get(&name).is_some() {
            return false;
        }
        refresh_computed(&mut profile);
        self.list_mut().push(Value::Object(profile));
        true
    }

    /// Quita el perfil con ese nombre. `false` si no estaba.
    pub fn remove(&mut self, name: &str) -> bool {
        let list = self.list_mut();
        let before = list.len();
        list.retain(|p| p.get("Nombre").and_then(Value::as_str) != Some(name));
        list.len() != before
    }

    /// Cambia campos de un perfil y recalcula los campos que el WPF deriva de ellos.
    pub fn update(&mut self, name: &str, change: impl FnOnce(&mut Map<String, Value>)) -> bool {
        match self.get_mut(name) {
            Some(p) => {
                change(p);
                refresh_computed(p);
                true
            }
            None => false,
        }
    }

    pub fn save(&mut self) -> Result<bool, WpfError> {
        self.0.save()
    }
}

/// `config.json` del WPF. Los ajustes que Next no usa se conservan.
#[derive(Debug, Clone)]
pub struct WpfConfig(pub WpfFile);

impl WpfConfig {
    pub fn open(data_dir: &Path) -> Result<Self, WpfError> {
        WpfFile::open(&data_dir.join(CONFIG_FILE), Value::Object(Map::new())).map(Self)
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.0.value.get(key).and_then(Value::as_str)
    }

    /// Pone un valor. Si la clave no existía, se añade al final.
    pub fn set(&mut self, key: &str, value: Value) {
        if let Some(m) = self.0.value.as_object_mut() {
            m.insert(key.to_owned(), value);
        }
    }

    pub fn save(&mut self) -> Result<bool, WpfError> {
        self.0.save()
    }
}

/// Recalcula `TiempoJugadoFormateado` y `DetallesVisuales` igual que `Perfil.cs`, solo si el
/// perfil ya los tenía (un archivo sin ellos se deja sin ellos). El WPF los ignora al leer.
fn refresh_computed(p: &mut Map<String, Value>) {
    if p.contains_key("TiempoJugadoFormateado") {
        let secs = p
            .get("SegundosJugados")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        p.insert(
            "TiempoJugadoFormateado".into(),
            Value::String(played_text(secs)),
        );
    }
    if let Some(old) = p.get("DetallesVisuales").and_then(Value::as_str) {
        // `{gb:0.#}` usa la cultura del sistema del WPF: se respeta el separador que ya había.
        let comma = old.contains(',');
        let ram = p.get("MemoriaRam").and_then(Value::as_i64).unwrap_or(0);
        let loader = p.get("TipoLoader").and_then(Value::as_str).unwrap_or("");
        let exact = p
            .get("VersionLoaderExacta")
            .and_then(Value::as_str)
            .unwrap_or("");
        let text = if exact.is_empty() {
            loader.to_owned()
        } else {
            format!("{loader} {exact}")
        };
        let details = format!(
            "{text}  \u{2022}  {} GB RAM",
            gb_text(ram as f64 / 1024.0, comma)
        );
        p.insert("DetallesVisuales".into(), Value::String(details));
    }
}

/// `TiempoJugadoFormateado` de `Perfil.cs`.
pub fn played_text(seconds: i64) -> String {
    if seconds <= 0 {
        return "0h 0m".into();
    }
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    if hours < 1 {
        format!("{minutes}m ")
    } else {
        format!("{hours}h {minutes}m")
    }
}

/// `{gb:0.#}`: un decimal como mucho, sin ceros finales, redondeo al más cercano.
fn gb_text(gb: f64, comma: bool) -> String {
    let tenths = (gb * 10.0).round() as i64;
    let s = if tenths % 10 == 0 {
        format!("{}", tenths / 10)
    } else {
        format!("{}.{}", tenths / 10, (tenths % 10).abs())
    };
    if comma {
        s.replace('.', ",")
    } else {
        s
    }
}
