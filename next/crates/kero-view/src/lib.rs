//! Vistas **de solo lectura** para la interfaz de KeroLauncher Next.
//!
//! Este crate es lo único que la app de escritorio usa del núcleo en la Fase 2A:
//! - [`library_view`]: perfiles guardados en una carpeta de datos de Next (`state.json`).
//! - [`legacy_preview_view`]: vista previa de los datos del launcher WPF.
//!
//! Reglas:
//! - No escribe nada: no crea carpetas, bloqueos, copias ni temporales.
//! - Solo lee los archivos esperados: `state.json` (y la lista de `backups/` si está dañado) en
//!   Next; `Data/perfiles.json`, `Data/perfiles.json.bak` y `Data/config.json` en el WPF. De las
//!   carpetas de juego solo consulta si existen (rutas nativas; nunca rutas de red).
//! - No lee sesiones, tokens, contraseñas ni secretos.
//! - Los iconos remotos se devuelven como «remoto» sin la URL: la interfaz no los carga.
//!
//! Los tipos se serializan en camelCase para TypeScript (`apps/desktop/src/lib/types.ts`).

use kero_play::{play_block, saved_offline_name, PlayBlock};
use std::path::{Path, PathBuf};

use kero_core::{ContentSource, Loader, ProfileDraft, ProfileIcon, Settings};
use kero_legacy::{check_game_dir, read_legacy, LegacyError, PathCheck};
use kero_storage::{load, StoreError, StoredIcon, StoredLoader, StoredProfile};
use serde::Serialize;

/// Error que la interfaz puede mostrar. `code` es estable; `message` es texto en español.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewError {
    pub code: ErrorCode,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// La carpeta elegida no existe.
    FolderNotFound,
    /// La ruta existe pero no es una carpeta.
    NotAFolder,
    /// La carpeta no tiene `Data/` (no parece del launcher antiguo).
    LegacyDataMissing,
    /// El launcher antiguo no tiene perfiles ni configuración legibles.
    LegacyNoValidData,
    /// `state.json` dañado. No se modifica.
    StoreCorrupt,
    /// `state.json` de una versión más nueva de Next. No se modifica.
    StoreNewerSchema,
    /// `state.json` es un enlace: no se sigue.
    StoreUnexpectedLink,
    /// Las preferencias de la app (carpeta recordada) no se pueden leer. No se modifican.
    PrefsUnreadable,
    /// Error del sistema (permisos, disco…).
    Io,
}

impl ViewError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// Situación de la carpeta de una partida en este equipo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathStatus {
    /// `usable`, `incompatible` o `pending`.
    pub group: &'static str,
    /// Explicación en español.
    pub label: String,
}

impl PathStatus {
    fn of(check: PathCheck) -> Self {
        let group = match check {
            PathCheck::Exists => "usable",
            PathCheck::Incompatible(_) | PathCheck::Relative => "incompatible",
            PathCheck::Missing | PathCheck::NotChecked => "pending",
        };
        Self {
            group,
            label: check.to_string(),
        }
    }
}

/// Icono para mostrar. Nunca contiene URLs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum IconView {
    /// Icono incluido en la app (1 a 10).
    Builtin {
        index: u8,
    },
    /// Icono remoto: no se carga; la interfaz muestra un marcador.
    Remote,
    Default,
}

