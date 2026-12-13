//! Crear y editar perfiles sobre los datos del launcher WPF (D3 revisada): `Data/perfiles.json`
//! y `Data/config.json` de `.TecniLauncher`, con su mismo formato (`kero_legacy::store`).
//!
//! Reglas:
//! - Todo se valida aquí, en Rust, antes de escribir: nombre, versión, loader, memoria, icono y
//!   conflictos con los demás perfiles. La interfaz solo muestra los errores.
//! - Se guarda con bloqueo (`Data/kero-store.lock`), temporal y reemplazo con `.bak` (como el
//!   WPF), y se comprueba releyendo.
//! - Se parte de la revisión (huella de los archivos) que vio el usuario: si cambiaron entretanto,
//!   no se sobrescribe y se pide volver a leer.
//! - Perfil nuevo: carpeta `Instances/<Nombre>` (se crea, como en el WPF). Renombrar mueve esa
//!   carpeta, como el WPF; nunca se mezcla con una carpeta que ya exista.
//! - En un perfil existente no se cambian versión ni loader: su carpeta ya tiene mundos y mods de
//!   esa versión (el WPF tampoco lo permitía).
//! - Nunca se borran perfiles ni carpetas.

use std::fmt;
use std::path::{Path, PathBuf};

use kero_legacy::store::{commit_wpf, instance_dir, load_wpf, WpfStore, DATA_DIR};
use kero_storage::{
    StoreError, StoreFile, StoreLock, StoredGameDir, StoredIcon, StoredLoader, StoredProfile,
};
use kero_view::{library_view, LibraryView};
use serde::{Deserialize, Serialize};

pub use kero_legacy::store::INSTANCES_DIR;
/// Largo máximo del nombre (el mismo que admite el código de compartir del WPF).
pub const MAX_NAME_CHARS: usize = 48;
/// Memoria admitida, en MB.
pub const MIN_MEMORY_MB: u32 = 512;
pub const MAX_MEMORY_MB: u32 = 65_536;
/// Iconos incluidos (`icon1` … `icon10`).
pub const BUILTIN_ICONS: u8 = 10;

/// Caracteres que el WPF no admitía en el nombre: es el nombre de la carpeta `Instances/<Nombre>`.
const FORBIDDEN_NAME_CHARS: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LoaderChoice {
    Vanilla,
    Fabric,
    Forge,
    #[serde(rename = "neoforge")]
    NeoForge,
    Quilt,
}

impl From<LoaderChoice> for StoredLoader {
    fn from(l: LoaderChoice) -> Self {
        match l {
            LoaderChoice::Vanilla => Self::Vanilla,
            LoaderChoice::Fabric => Self::Fabric,
            LoaderChoice::Forge => Self::Forge,
            LoaderChoice::NeoForge => Self::NeoForge,
            LoaderChoice::Quilt => Self::Quilt,
        }
    }
}

/// Versión y loader. En la edición, `None` significa «no cambiar».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInput {
    pub minecraft_version: String,
    pub loader: LoaderChoice,
    /// Vacío o `None` = la última del loader.
    pub loader_version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum IconInput {
    /// Conservar el actual (p. ej. un icono remoto de Modrinth). En la creación equivale a `Default`.
    Keep,
    Default,
    Builtin {
        index: u8,
    },
}

