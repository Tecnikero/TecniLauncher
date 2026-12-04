//! `Data/perfiles.json`: lista de `Perfil` serializada por `System.Text.Json` (nombres en PascalCase).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use kero_core::{Loader, ProfileDraft, ProfileIcon, BUILTIN_ICON_COUNT};
use serde::Deserialize;
use serde_json::Value;

use crate::read::{read_json, ReadOutcome};
use crate::{check_game_dir, ImportedProfile, SkipReason, Skipped, Warning};

/// Límite razonable de RAM en MB (1 TiB). Por encima, el valor se considera dañado.
const MAX_MEMORY_MB: i64 = 1024 * 1024;

/// Campos de `Perfil.cs` (1.6.3). Los calculados (`TiempoJugadoFormateado`, `DetallesVisuales`)
/// y cualquier campo desconocido se ignoran.
#[derive(Deserialize)]
struct LegacyPerfil {
    #[serde(rename = "Version")]
    version: Option<String>,
    #[serde(rename = "TipoLoader")]
    tipo_loader: Option<String>,
    #[serde(rename = "RutaCarpeta")]
    ruta_carpeta: Option<String>,
    #[serde(rename = "SegundosJugados")]
    segundos_jugados: Option<i64>,
    #[serde(rename = "ModoRendimientoActivado")]
    modo_rendimiento: Option<bool>,
    #[serde(rename = "MemoriaRam")]
    memoria_ram: Option<i64>,
    #[serde(rename = "VersionLoaderExacta")]
    version_loader_exacta: Option<String>,
    #[serde(rename = "IconoPath")]
    icono_path: Option<String>,
}

pub(crate) fn read_profiles(
    root: &Path,
    data: &Path,
    warnings: &mut Vec<Warning>,
    skipped: &mut Vec<Skipped>,
) -> Vec<ImportedProfile> {
    let main = data.join("perfiles.json");
    let list = match parse_list(&main) {
        Ok(Some(list)) => list,
        Ok(None) => {
            warnings.push(Warning::ProfilesFileMissing);
            return Vec::new();
        }
        Err(reason) => match parse_list(&data.join("perfiles.json.bak")) {
            Ok(Some(list)) => {
                warnings.push(Warning::ProfilesReadFromBackup { reason });
                list
            }
            _ => {
                warnings.push(Warning::ProfilesFileUnreadable { reason });
                return Vec::new();
            }
        },
    };

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (index, entry) in list.into_iter().enumerate() {
        let Value::Object(obj) = &entry else {
            skipped.push(Skipped {
                index,
                name: None,
                reason: SkipReason::NotAnObject,
            });
            continue;
        };

        let name = match obj.get("Nombre").and_then(Value::as_str) {
            Some(n) if !n.trim().is_empty() => n.to_owned(),
            other => {
                let name = other.map(str::to_owned);
                skipped.push(Skipped {
                    index,
                    name,
                    reason: SkipReason::MissingName,
                });
                continue;
            }
        };

        // El WPF usa el nombre como clave y como carpeta: un duplicado no es recuperable con seguridad.
        if seen.contains(&name) {
            skipped.push(Skipped {
                index,
                name: Some(name),
                reason: SkipReason::DuplicateName,
            });
            continue;
        }

        let perfil: LegacyPerfil = match serde_json::from_value(entry.clone()) {
            Ok(p) => p,
            Err(e) => {
                skipped.push(Skipped {
                    index,
                    name: Some(name),
                    reason: SkipReason::InvalidFields {
                        detail: e.to_string(),
                    },
                });
                continue;
            }
        };

        seen.insert(name.clone());
        out.push(convert(root, name, perfil, warnings));
    }
    out
}

/// `Ok(None)` = no existe. `Err` = existe pero no se puede usar.
fn parse_list(path: &Path) -> Result<Option<Vec<Value>>, String> {
    match read_json(path) {
        ReadOutcome::Missing => Ok(None),
        ReadOutcome::Unreadable(reason) => Err(reason),
        ReadOutcome::Json(Value::Array(list)) => Ok(Some(list)),
        ReadOutcome::Json(_) => Err("no contiene una lista de perfiles".to_owned()),
    }
}