// ---------------------------------------------------------------------------------------------
// Biblioteca de Next
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryView {
    /// Carpeta resuelta (absoluta).
    pub folder: String,
    /// `false` si la carpeta no tiene `state.json` todavía.
    pub has_data: bool,
    pub revision: u64,
    /// Perfiles en el orden en que se muestran: el último jugado (si se conoce) va primero y el
    /// resto conserva el orden guardado. Cambiar la selección en la interfaz no altera este orden.
    pub profiles: Vec<LibraryProfile>,
    /// ID del último perfil con el que Minecraft arrancó correctamente.
    ///
    /// El esquema 1 de `state.json` todavía no guarda este dato (Jugar todavía no lo registra), así
    /// que hoy siempre es `None` y la interfaz selecciona el primer perfil. Cuando exista, solo se
    /// actualizará al arrancar Minecraft correctamente, nunca al seleccionar un perfil.
    pub last_played_id: Option<String>,
    /// Nombre offline guardado en los ajustes de Next, para proponerlo al jugar.
    pub offline_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryProfile {
    pub id: String,
    pub name: String,
    pub minecraft_version: String,
    pub loader: String,
    pub loader_version: Option<String>,
    pub game_dir: String,
    pub game_dir_status: PathStatus,
    pub memory_mb: Option<u32>,
    /// Tiempo jugado guardado (importado del WPF o registrado por Next).
    pub seconds_played: u64,
    pub icon: IconView,
    /// Importado del launcher WPF.
    pub imported: bool,
    /// `None` si se puede jugar desde Next; si no, el motivo (ver `kero_play::play_block`).
    pub play_block: Option<PlayBlock>,
}

/// Lee los perfiles de una carpeta de datos de Next. **No escribe nada.**
pub fn library_view(folder: &Path) -> Result<LibraryView, ViewError> {
    let folder = existing_folder(folder)?;
    let loaded = load(&folder).map_err(store_error)?;
    let mut profiles: Vec<LibraryProfile> = loaded
        .state
        .profiles
        .iter()
        .map(|p| library_profile(&folder, p))
        .collect();
    // El esquema 1 no guarda el último perfil jugado (ver `LibraryView::last_played_id`).
    let last_played_id: Option<String> = None;
    let last_played_id = last_played_first(&mut profiles, last_played_id.as_deref());
    Ok(LibraryView {
        folder: folder.display().to_string(),
        has_data: loaded.existed,
        revision: loaded.state.revision,
        profiles,
        last_played_id,
        offline_name: saved_offline_name(&loaded.state),
    })
}

/// Pone primero el perfil `last` y deja el resto en su orden. Devuelve `last` solo si existe en
/// la lista (un ID de un perfil borrado se ignora).
pub fn last_played_first(profiles: &mut Vec<LibraryProfile>, last: Option<&str>) -> Option<String> {
    let last = last?;
    let pos = profiles.iter().position(|p| p.id == last)?;
    let p = profiles.remove(pos);
    profiles.insert(0, p);
    Some(last.to_owned())
}

fn library_profile(folder: &Path, p: &StoredProfile) -> LibraryProfile {
    LibraryProfile {
        id: p.id.clone(),
        name: p.name.clone(),
        minecraft_version: p.minecraft_version.clone(),
        loader: stored_loader_label(&p.loader),
        loader_version: p.loader_version.clone(),
        game_dir: p.game_dir.path.clone(),
        game_dir_status: game_dir_status(p),
        memory_mb: p.memory_mb,
        seconds_played: p.seconds_played,
        icon: match &p.icon {
            StoredIcon::Builtin(n) => IconView::Builtin { index: *n },
            StoredIcon::Url(_) => IconView::Remote,
            StoredIcon::Default => IconView::Default,
        },
        imported: p.origin.is_some(),
        play_block: play_block(folder, p),
    }
}

/// Las carpetas propias de Next (perfiles creados en Next) se crean al instalar: mientras no
/// existan no es un problema, solo están pendientes.
fn game_dir_status(p: &StoredProfile) -> PathStatus {
    let check = check_game_dir(&p.game_dir_path());
    if !p.game_dir.external && matches!(check, PathCheck::Missing) {
        return PathStatus {
            group: "pending",
            label: "se creará al instalar el juego".into(),
        };
    }
    PathStatus::of(check)
}

fn stored_loader_label(l: &StoredLoader) -> String {
    match l {
        StoredLoader::Vanilla => "Vanilla".into(),
        StoredLoader::Fabric => "Fabric".into(),
        StoredLoader::Forge => "Forge".into(),
        StoredLoader::NeoForge => "NeoForge".into(),
        StoredLoader::Quilt => "Quilt".into(),
        StoredLoader::Unknown(v) if v.is_empty() => "Sin loader".into(),
        StoredLoader::Unknown(v) => format!("Desconocido ({v})"),
    }
}

fn store_error(e: StoreError) -> ViewError {
    let code = match &e {
        StoreError::Corrupt { .. } => ErrorCode::StoreCorrupt,
        StoreError::NewerSchema { .. } => ErrorCode::StoreNewerSchema,
        StoreError::UnexpectedLink { .. } => ErrorCode::StoreUnexpectedLink,
        _ => ErrorCode::Io,
    };
    ViewError::new(code, e.to_string())
}

// ---------------------------------------------------------------------------------------------
// Vista previa del launcher WPF
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyPreviewView {
    pub folder: String,
    pub profiles: Vec<LegacyProfile>,
    pub settings: Option<LegacySettings>,
    pub last_profile: Option<String>,
    pub warnings: Vec<String>,
    pub skipped: Vec<LegacySkipped>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyProfile {
    /// ID que tendría en Next (el mismo que muestra `kero-import`).
    pub id: String,
    pub name: String,
    pub minecraft_version: String,
    pub loader: String,
    pub loader_version: Option<String>,
    pub game_dir: String,
    pub game_dir_status: PathStatus,
    pub memory_mb: Option<u32>,
    pub seconds_played: u64,
    pub icon: IconView,
}

/// Ajustes compatibles. La sesión TecniStudio y el último perfil no son ajustes importables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacySettings {
    pub offline_name: String,
    pub language: &'static str,
    pub game_width: u32,
    pub game_height: u32,
    pub fullscreen: bool,
    pub show_snapshots: bool,
    pub discord_rpc: bool,
    pub preferred_source: &'static str,
    pub prefer_latest_version: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacySkipped {
    /// Posición en `perfiles.json`, desde 1.
    pub position: usize,
    pub name: Option<String>,
    pub reason: String,
}

/// Vista previa de la carpeta del launcher antiguo. **No escribe nada.**
pub fn legacy_preview_view(folder: &Path) -> Result<LegacyPreviewView, ViewError> {
    let folder = existing_folder(folder)?;
    let preview = read_legacy(&folder).map_err(|e| match e {
        LegacyError::NotFound(_) => ViewError::new(
            ErrorCode::LegacyDataMissing,
            "la carpeta no contiene Data/: no parece una carpeta del launcher antiguo \
             (normalmente .TecniLauncher)",
        ),
        e @ LegacyError::Io { .. } => ViewError::new(ErrorCode::Io, e.to_string()),
    })?;
    if !preview.has_valid_data() {
        return Err(ViewError::new(
            ErrorCode::LegacyNoValidData,
            "la carpeta no tiene perfiles ni configuración legibles",
        ));
    }
    let source_id = folder.to_string_lossy().into_owned();
    Ok(LegacyPreviewView {
        folder: folder.display().to_string(),
        profiles: preview
            .profiles
            .iter()
            .map(|p| {
                legacy_profile(
                    kero_import::legacy_profile_id(&source_id, &p.legacy_key),
                    &p.draft,
                    p.game_dir_check,
                )
            })
            .collect(),
        settings: preview.settings.as_ref().map(legacy_settings),
        last_profile: preview.last_profile.clone(),
        warnings: preview.warnings.iter().map(ToString::to_string).collect(),
        skipped: preview
            .skipped
            .iter()
            .map(|s| LegacySkipped {
                position: s.index + 1,
                name: s.name.clone(),
                reason: s.reason.to_string(),
            })
            .collect(),
    })
}

/// Vista de un perfil del launcher antiguo con el ID que tendría en Next.
pub fn legacy_profile(id: String, draft: &ProfileDraft, check: PathCheck) -> LegacyProfile {
    LegacyProfile {
        id,
        name: draft.name.clone(),
        minecraft_version: draft.minecraft_version.clone(),
        loader: loader_label(&draft.loader),
        loader_version: draft.loader_version.clone(),
        game_dir: draft.game_dir.display().to_string(),
        game_dir_status: PathStatus::of(check),
        memory_mb: draft.memory_mb,
        seconds_played: draft.seconds_played,
        icon: match &draft.icon {
            ProfileIcon::Builtin(n) => IconView::Builtin { index: *n },
            ProfileIcon::Url(_) => IconView::Remote,
            ProfileIcon::Default => IconView::Default,
        },
    }
}

/// Ajustes compatibles del launcher antiguo, para mostrarlos.
pub fn legacy_settings(s: &Settings) -> LegacySettings {
    LegacySettings {
        offline_name: s.offline_name.clone(),
        language: s.language.tag(),
        game_width: s.game_width,
        game_height: s.game_height,
        fullscreen: s.fullscreen,
        show_snapshots: s.show_snapshots,
        discord_rpc: s.discord_rpc,
        preferred_source: match s.preferred_source {
            ContentSource::Modrinth => "Modrinth",
            ContentSource::CurseForge => "CurseForge",
        },
        prefer_latest_version: s.prefer_latest_version,
    }
}

fn loader_label(l: &Loader) -> String {
    match l {
        Loader::Vanilla => "Vanilla".into(),
        Loader::Fabric => "Fabric".into(),
        Loader::Forge => "Forge".into(),
        Loader::NeoForge => "NeoForge".into(),
        Loader::Quilt => "Quilt".into(),
        Loader::Unknown(v) if v.is_empty() => "Sin loader".into(),
        Loader::Unknown(v) => format!("Desconocido ({v})"),
    }
}

/// Comprueba que la ruta es una carpeta existente y devuelve su forma resuelta. No crea nada.
fn existing_folder(folder: &Path) -> Result<PathBuf, ViewError> {
    if !folder.is_absolute() {
        return Err(ViewError::new(
            ErrorCode::FolderNotFound,
            "la ruta debe ser absoluta",
        ));
    }
    let resolved = kero_storage::canonical(folder).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => ViewError::new(
            ErrorCode::FolderNotFound,
            format!("no existe la carpeta {}", folder.display()),
        ),
        _ => ViewError::new(ErrorCode::Io, format!("{}: {e}", folder.display())),
    })?;
    match std::fs::metadata(&resolved) {
        Ok(m) if m.is_dir() => Ok(resolved),
        Ok(_) => Err(ViewError::new(
            ErrorCode::NotAFolder,
            format!("{} no es una carpeta", resolved.display()),
        )),
        Err(e) => Err(ViewError::new(
            ErrorCode::Io,
            format!("{}: {e}", resolved.display()),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(id: &str) -> LibraryProfile {
        LibraryProfile {
            id: id.into(),
            name: id.into(),
            minecraft_version: "1.20.4".into(),
            loader: "Fabric".into(),
            loader_version: None,
            game_dir: String::new(),
            game_dir_status: PathStatus {
                group: "pending",
                label: String::new(),
            },
            memory_mb: None,
            seconds_played: 0,
            icon: IconView::Default,
            imported: false,
            play_block: None,
        }
    }

    fn ids(v: &[LibraryProfile]) -> Vec<&str> {
        v.iter().map(|p| p.id.as_str()).collect()
    }

    #[test]
    fn last_played_goes_first_and_the_rest_keep_their_order() {
        let mut v = vec![p("a"), p("b"), p("c"), p("d")];
        assert_eq!(last_played_first(&mut v, Some("c")), Some("c".into()));
        assert_eq!(ids(&v), ["c", "a", "b", "d"]);
    }

    #[test]
    fn unknown_or_missing_last_played_keeps_the_order() {
        let mut v = vec![p("a"), p("b")];
        assert_eq!(last_played_first(&mut v, None), None);
        assert_eq!(last_played_first(&mut v, Some("borrado")), None);
        assert_eq!(ids(&v), ["a", "b"]);
    }

    #[test]
    fn last_played_already_first_is_unchanged() {
        let mut v = vec![p("a"), p("b")];
        assert_eq!(last_played_first(&mut v, Some("a")), Some("a".into()));
        assert_eq!(ids(&v), ["a", "b"]);
    }
}
