//! `Data/config.json`: objeto escrito por `Core.GuardarConfiguracion` del WPF.
//!
//! El WPF abandonaba toda la configuración si un campo tenía un tipo inesperado.
//! Aquí se ignora solo ese campo, con un aviso, y se conserva el resto.
//! `EsTecniStudio` no se importa: en Next no hay sesión que lo respalde (§5.3).

use kero_core::{ContentSource, Language, Settings};
use serde_json::{Map, Value};
use std::path::Path;

use crate::read::{read_json, ReadOutcome};
use crate::Warning;

/// Devuelve los ajustes y el nombre del último perfil (`UltimoPerfil`), si lo hay.
pub(crate) fn read_config(
    data: &Path,
    warnings: &mut Vec<Warning>,
) -> Option<(Settings, Option<String>)> {
    let obj = match read_json(&data.join("config.json")) {
        ReadOutcome::Missing => {
            warnings.push(Warning::ConfigFileMissing);
            return None;
        }
        ReadOutcome::Unreadable(reason) => {
            warnings.push(Warning::ConfigFileUnreadable { reason });
            return None;
        }
        ReadOutcome::Json(Value::Object(obj)) => obj,
        ReadOutcome::Json(_) => {
            warnings.push(Warning::ConfigFileUnreadable {
                reason: "no es un objeto JSON".to_owned(),
            });
            return None;
        }
    };

    let mut f = Fields {
        obj: &obj,
        warnings,
    };
    let mut s = Settings::default();

    if let Some(v) = f.string("UltimoNombreOffline") {
        if v.trim().is_empty() {
            f.ignored("UltimoNombreOffline", "está vacío");
        } else {
            s.offline_name = v;
        }
    }
    if let Some(v) = f.boolean("MostrarSnapshots") {
        s.show_snapshots = v;
    }
    if let Some(v) = f.dimension("JuegoAncho") {
        s.game_width = v;
    }
    if let Some(v) = f.dimension("JuegoAlto") {
        s.game_height = v;
    }
    if let Some(v) = f.boolean("PantallaCompleta") {
        s.fullscreen = v;
    }
    if let Some(v) = f.string("IdiomaActual") {
        match Language::from_tag(&v) {
            Some(lang) => s.language = lang,
            None => f.warnings.push(Warning::UnknownLanguage { value: v }),
        }
    }
    if let Some(v) = f.boolean("DiscordRpcActivado") {
        s.discord_rpc = v;
    }
    if let Some(v) = f.string("FuentePreferida") {
        // Igual que el WPF: solo "CurseForge" exacto elige CurseForge.
        s.preferred_source = if v == "CurseForge" {
            ContentSource::CurseForge
        } else {
            ContentSource::Modrinth
        };
    }
    if let Some(v) = f.boolean("ConsolaDepuracionActiva") {
        s.debug_console = v;
    }
    if let Some(v) = f.string("UltimasNovedadesVistas") {
        s.last_news_seen = v;
    }
    if let Some(v) = f.boolean("PreferirUltimaVersion") {
        s.prefer_latest_version = v;
    }
    let last_profile = f.string("UltimoPerfil").filter(|v| !v.is_empty());

    Some((s, last_profile))
}

struct Fields<'a> {
    obj: &'a Map<String, Value>,
    warnings: &'a mut Vec<Warning>,
}

impl Fields<'_> {
    /// Campo ausente o `null` → `None` sin aviso (el WPF también lo tolera en las cadenas).
    fn get(&self, key: &str) -> Option<&Value> {
        self.obj.get(key).filter(|v| !v.is_null())
    }

    fn ignored(&mut self, key: &str, reason: &str) {
        self.warnings.push(Warning::ConfigFieldIgnored {
            field: key.to_owned(),
            reason: reason.to_owned(),
        });
    }

    fn string(&mut self, key: &str) -> Option<String> {
        match self.get(key)? {
            Value::String(s) => Some(s.clone()),
            _ => {
                self.ignored(key, "se esperaba texto");
                None
            }
        }
    }

    fn boolean(&mut self, key: &str) -> Option<bool> {
        match self.get(key)? {
            Value::Bool(b) => Some(*b),
            _ => {
                self.ignored(key, "se esperaba verdadero/falso");
                None
            }
        }
    }

    /// Ancho/alto de ventana: entero entre 1 y 16384.
    fn dimension(&mut self, key: &str) -> Option<u32> {
        match self.get(key)?.as_i64() {
            Some(n) if (1..=16384).contains(&n) => Some(n as u32),
            _ => {
                self.ignored(key, "se esperaba un entero entre 1 y 16384");
                None
            }
        }
    }
}
