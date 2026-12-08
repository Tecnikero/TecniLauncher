//! Los datos del WPF como almacén de Next (D3 revisada): `Data/perfiles.json` y `Data/config.json`
//! de `.TecniLauncher` se cargan en el mismo modelo en memoria que usan perfiles, Jugar y la vista
//! ([`StoreFile`]) y, al guardar, **solo los cambios** se aplican sobre los JSON del WPF.
//!
//! - ID de cada perfil = su `Nombre` (la clave del WPF). Renombrar cambia el ID.
//! - `revision` = huella de los bytes de los dos archivos: si otro proceso los cambió, la huella
//!   ya no coincide y no se guarda encima ([`StoreError::Changed`]).
//! - Último jugado = `UltimoPerfil`; nombre offline = `UltimoNombreOffline`; tiempo de juego =
//!   `SegundosJugados`.
//! - Perfil nuevo: se añade al final con los campos y el orden del WPF y su carpeta
//!   `Instances/<Nombre>` (se crea, como hace el WPF).
//! - Renombrar: como el WPF, la carpeta `…/<Nombre>` pasa a `…/<nombre nuevo>`. Si ya existe una
//!   carpeta con el nombre nuevo, no se mezcla: error y no se guarda nada.
//! - Perfiles del archivo que Next no entiende (omitidos al leer) y campos desconocidos se
//!   conservan tal cual. Next no borra perfiles.

use std::path::{Path, PathBuf};

use kero_storage::{
    LastPlayed, StoreError, StoreFile, StoredIcon, StoredLoader, StoredProfile, StoredSettings,
    SCHEMA_VERSION,
};
use serde_json::{json, Map, Value};

use crate::read_legacy;
use crate::wpf::{WpfConfig, WpfError, WpfProfiles};

/// Carpeta de datos dentro de `.TecniLauncher`.
pub const DATA_DIR: &str = "Data";
/// Carpeta de las instancias dentro de `.TecniLauncher`.
pub const INSTANCES_DIR: &str = "Instances";
/// Raíz de Minecraft compartida dentro de `.TecniLauncher`.
pub const GLOBAL_DIR: &str = "Global";
/// Memoria que se escribe cuando el perfil usa «la del launcher» (el WPF siempre guarda un valor).
pub const DEFAULT_MEMORY_MB: u32 = 4096;

/// Los datos del WPF cargados.
#[derive(Debug, Clone)]
pub struct WpfStore {
    root: PathBuf,
    pub state: StoreFile,
    profiles: WpfProfiles,
    config: WpfConfig,
}

impl WpfStore {
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn data_dir(&self) -> PathBuf {
        self.root.join(DATA_DIR)
    }
    /// `true` si existe al menos uno de los dos archivos.
    pub fn has_data(&self) -> bool {
        self.profiles.0.path().exists() || self.config.0.path().exists()
    }
}

fn wpf_error(e: WpfError) -> StoreError {
    match e {
        WpfError::Damaged { path, message } => StoreError::Corrupt {
            path: path.clone(),
            reason: message,
            backups: [".bak"]
                .iter()
                .map(|s| {
                    let mut p = path.as_os_str().to_owned();
                    p.push(s);
                    PathBuf::from(p)
                })
                .filter(|p| p.exists())
                .collect(),
        },
        WpfError::Io { path, message } => StoreError::Io {
            path,
            source: std::io::Error::other(message),
        },
    }
}

/// Mayor entero que JavaScript representa sin perder precisión (2^53 - 1).
pub const MAX_REVISION: u64 = (1 << 53) - 1;