/// Datos del formulario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileInput {
    pub name: String,
    /// Obligatorio al crear. Al editar, `None` = no cambiar (obligatorio: versión y loader no se cambian).
    pub game: Option<GameInput>,
    /// `None` = la memoria por defecto del launcher.
    pub memory_mb: Option<u32>,
    pub icon: IconInput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Field {
    Name,
    MinecraftVersion,
    Loader,
    LoaderVersion,
    MemoryMb,
    Icon,
    /// Nombre de jugador offline (Ajustes › Cuenta).
    OfflineName,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldError {
    pub field: Field,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileErrorCode {
    /// No hay ninguna carpeta de datos abierta en Jugar.
    NoFolder,
    /// Algún campo no es válido (ver `fields`).
    Invalid,
    /// Otro perfil ya usa ese nombre.
    NameInUse,
    /// En un perfil existente no se cambian versión ni loader (como en el WPF).
    GameLocked,
    /// El perfil ya no existe.
    NotFound,
    /// `perfiles.json` o `config.json` cambiaron desde que se abrió el formulario.
    Changed,
    /// Otra operación está guardando en la carpeta.
    Locked,
    /// El perfil se está usando (partida o descarga en marcha).
    InUse,
    ForbiddenDestination,
    StoreCorrupt,
    StoreNewerSchema,
    StoreUnexpectedLink,
    /// No se pudo guardar; los archivos siguen como estaban.
    WriteFailed,
    /// Se guardó, pero al releer no coincide.
    WriteUnverified,
    Io,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileError {
    pub code: ProfileErrorCode,
    pub message: String,
    pub fields: Vec<FieldError>,
    pub recovery: Vec<String>,
}

impl ProfileError {
    pub fn new(code: ProfileErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            fields: Vec::new(),
            recovery: recovery_for(code),
        }
    }

    fn field(code: ProfileErrorCode, field: Field, message: impl Into<String>) -> Self {
        let message = message.into();
        Self {
            code,
            fields: vec![FieldError {
                field,
                message: message.clone(),
            }],
            message,
            recovery: recovery_for(code),
        }
    }
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ProfileError {}

fn recovery_for(code: ProfileErrorCode) -> Vec<String> {
    let s = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect();
    match code {
        ProfileErrorCode::Changed | ProfileErrorCode::NotFound => s(&[
            "No se ha guardado nada.",
            "Cierra el formulario, pulsa «Volver a leer» en Jugar y vuelve a hacer el cambio.",
        ]),
        ProfileErrorCode::Locked => s(&[
            "No se ha guardado nada.",
            "Cierra otras ventanas de KeroLauncher Next.",
        ]),
        ProfileErrorCode::WriteFailed => s(&[
            "perfiles.json y config.json no han cambiado; tus perfiles siguen como estaban.",
            "Comprueba el espacio libre y los permisos de la carpeta y vuelve a guardar.",
        ]),
        ProfileErrorCode::WriteUnverified => s(&[
            "Pulsa «Volver a leer» en Jugar para ver qué quedó guardado.",
            "Si algo no cuadra, la copia anterior está en Data/perfiles.json.bak y Data/config.json.bak.",
        ]),
        ProfileErrorCode::StoreCorrupt
        | ProfileErrorCode::StoreNewerSchema
        | ProfileErrorCode::StoreUnexpectedLink => s(&["No se ha modificado nada."]),
        _ => Vec::new(),
    }
}

fn store_error(e: StoreError, writing: bool) -> ProfileError {
    let code = match &e {
        StoreError::Corrupt { .. } => ProfileErrorCode::StoreCorrupt,
        StoreError::NewerSchema { .. } => ProfileErrorCode::StoreNewerSchema,
        StoreError::UnexpectedLink { .. } => ProfileErrorCode::StoreUnexpectedLink,
        StoreError::ForbiddenDestination { .. } => ProfileErrorCode::ForbiddenDestination,
        StoreError::Locked { .. } => ProfileErrorCode::Locked,
        StoreError::Changed => ProfileErrorCode::Changed,
        StoreError::VerifyFailed { .. } | StoreError::Injected(_) => ProfileErrorCode::WriteFailed,
        StoreError::Io { .. } if writing => ProfileErrorCode::WriteFailed,
        StoreError::Io { .. } => ProfileErrorCode::Io,
    };
    let message = match code {
        ProfileErrorCode::Changed => {
            "perfiles.json o config.json cambiaron desde que abriste el formulario".to_owned()
        }
        _ => e.to_string(),
    };
    ProfileError::new(code, message)
}

/// Resultado de guardar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveResult {
    /// Perfil creado o editado, para dejarlo seleccionado.
    pub profile_id: String,
    /// `false` si no había nada que cambiar (no se escribió).
    pub written: bool,
    pub revision: u64,
    pub backup: Option<String>,
    /// La carpeta releída después de guardar.
    pub library: LibraryView,
}

/// Opciones de guardado (sin opciones por ahora; se mantiene para no cambiar las llamadas).
#[derive(Debug, Clone, Default)]
pub struct SaveOptions {}

// ------------------------------------------------------------------------------- validación

struct Valid {
    name: String,
    game: Option<(String, StoredLoader, Option<String>)>,
    memory_mb: Option<u32>,
    icon: Option<StoredIcon>,
}

/// Nombres que Windows no deja usar como carpeta (`CON`, `NUL`, `COM1`…), con o sin extensión.
fn is_reserved_windows_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0')
}

fn version_ok(v: &str) -> bool {
    (1..=48).contains(&v.len())
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
}

/// Valida el formulario contra el estado actual. `editing` es el perfil que se edita.
fn validate(
    input: &ProfileInput,
    state: &StoreFile,
    editing: Option<&StoredProfile>,
) -> Result<Valid, ProfileError> {
    let mut fields = Vec::new();
    let mut bad = |field: Field, message: &str| {
        fields.push(FieldError {
            field,
            message: message.to_owned(),
        })
    };

    let name = input.name.trim().to_owned();
    let chars = name.chars().count();
    if chars == 0 {
        bad(Field::Name, "Escribe un nombre.");
    } else if chars > MAX_NAME_CHARS {
        bad(
            Field::Name,
            "El nombre puede tener como mucho 48 caracteres.",
        );
    } else if name.chars().any(|c| c.is_control()) || name.contains(FORBIDDEN_NAME_CHARS) {
        bad(
            Field::Name,
            "El nombre no puede tener \\ / : * ? \" < > | ni caracteres de control.",
        );
    } else if name.ends_with('.') || is_reserved_windows_name(&name) {
        bad(
            Field::Name,
            "Ese nombre no sirve como nombre de carpeta en Windows.",
        );
    }

    // Todos los perfiles existentes tienen ya su carpeta de juego.
    let imported = editing.is_some();
    let game = match (&input.game, editing) {
        (None, None) => {
            bad(Field::MinecraftVersion, "Elige la versión de Minecraft.");
            None
        }
        (None, Some(_)) => None,
        (Some(_), Some(_)) if imported => {
            return Err(ProfileError::field(
                ProfileErrorCode::GameLocked,
                Field::MinecraftVersion,
                "En un perfil que ya existe no se cambian la versión ni el loader: su carpeta de \
                 juego ya tiene mundos y mods de esa versión.",
            ));
        }
        (Some(g), _) => {
            let version = g.minecraft_version.trim().to_owned();
            if version.is_empty() {
                bad(Field::MinecraftVersion, "Escribe la versión de Minecraft.");
            } else if !version_ok(&version) {
                bad(
                    Field::MinecraftVersion,
                    "Versión no válida (por ejemplo 1.21.1). Solo letras, números y . _ - +.",
                );
            }
            let loader_version = g
                .loader_version
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned);
            match (&g.loader, &loader_version) {
                (LoaderChoice::Vanilla, Some(_)) => {
                    bad(Field::LoaderVersion, "Vanilla no tiene versión de loader.")
                }
                (_, Some(v)) if !version_ok(v) => bad(
                    Field::LoaderVersion,
                    "Versión de loader no válida. Solo letras, números y . _ - +.",
                ),
                _ => {}
            }
            Some((version, StoredLoader::from(g.loader), loader_version))
        }
    };

    // Un valor del WPF fuera de rango se puede conservar tal cual; uno nuevo, no.
    let kept = editing.is_some_and(|p| p.memory_mb == input.memory_mb);
    if let Some(mb) = input.memory_mb {
        if !kept && !(MIN_MEMORY_MB..=MAX_MEMORY_MB).contains(&mb) {
            bad(Field::MemoryMb, "La memoria debe estar entre 0,5 y 64 GB.");
        }
    }

    let icon = match input.icon {
        IconInput::Keep if editing.is_some() => None,
        // El WPF guarda el icono por defecto como icon1: así se relee igual.
        IconInput::Keep | IconInput::Default => Some(StoredIcon::Builtin(1)),
        IconInput::Builtin { index } if (1..=BUILTIN_ICONS).contains(&index) => {
            Some(StoredIcon::Builtin(index))
        }
        IconInput::Builtin { .. } => {
            bad(Field::Icon, "Ese icono no existe.");
            None
        }
    };

    if !fields.is_empty() {
        let message = fields
            .iter()
            .map(|f| f.message.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        return Err(ProfileError {
            code: ProfileErrorCode::Invalid,
            message,
            fields,
            recovery: Vec::new(),
        });
    }

    // Sin distinguir mayúsculas, como las carpetas de Windows.
    let lower = name.to_lowercase();
    if let Some(other) = state
        .profiles
        .iter()
        .filter(|p| editing.map_or(true, |e| e.id != p.id))
        .find(|p| p.name.trim().to_lowercase() == lower)
    {
        return Err(ProfileError::field(
            ProfileErrorCode::NameInUse,
            Field::Name,
            format!("Ya hay un perfil llamado «{}».", other.name),
        ));
    }

    Ok(Valid {
        name,
        game,
        memory_mb: input.memory_mb,
        icon,
    })
}

/// Comprueba el formulario sin guardar (para avisar mientras se escribe). No escribe nada.
pub fn check(
    dest: &Path,
    editing_id: Option<&str>,
    input: &ProfileInput,
) -> Result<(), ProfileError> {
    let base = load_wpf(dest).map_err(|e| store_error(e, false))?;
    let editing = match editing_id {
        Some(id) => Some(find(&base.state, id)?),
        None => None,
    };
    validate(input, &base.state, editing).map(|_| ())
}

fn find<'a>(state: &'a StoreFile, id: &str) -> Result<&'a StoredProfile, ProfileError> {
    state.profiles.iter().find(|p| p.id == id).ok_or_else(|| {
        ProfileError::new(
            ProfileErrorCode::NotFound,
            "el perfil ya no existe en esta carpeta",
        )
    })
}