fn convert(
    root: &Path,
    name: String,
    p: LegacyPerfil,
    warnings: &mut Vec<Warning>,
) -> ImportedProfile {
    let minecraft_version = p.version.map(|v| v.trim().to_owned()).unwrap_or_default();
    if minecraft_version.is_empty() {
        warnings.push(Warning::MissingVersion {
            profile: name.clone(),
        });
    }

    let loader = Loader::from_legacy_name(p.tipo_loader.as_deref().unwrap_or(""));
    if let Loader::Unknown(value) = &loader {
        warnings.push(Warning::UnknownLoader {
            profile: name.clone(),
            value: value.clone(),
        });
    }

    let loader_version = p
        .version_loader_exacta
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty());

    let memory_mb = match p.memoria_ram {
        Some(mb) if (1..=MAX_MEMORY_MB).contains(&mb) => Some(mb as u32),
        Some(mb) => {
            warnings.push(Warning::InvalidMemory {
                profile: name.clone(),
                value: mb,
            });
            None
        }
        None => None,
    };

    let seconds_played = match p.segundos_jugados {
        Some(s) if s < 0 => {
            warnings.push(Warning::NegativePlayTime {
                profile: name.clone(),
                value: s,
            });
            0
        }
        Some(s) => s as u64,
        None => 0,
    };

    let icon = parse_icon(p.icono_path.as_deref());
    if let (ProfileIcon::Default, Some(raw)) = (&icon, p.icono_path.as_deref()) {
        if !raw.trim().is_empty() {
            warnings.push(Warning::UnknownIcon {
                profile: name.clone(),
                value: raw.to_owned(),
            });
        }
    }

    let game_dir = match p.ruta_carpeta.filter(|r| !r.trim().is_empty()) {
        Some(r) => PathBuf::from(r),
        None => {
            // Lo mismo que hacía el constructor de Perfil en el WPF.
            let assumed = root.join("Instances").join(&name);
            warnings.push(Warning::GameDirMissingFromFile {
                profile: name.clone(),
                assumed: assumed.clone(),
            });
            assumed
        }
    };
    let game_dir_check = check_game_dir(&game_dir);
    if !game_dir_check.is_usable() {
        warnings.push(Warning::GameDirNotUsable {
            profile: name.clone(),
            path: game_dir.clone(),
            check: game_dir_check,
        });
    }

    ImportedProfile {
        legacy_key: name.clone(),
        draft: ProfileDraft {
            name,
            minecraft_version,
            loader,
            loader_version,
            game_dir,
            memory_mb,
            performance_mode: p.modo_rendimiento.unwrap_or(false),
            seconds_played,
            icon,
        },
        game_dir_check,
    }
}

/// `/Resources/Icons/iconN.png` → incluido; `http(s)://…` → remoto; vacío o desconocido → por defecto.
fn parse_icon(raw: Option<&str>) -> ProfileIcon {
    let Some(raw) = raw.map(str::trim).filter(|r| !r.is_empty()) else {
        return ProfileIcon::Default;
    };

    if let Some(n) = raw
        .strip_prefix("/Resources/Icons/icon")
        .and_then(|rest| rest.strip_suffix(".png"))
        .and_then(|n| n.parse::<u8>().ok())
    {
        if (1..=BUILTIN_ICON_COUNT).contains(&n) {
            return ProfileIcon::Builtin(n);
        }
        return ProfileIcon::Default;
    }

    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return ProfileIcon::Url(raw.to_owned());
    }
    ProfileIcon::Default
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons() {
        assert_eq!(
            parse_icon(Some("/Resources/Icons/icon1.png")),
            ProfileIcon::Builtin(1)
        );
        assert_eq!(
            parse_icon(Some("/Resources/Icons/icon10.png")),
            ProfileIcon::Builtin(10)
        );
        assert_eq!(
            parse_icon(Some("/Resources/Icons/icon0.png")),
            ProfileIcon::Default
        );
        assert_eq!(
            parse_icon(Some("/Resources/Icons/icon11.png")),
            ProfileIcon::Default
        );
        assert_eq!(
            parse_icon(Some("/Resources/Icons/iconX.png")),
            ProfileIcon::Default
        );
        assert_eq!(
            parse_icon(Some("https://cdn.modrinth.com/a.png")),
            ProfileIcon::Url("https://cdn.modrinth.com/a.png".to_owned())
        );
        assert_eq!(parse_icon(Some(r"C:\icono.png")), ProfileIcon::Default);
        assert_eq!(parse_icon(Some("")), ProfileIcon::Default);
        assert_eq!(parse_icon(None), ProfileIcon::Default);
    }
}
