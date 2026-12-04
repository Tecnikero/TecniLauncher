use std::fmt;
use std::path::PathBuf;

/// Número de iconos incluidos (`icon1` … `icon10` en el launcher WPF).
pub const BUILTIN_ICON_COUNT: u8 = 10;

/// ID estable de un perfil. En el WPF la clave era el nombre; en Next ya no.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProfileId(String);

impl ProfileId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProfileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Loader {
    Vanilla,
    Fabric,
    Forge,
    NeoForge,
    Quilt,
    /// Valor que no se reconoce. Se conserva para no perder el dato; no se puede lanzar.
    Unknown(String),
}

impl Loader {
    /// Nombre tal como lo escribía el launcher WPF (`TipoLoader`). Distingue mayúsculas, igual que el WPF.
    pub fn from_legacy_name(name: &str) -> Self {
        match name {
            "Vanilla" => Self::Vanilla,
            "Fabric" => Self::Fabric,
            "Forge" => Self::Forge,
            "NeoForge" => Self::NeoForge,
            "Quilt" => Self::Quilt,
            other => Self::Unknown(other.to_owned()),
        }
    }

    pub fn is_known(&self) -> bool {
        !matches!(self, Self::Unknown(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileIcon {
    /// Icono incluido, de 1 a [`BUILTIN_ICON_COUNT`].
    Builtin(u8),
    /// Icono remoto (p. ej. el de un modpack de Modrinth o CurseForge).
    Url(String),
    Default,
}

/// Perfil sin ID todavía (p. ej. leído del launcher WPF y pendiente de confirmar la importación).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileDraft {
    pub name: String,
    /// Versión de Minecraft. Vacía si el origen no la tenía.
    pub minecraft_version: String,
    pub loader: Loader,
    /// `None` = la última del loader.
    pub loader_version: Option<String>,
    pub game_dir: PathBuf,
    /// `None` = usar el valor por defecto del launcher.
    pub memory_mb: Option<u32>,
    pub performance_mode: bool,
    pub seconds_played: u64,
    pub icon: ProfileIcon,
}

impl ProfileDraft {
    pub fn into_profile(self, id: ProfileId) -> Profile {
        Profile { id, data: self }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub id: ProfileId,
    pub data: ProfileDraft,
}