// ------------------------------------------------------------------------------- guardado

/// Bloquea, comprueba la revisión y guarda `change` aplicado al estado. Después relee y verifica.
/// `dest` es la carpeta `.TecniLauncher`.
fn save(
    dest: &Path,
    base_revision: u64,
    _opts: &SaveOptions,
    change: impl FnOnce(&WpfStore, &Path) -> Result<Option<(StoreFile, String)>, ProfileError>,
) -> Result<SaveResult, ProfileError> {
    if !dest.is_dir() {
        return Err(ProfileError::new(
            ProfileErrorCode::ForbiddenDestination,
            format!("{} no es una carpeta", dest.display()),
        ));
    }
    let data = dest.join(DATA_DIR);
    std::fs::create_dir_all(&data).map_err(|e| {
        ProfileError::new(
            ProfileErrorCode::WriteFailed,
            format!("no se pudo crear {}: {e}", data.display()),
        )
    })?;
    let lock = StoreLock::acquire(&data).map_err(|e| store_error(e, false))?;
    let base = load_wpf(dest).map_err(|e| store_error(e, false))?;
    if base.state.revision != base_revision {
        return Err(store_error(StoreError::Changed, false));
    }
    let Some((state, profile_id)) = change(&base, dest)? else {
        // Nada que cambiar: no se escribe.
        drop(lock);
        return Ok(SaveResult {
            profile_id: String::new(),
            written: false,
            revision: base.state.revision,
            backup: None,
            library: library_view(dest).map_err(view_error)?,
        });
    };
    let revision = commit_wpf(&base, &state).map_err(|e| store_error(e, true))?;
    drop(lock);

    // Solo se informa éxito si al releer está lo que se quería guardar.
    let saved = load_wpf(dest).map_err(|e| {
        ProfileError::new(ProfileErrorCode::WriteUnverified, format!("al releer: {e}"))
    })?;
    let same = |a: &StoreFile, b: &StoreFile| {
        a.profiles.len() == b.profiles.len()
            && a.profiles.iter().zip(&b.profiles).all(|(x, y)| {
                x.name == y.name
                    && x.minecraft_version == y.minecraft_version
                    && x.loader_version == y.loader_version
                    && x.icon == y.icon
                    && x.seconds_played == y.seconds_played
            })
            && a.settings.as_ref().map(|s| &s.offline_name)
                == b.settings.as_ref().map(|s| &s.offline_name)
    };
    if saved.state.revision != revision || !same(&saved.state, &state) {
        return Err(ProfileError::new(
            ProfileErrorCode::WriteUnverified,
            "perfiles.json no contiene lo que se acaba de guardar",
        ));
    }
    let backup = dest.join(DATA_DIR).join("perfiles.json.bak");
    Ok(SaveResult {
        profile_id,
        written: true,
        revision,
        backup: backup.exists().then(|| backup.display().to_string()),
        library: library_view(dest).map_err(view_error)?,
    })
}

