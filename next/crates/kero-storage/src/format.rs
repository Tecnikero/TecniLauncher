//! Formato de `state.json`, esquema 2.
//!
//! Esquema 2 = esquema 1 + `last_played` (último perfil que consiguió arrancar Minecraft). Un
//! archivo del esquema 1 se lee igual (sin último jugado) y se guarda como esquema 2 en la
//! siguiente escritura. Una versión de Next que solo entiende el 1 se niega a tocar un archivo 2.
//!
//! Reglas:
//! - `schema_version` es obligatorio. Un valor mayor que [`SCHEMA_VERSION`] no se toca.
//! - Campos desconocidos en el esquema 1 se rechazan (`deny_unknown_fields`): un archivo así
//!   está dañado o es de otra versión, y es mejor no adivinar.
//! - Las rutas de juego se guardan como texto y siempre como **externas**: Next no escribe dentro.

use std::path::PathBuf;

use kero_core::{ContentSource, Language, Loader, ProfileDraft, ProfileIcon, Settings};
use serde::{Deserialize, Serialize};

/// Versión de esquema que escribe y entiende esta versión de Next.
pub const SCHEMA_VERSION: u32 = 2;
/// Esquema más antiguo que se sigue leyendo (y se actualiza al guardar).
pub const OLDEST_READABLE_SCHEMA: u32 = 1;

