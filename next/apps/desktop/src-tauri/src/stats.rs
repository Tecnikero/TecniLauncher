//! Ajustes › Privacidad y estadísticas: estadísticas voluntarias (`kero_analytics`), desactivadas
//! por defecto. El token va en el llavero del sistema; el estado, en la carpeta de configuración.

use std::sync::Arc;

use kero_analytics::{Analytics, HttpTransport, SecretStore, ENDPOINT};
use kero_minecraft::{McError, McErrorCode};
use serde::Serialize;
use tauri::{Runtime, State};

/// `None` si el sistema no da carpeta de configuración: entonces no hay estadísticas.
pub struct Stats(pub Option<Analytics>);

struct Keyring;

impl SecretStore for Keyring {
    fn get(&self, key: &str) -> Option<String> {
        crate::accounts::SecretStore::get(&crate::accounts::SystemStore, key)
    }
    fn set(&self, key: &str, value: &str) {
        let _ = crate::accounts::SecretStore::set(&crate::accounts::SystemStore, key, value);
    }
    fn delete(&self, key: &str) {
        crate::accounts::SecretStore::delete(&crate::accounts::SystemStore, key);
    }
}

impl Stats {
    pub fn system<R: Runtime>(app: &tauri::App<R>) -> Self {
        use tauri::Manager;
        let dir = app.path().app_config_dir().ok();
        let version = app.package_info().version.to_string();
        Self(dir.map(|d| {
            Analytics::new(
                &d,
                &version,
                Arc::new(Keyring),
                Arc::new(HttpTransport::new(ENDPOINT)),
            )
        }))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsView {
    pub available: bool,
    pub enabled: bool,
    /// Tras desactivar: `false` si el servidor no confirmó el borrado (se reintenta al abrir).
    pub deleted: bool,
}

#[tauri::command]
pub fn stats_status(stats: State<'_, Stats>) -> StatsView {
    StatsView {
        available: stats.0.is_some(),
        enabled: stats.0.as_ref().is_some_and(Analytics::enabled),
        deleted: true,
    }
}

#[tauri::command]
pub async fn stats_set<R: Runtime>(
    app: tauri::AppHandle<R>,
    enabled: bool,
) -> Result<StatsView, McError> {
    use tauri::Manager;
    let Some(a) = app.state::<Stats>().0.clone() else {
        return Err(McError::new(
            McErrorCode::Io,
            "Este sistema no tiene carpeta de configuración para las estadísticas.",
        ));
    };
    let deleted = tauri::async_runtime::spawn_blocking(move || {
        if enabled {
            a.enable();
            true
        } else {
            a.disable()
        }
    })
    .await
    .map_err(|e| McError::new(McErrorCode::Io, e.to_string()))?;
    Ok(StatsView {
        available: true,
        enabled,
        deleted,
    })
}

/// Categoría del contrato para un error de Jugar.
pub fn error_category(code: McErrorCode) -> &'static str {
    match code {
        McErrorCode::JavaUnavailable => "java_missing",
        McErrorCode::Network | McErrorCode::DownloadCorrupt | McErrorCode::Rejected => {
            "download_failure"
        }
        McErrorCode::LaunchFailed => "process_start_failure",
        McErrorCode::InvalidPlayerName
        | McErrorCode::NotPlayable
        | McErrorCode::VersionNotFound
        | McErrorCode::UnsupportedVersion
        | McErrorCode::ProfileNotFound => "invalid_configuration",
        _ => "unknown",
    }
}

// --- Bienvenida y consentimiento al abrir (como `VentanaBienvenida` y `VentanaConsentimiento`) ---

/// Sube este valor para volver a mostrar la bienvenida con novedades nuevas.
const WELCOME_VERSION: &str = "next-1";

#[derive(serde::Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct Onboarding {
    #[serde(default)]
    welcome_seen: String,
    #[serde(default)]
    consent_asked: bool,
}

fn onboarding_path<R: Runtime>(app: &tauri::AppHandle<R>) -> Option<std::path::PathBuf> {
    use tauri::Manager;
    app.path().app_config_dir().ok().map(|d| d.join("onboarding.json"))
}

fn read_onboarding<R: Runtime>(app: &tauri::AppHandle<R>) -> Onboarding {
    onboarding_path(app)
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingView {
    pub show_welcome: bool,
    pub ask_consent: bool,
}

#[tauri::command]
pub fn onboarding_get<R: Runtime>(app: tauri::AppHandle<R>) -> OnboardingView {
    use tauri::Manager;
    let o = read_onboarding(&app);
    let stats = app.state::<Stats>();
    OnboardingView {
        show_welcome: onboarding_path(&app).is_some() && o.welcome_seen != WELCOME_VERSION,
        ask_consent: !o.consent_asked
            && stats.0.as_ref().is_some_and(|a| !a.enabled()),
    }
}

/// Guarda que ya se vio la bienvenida y/o que ya se preguntó por las estadísticas.
#[tauri::command]
pub fn onboarding_done<R: Runtime>(app: tauri::AppHandle<R>, welcome: bool, consent: bool) {
    let Some(p) = onboarding_path(&app) else { return };
    let mut o = read_onboarding(&app);
    if welcome {
        o.welcome_seen = WELCOME_VERSION.into();
    }
    if consent {
        o.consent_asked = true;
    }
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(b) = serde_json::to_vec_pretty(&o) {
        let _ = std::fs::write(p, b);
    }
}