/// Guarda el nombre de jugador offline en los ajustes de Next (Ajustes › Cuenta).
///
/// - Mismas reglas que Minecraft: 3–16 letras sin acentos, números o `_`.
/// - Se guarda en `UltimoNombreOffline` de `config.json`, como el WPF. El resto se conserva.
/// - El UUID offline se deriva del nombre con el mismo algoritmo que el WPF.
pub fn set_offline_name(
    dest: &Path,
    base_revision: u64,
    name: &str,
    opts: &SaveOptions,
) -> Result<SaveResult, ProfileError> {
    let Some(name) = kero_core::valid_offline_name(name).map(str::to_owned) else {
        return Err(ProfileError::field(
            ProfileErrorCode::Invalid,
            Field::OfflineName,
            "De 3 a 16 caracteres: letras sin acentos, números o _.",
        ));
    };
    save(dest, base_revision, opts, |base, _| {
        let mut settings = base.state.settings.clone().unwrap_or_else(|| {
            kero_storage::StoredSettings::from_settings(&kero_core::Settings::default(), None)
        });
        if base.state.settings.is_some() && settings.offline_name == name {
            return Ok(None);
        }
        settings.offline_name = name.clone();
        let mut state = base.state.clone();
        state.settings = Some(settings);
        Ok(Some((state, String::new())))
    })
}