/// FNV-1a de 64 bits recortado a 53 bits: barata y estable; solo sirve para detectar cambios.
/// Se recorta porque la interfaz la devuelve como número de JavaScript: con 64 bits se redondea
/// y nunca coincidiría.
pub fn fingerprint(parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for b in part.iter().chain(&[0xff]) {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h & MAX_REVISION
}

/// Carga `root` (la carpeta `.TecniLauncher`). Si `Data/` o los archivos no existen, el almacén
/// está vacío (se crean al guardar).
pub fn load_wpf(root: &Path) -> Result<WpfStore, StoreError> {
    let data = root.join(DATA_DIR);
    let profiles = WpfProfiles::open(&data).map_err(wpf_error)?;
    let config = WpfConfig::open(&data).map_err(wpf_error)?;
    let revision = fingerprint(&[
        &std::fs::read(profiles.0.path()).unwrap_or_default(),
        &std::fs::read(config.0.path()).unwrap_or_default(),
    ]);

    let mut state = StoreFile::empty();
    state.schema_version = SCHEMA_VERSION;
    state.revision = revision;
    if data.is_dir() {
        // La conversión campo a campo es la misma que usaba la importación.
        let preview = read_legacy(root).map_err(|e| StoreError::Io {
            path: data.clone(),
            source: std::io::Error::other(e.to_string()),
        })?;
        for p in &preview.profiles {
            if let Some(mut s) = StoredProfile::from_draft(p.legacy_key.clone(), &p.draft, None) {
                s.game_dir.external = false;
                state.profiles.push(s);
            }
        }
        // Sin config.json no hay ajustes (igual que antes de crear Data/).
        state.settings = preview
            .settings
            .as_ref()
            .filter(|_| config.0.path().exists())
            .map(|s| StoredSettings::from_settings(s, None));
        state.last_played = preview.last_profile.map(|profile_id| LastPlayed {
            profile_id,
            at_unix: 0,
        });
    }
    Ok(WpfStore {
        root: root.to_path_buf(),
        state,
        profiles,
        config,
    })
}

fn loader_text(l: &StoredLoader) -> String {
    match l {
        StoredLoader::Vanilla => "Vanilla".into(),
        StoredLoader::Fabric => "Fabric".into(),
        StoredLoader::Forge => "Forge".into(),
        StoredLoader::NeoForge => "NeoForge".into(),
        StoredLoader::Quilt => "Quilt".into(),
        // Un loader que Next no conoce se escribe tal como estaba.
        StoredLoader::Unknown(raw) => raw.clone(),
    }
}

fn icon_text(i: &StoredIcon) -> String {
    match i {
        StoredIcon::Builtin(n) => format!("/Resources/Icons/icon{n}.png"),
        StoredIcon::Url(u) => u.clone(),
        StoredIcon::Default => "/Resources/Icons/icon1.png".into(),
    }
}

/// Escribe en `m` los campos de `p` que difieren de `old` (todos si `old` es `None`).
fn apply_profile(m: &mut Map<String, Value>, p: &StoredProfile, old: Option<&StoredProfile>) {
    let changed = |f: &dyn Fn(&StoredProfile) -> Value| old.map_or(true, |o| f(o) != f(p));
    let fields: [(&str, &dyn Fn(&StoredProfile) -> Value); 8] = [
        ("Nombre", &|x| json!(x.name)),
        ("Version", &|x| json!(x.minecraft_version)),
        ("TipoLoader", &|x| json!(loader_text(&x.loader))),
        ("SegundosJugados", &|x| json!(x.seconds_played)),
        ("ModoRendimientoActivado", &|x| json!(x.performance_mode)),
        ("MemoriaRam", &|x| {
            json!(x.memory_mb.unwrap_or(DEFAULT_MEMORY_MB))
        }),
        ("VersionLoaderExacta", &|x| {
            json!(x.loader_version.clone().unwrap_or_default())
        }),
        ("IconoPath", &|x| json!(icon_text(&x.icon))),
    ];
    for (key, f) in fields {
        if changed(f) {
            m.insert(key.to_owned(), f(p));
        }
    }
}

/// Perfil nuevo con los campos en el orden que escribe el WPF.
fn new_profile(p: &StoredProfile, game_dir: &str) -> Map<String, Value> {
    let mut m = Map::new();
    for key in [
        "Nombre",
        "Version",
        "TipoLoader",
        "RutaCarpeta",
        "SegundosJugados",
        "ModoRendimientoActivado",
        "MemoriaRam",
        "VersionLoaderExacta",
        "IconoPath",
        "TiempoJugadoFormateado",
        "DetallesVisuales",
    ] {
        m.insert(key.to_owned(), Value::String(String::new()));
    }
    m.insert("RutaCarpeta".into(), json!(game_dir));
    apply_profile(&mut m, p, None);
    m
}

/// Escribe en `config.json` solo los ajustes que cambiaron, con las claves y valores del WPF.
/// Sin ajustes previos se escriben todos.
fn write_settings(config: &mut WpfConfig, old: Option<&StoredSettings>, s: &StoredSettings) {
    macro_rules! put {
        ($field:ident, $key:literal, $value:expr) => {
            if old.map_or(true, |o| o.$field != s.$field) {
                config.set($key, $value);
            }
        };
    }
    put!(offline_name, "UltimoNombreOffline", json!(s.offline_name));
    put!(show_snapshots, "MostrarSnapshots", json!(s.show_snapshots));
    put!(game_width, "JuegoAncho", json!(s.game_width));
    put!(game_height, "JuegoAlto", json!(s.game_height));
    put!(fullscreen, "PantallaCompleta", json!(s.fullscreen));
    put!(language, "IdiomaActual", json!(s.language));
    put!(discord_rpc, "DiscordRpcActivado", json!(s.discord_rpc));
    put!(
        preferred_source,
        "FuentePreferida",
        json!(if s.preferred_source == "curseforge" {
            "CurseForge"
        } else {
            "Modrinth"
        })
    );
    put!(
        debug_console,
        "ConsolaDepuracionActiva",
        json!(s.debug_console)
    );
    put!(
        prefer_latest_version,
        "PreferirUltimaVersion",
        json!(s.prefer_latest_version)
    );
}

/// Carpeta de un perfil nuevo: `<root>/Instances/<Nombre>`.
pub fn instance_dir(root: &Path, name: &str) -> PathBuf {
    root.join(INSTANCES_DIR).join(name)
}

/// Guarda `next` sobre los archivos del WPF de `base`. `base` debe haberse cargado con el bloqueo
/// ya tomado. Devuelve la nueva revisión. Si nada cambió, no escribe y devuelve la misma.
pub fn commit_wpf(base: &WpfStore, next: &StoreFile) -> Result<u64, StoreError> {
    let mut profiles = base.profiles.clone();
    let mut config = base.config.clone();
    let mut moves: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut created: Vec<PathBuf> = Vec::new();

    // Perfiles borrados (solo su entrada; la carpeta la decide quien borra).
    for old in &base.state.profiles {
        if !next.profiles.iter().any(|p| p.id == old.id) {
            profiles.remove(&old.name);
        }
    }

    for p in &next.profiles {
        match base.state.profiles.iter().find(|o| o.id == p.id) {
            Some(old) if old == p => {}
            Some(old) => {
                if old.name != p.name {
                    let from = PathBuf::from(&old.game_dir.path);
                    let parent = from.parent().map(Path::to_path_buf);
                    // Como el WPF: la carpeta se llama como el perfil y se renombra con él.
                    if let (Some(parent), true) = (
                        parent,
                        from.file_name().and_then(|n| n.to_str()) == Some(old.name.as_str()),
                    ) {
                        let to = parent.join(&p.name);
                        if to.exists() && from.exists() {
                            return Err(StoreError::ForbiddenDestination {
                                path: to,
                                reason: "ya hay una carpeta con ese nombre; no se mezclan".into(),
                            });
                        }
                        moves.push((from, to));
                    }
                }
                let moved = moves.last().filter(|_| old.name != p.name).cloned();
                profiles.update(&old.name, |m| {
                    apply_profile(m, p, Some(old));
                    if let Some((_, to)) = &moved {
                        m.insert("RutaCarpeta".into(), json!(to.to_string_lossy()));
                    }
                });
            }
            None => {
                let dir = instance_dir(&base.root, &p.name);
                let text = dir
                    .to_str()
                    .ok_or_else(|| StoreError::ForbiddenDestination {
                        path: dir.clone(),
                        reason: "la ruta no es texto válido".into(),
                    })?;
                if !profiles.push(new_profile(p, text)) {
                    return Err(StoreError::Changed);
                }
                created.push(dir);
            }
        }
    }

    let name_of = |id: &str| {
        next.profiles
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.clone())
    };
    let old_last = base
        .state
        .last_played
        .as_ref()
        .map(|l| l.profile_id.as_str());
    let new_last = next.last_played.as_ref().map(|l| l.profile_id.as_str());
    if new_last != old_last {
        if let Some(name) = new_last.and_then(name_of) {
            config.set("UltimoPerfil", json!(name));
        }
    } else if let Some(id) = old_last {
        // Si se renombró el último jugado, se sigue apuntando a él.
        if let Some(name) = name_of(id).filter(|n| n != id) {
            config.set("UltimoPerfil", json!(name));
        }
    }
    if let Some(s) = &next.settings {
        write_settings(&mut config, base.state.settings.as_ref(), s);
    }

    // Carpetas primero (si fallan, no se escribe nada); después los archivos.
    for (from, to) in &moves {
        if from.exists() {
            std::fs::rename(from, to).map_err(|e| StoreError::Io {
                path: from.clone(),
                source: e,
            })?;
        }
    }
    for dir in &created {
        std::fs::create_dir_all(dir).map_err(|e| StoreError::Io {
            path: dir.clone(),
            source: e,
        })?;
    }
    let data = base.data_dir();
    if profiles.0.changed() || config.0.changed() {
        std::fs::create_dir_all(&data).map_err(|e| StoreError::Io {
            path: data.clone(),
            source: e,
        })?;
    }
    profiles.save().map_err(wpf_error)?;
    config.save().map_err(wpf_error)?;
    Ok(load_wpf(&base.root)?.state.revision)
}

#[cfg(test)]
mod revision_tests {
    use super::*;

    #[test]
    fn revision_fits_in_a_javascript_number() {
        for data in [&b""[..], b"a", b"perfiles", &[0xffu8; 300][..]] {
            assert!(fingerprint(&[data, data]) <= MAX_REVISION);
        }
    }
}