/// Valor de `origin.kind` para perfiles importados del launcher WPF.
pub const ORIGIN_LEGACY_WPF: &str = "legacy-wpf";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoreFile {
    pub schema_version: u32,
    /// Aumenta en 1 con cada guardado confirmado.
    pub revision: u64,
    pub profiles: Vec<StoredProfile>,
    pub settings: Option<StoredSettings>,
    /// Historial de importaciones aplicadas.
    pub imports: Vec<ImportRecord>,
    /// Último perfil con el que Minecraft **arrancó** (no el último seleccionado ni un intento
    /// fallido). Esquema 2; ausente en el 1.
    #[serde(default)]
    pub last_played: Option<LastPlayed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LastPlayed {
    pub profile_id: String,
    /// Segundos desde 1970 (UTC) en que se confirmó el arranque.
    pub at_unix: u64,
}

impl StoreFile {
    /// Estado vacío (destino sin `state.json`).
    pub fn empty() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            revision: 0,
            profiles: Vec::new(),
            settings: None,
            imports: Vec::new(),
            last_played: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredProfile {
    /// ID estable (UUID). Nunca se deriva del nombre visible.
    pub id: String,
    pub name: String,
    pub minecraft_version: String,
    pub loader: StoredLoader,
    pub loader_version: Option<String>,
    pub game_dir: StoredGameDir,
    pub memory_mb: Option<u32>,
    pub performance_mode: bool,
    pub seconds_played: u64,
    pub icon: StoredIcon,
    /// De dónde vino el perfil. `None` = creado en Next.
    pub origin: Option<ProfileOrigin>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoredLoader {
    Vanilla,
    Fabric,
    Forge,
    #[serde(rename = "neoforge")]
    NeoForge,
    Quilt,
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoredIcon {
    Builtin(u8),
    /// URL guardada como dato. Next no la descarga al importar.
    Url(String),
    Default,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredGameDir {
    /// Ruta tal como venía del origen.
    pub path: String,
    /// `true`: carpeta ajena (p. ej. la del launcher WPF); Next no escribe en ella.
    /// `false`: carpeta propia de Next (`<datos>/instances/<id>`, perfiles creados en Next), que
    /// se creará al instalar el juego. Hoy Next no escribe en ninguna de las dos.
    pub external: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileOrigin {
    /// [`ORIGIN_LEGACY_WPF`].
    pub kind: String,
    /// Identidad del origen (ruta canónica de la carpeta antigua).
    pub source_id: String,
    /// Clave del perfil en el origen (nombre en el WPF).
    pub legacy_key: String,
    /// Revisión del almacén en la que se importó.
    pub imported_at_revision: u64,
    /// Huella de los valores importados: permite saber si el origen cambió después.
    pub imported_values_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredSettings {
    pub offline_name: String,
    pub show_snapshots: bool,
    pub game_width: u32,
    pub game_height: u32,
    pub fullscreen: bool,
    /// `es-ES`, `en-US` o `pt-BR`.
    pub language: String,
    pub discord_rpc: bool,
    /// `modrinth` o `curseforge`.
    pub preferred_source: String,
    pub debug_console: bool,
    pub last_news_seen: String,
    pub prefer_latest_version: bool,
    pub origin: Option<SettingsOrigin>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsOrigin {
    pub kind: String,
    pub source_id: String,
    pub imported_at_revision: u64,
    pub imported_values_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportRecord {
    pub revision: u64,
    pub kind: String,
    pub source_id: String,
    pub source_fingerprint: String,
    pub created_profiles: Vec<String>,
    pub settings_applied: bool,
}

// ---------------------------------------------------------------- conversiones

impl From<&Loader> for StoredLoader {
    fn from(l: &Loader) -> Self {
        match l {
            Loader::Vanilla => Self::Vanilla,
            Loader::Fabric => Self::Fabric,
            Loader::Forge => Self::Forge,
            Loader::NeoForge => Self::NeoForge,
            Loader::Quilt => Self::Quilt,
            Loader::Unknown(v) => Self::Unknown(v.clone()),
        }
    }
}

impl From<&ProfileIcon> for StoredIcon {
    fn from(i: &ProfileIcon) -> Self {
        match i {
            ProfileIcon::Builtin(n) => Self::Builtin(*n),
            ProfileIcon::Url(u) => Self::Url(u.clone()),
            ProfileIcon::Default => Self::Default,
        }
    }
}

impl StoredProfile {
    /// Perfil nuevo a partir de un borrador. Devuelve `None` si la ruta no es texto UTF-8 válido.
    pub fn from_draft(id: String, d: &ProfileDraft, origin: Option<ProfileOrigin>) -> Option<Self> {
        Some(Self {
            id,
            name: d.name.clone(),
            minecraft_version: d.minecraft_version.clone(),
            loader: (&d.loader).into(),
            loader_version: d.loader_version.clone(),
            game_dir: StoredGameDir {
                path: d.game_dir.to_str()?.to_owned(),
                external: true,
            },
            memory_mb: d.memory_mb,
            performance_mode: d.performance_mode,
            seconds_played: d.seconds_played,
            icon: (&d.icon).into(),
            origin,
        })
    }

    pub fn game_dir_path(&self) -> PathBuf {
        PathBuf::from(&self.game_dir.path)
    }
}

impl StoredSettings {
    pub fn from_settings(s: &Settings, origin: Option<SettingsOrigin>) -> Self {
        Self {
            offline_name: s.offline_name.clone(),
            show_snapshots: s.show_snapshots,
            game_width: s.game_width,
            game_height: s.game_height,
            fullscreen: s.fullscreen,
            language: s.language.tag().to_owned(),
            discord_rpc: s.discord_rpc,
            preferred_source: match s.preferred_source {
                ContentSource::Modrinth => "modrinth",
                ContentSource::CurseForge => "curseforge",
            }
            .to_owned(),
            debug_console: s.debug_console,
            last_news_seen: s.last_news_seen.clone(),
            prefer_latest_version: s.prefer_latest_version,
            origin,
        }
    }

    /// Ajustes de dominio. `None` si el idioma o la fuente no son válidos.
    pub fn to_settings(&self) -> Option<Settings> {
        Some(Settings {
            offline_name: self.offline_name.clone(),
            show_snapshots: self.show_snapshots,
            game_width: self.game_width,
            game_height: self.game_height,
            fullscreen: self.fullscreen,
            language: Language::from_tag(&self.language)?,
            discord_rpc: self.discord_rpc,
            preferred_source: match self.preferred_source.as_str() {
                "modrinth" => ContentSource::Modrinth,
                "curseforge" => ContentSource::CurseForge,
                _ => return None,
            },
            debug_console: self.debug_console,
            last_news_seen: self.last_news_seen.clone(),
            prefer_latest_version: self.prefer_latest_version,
        })
    }
}