fn view_error(e: kero_view::ViewError) -> ProfileError {
    ProfileError::new(ProfileErrorCode::WriteUnverified, e.message)
}

/// Crea un perfil en `dest` (`.TecniLauncher`), partiendo de la revisión `base_revision`. Su ID
/// es su nombre y su carpeta `Instances/<Nombre>`, que se crea (como en el WPF). Si esa carpeta
/// ya existe, no se reutiliza: podría ser de otro perfil o tener datos.
pub fn create_profile(
    dest: &Path,
    base_revision: u64,
    input: &ProfileInput,
    opts: &SaveOptions,
) -> Result<SaveResult, ProfileError> {
    save(dest, base_revision, opts, |base, dest| {
        let v = validate(input, &base.state, None)?;
        let (minecraft_version, loader, loader_version) =
            v.game.expect("validate exige versión al crear");
        let game_dir = instance_dir(dest, &v.name);
        if game_dir.exists() {
            return Err(ProfileError::field(
                ProfileErrorCode::NameInUse,
                Field::Name,
                format!(
                    "Ya existe la carpeta {}. Elige otro nombre.",
                    game_dir.display()
                ),
            ));
        }
        let path = game_dir.to_str().ok_or_else(|| {
            ProfileError::new(
                ProfileErrorCode::ForbiddenDestination,
                "la ruta de la carpeta de datos no es texto válido",
            )
        })?;
        let mut state = base.state.clone();
        state.profiles.push(StoredProfile {
            id: v.name.clone(),
            name: v.name.clone(),
            minecraft_version,
            loader,
            loader_version,
            game_dir: StoredGameDir {
                path: path.to_owned(),
                external: false,
            },
            memory_mb: v.memory_mb,
            performance_mode: false,
            seconds_played: 0,
            icon: v.icon.unwrap_or(StoredIcon::Default),
            origin: None,
        });
        Ok(Some((state, v.name)))
    })
}

