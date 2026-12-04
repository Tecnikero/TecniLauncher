#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    EsEs,
    EnUs,
    PtBr,
}

impl Language {
    pub fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "es-ES" => Some(Self::EsEs),
            "en-US" => Some(Self::EnUs),
            "pt-BR" => Some(Self::PtBr),
            _ => None,
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Self::EsEs => "es-ES",
            Self::EnUs => "en-US",
            Self::PtBr => "pt-BR",
        }
    }
}

/// Qué fuente se usa al instalar si un mod está en las dos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentSource {
    Modrinth,
    CurseForge,
}

/// Ajustes generales. Los valores por defecto son los del launcher WPF 1.6.3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub offline_name: String,
    pub show_snapshots: bool,
    pub game_width: u32,
    pub game_height: u32,
    pub fullscreen: bool,
    pub language: Language,
    pub discord_rpc: bool,
    pub preferred_source: ContentSource,
    pub debug_console: bool,
    /// Versión cuyas novedades ya vio el usuario.
    pub last_news_seen: String,
    pub prefer_latest_version: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            offline_name: "Player".to_owned(),
            show_snapshots: false,
            game_width: 854,
            game_height: 480,
            fullscreen: false,
            language: Language::EnUs,
            discord_rpc: true,
            preferred_source: ContentSource::Modrinth,
            debug_console: false,
            last_news_seen: String::new(),
            prefer_latest_version: false,
        }
    }
}