/// Edita el perfil `id` (su nombre actual). Solo cambia nombre, memoria e icono. Renombrar mueve
/// la carpeta `…/<Nombre>` como el WPF; el ID devuelto es el nombre nuevo. Si no cambia nada, no
/// escribe.
pub fn update_profile(
    dest: &Path,
    base_revision: u64,
    id: &str,
    input: &ProfileInput,
    opts: &SaveOptions,
) -> Result<SaveResult, ProfileError> {
    let mut unchanged = false;
    let mut result = save(dest, base_revision, opts, |base, _| {
        let current = find(&base.state, id)?;
        let v = validate(input, &base.state, Some(current))?;
        let mut edited = current.clone();
        edited.name = v.name;
        edited.memory_mb = v.memory_mb;
        if let Some(icon) = v.icon {
            edited.icon = icon;
        }
        if let Some((version, loader, loader_version)) = v.game {
            edited.minecraft_version = version;
            edited.loader = loader;
            edited.loader_version = loader_version;
        }
        if &edited == current {
            unchanged = true;
            return Ok(None);
        }
        let new_id = edited.name.clone();
        let mut state = base.state.clone();
        for p in &mut state.profiles {
            if p.id == edited.id {
                *p = edited.clone();
            }
        }
        Ok(Some((state, new_id)))
    })?;
    if unchanged {
        result.profile_id = id.to_owned();
    }
    Ok(result)
}

/// Borra el perfil `id`, como el WPF: lo quita de `perfiles.json` y, solo si su carpeta está
/// dentro de `Instances`, la borra también. Una carpeta de fuera (externa) no se toca.
/// Devuelve en `profile_id` un aviso si la carpeta no se borró.
pub fn delete_profile(
    dest: &Path,
    base_revision: u64,
    id: &str,
    opts: &SaveOptions,
) -> Result<SaveResult, ProfileError> {
    let mut folder: Option<PathBuf> = None;
    let mut r = save(dest, base_revision, opts, |base, dest| {
        let current = find(&base.state, id)?;
        let game_dir = PathBuf::from(&current.game_dir.path);
        let instances = dest.join("Instances");
        let inside = match (game_dir.canonicalize(), instances.canonicalize()) {
            (Ok(g), Ok(i)) => g.starts_with(&i) && g != i,
            _ => false,
        };
        // Dos perfiles pueden compartir carpeta (el WPF lo permite): no se borra la del otro.
        let shared = || {
            let mine = game_dir.canonicalize().ok();
            base.state.profiles.iter().any(|p| {
                p.id != id
                    && Path::new(&p.game_dir.path)
                        .canonicalize()
                        .ok()
                        .zip(mine.as_ref())
                        .map_or(false, |(other, mine)| other.starts_with(mine))
            })
        };
        if inside && !current.game_dir.external && !shared() {
            folder = Some(game_dir);
        }
        let mut state = base.state.clone();
        state.profiles.retain(|p| p.id != id);
        Ok(Some((state, String::new())))
    })?;
    if let Some(f) = folder {
        if f.exists() && std::fs::remove_dir_all(&f).is_err() {
            r.profile_id = format!("No se pudo borrar la carpeta {}", f.display());
        }
    }
    Ok(r)
}
