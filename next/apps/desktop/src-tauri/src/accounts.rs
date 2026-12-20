//! Cuentas en la app: Microsoft y TecniStudio, en los tres sistemas.
//!
//! - El *refresh token* de cada cuenta se guarda en el almacén de credenciales del sistema
//!   (Administrador de credenciales de Windows, Llavero de macOS, Secret Service en Linux) con
//!   `keyring`. Nunca en archivos de la app, en `.TecniLauncher` ni en registros.
//! - Los *access tokens* solo viven en memoria y se renuevan al jugar si caducan.
//! - `accounts.json` (carpeta de configuración de la app) solo guarda con qué se juega:
//!   `offline`, `microsoft` o `tecnistudio`. No contiene secretos.
//! - Next no lee las sesiones del WPF (`Data/secrets.bin`, caché de CmlLib).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use kero_auth::{microsoft, tecnistudio, AccountKind, AuthError, AuthErrorCode, Session};
use kero_minecraft::OnlineAccount;
use serde::{Deserialize, Serialize};

/// Lo que recibe Minecraft si no se pudo pedir el pase de juego.
const NO_PASS: &str = kero_minecraft::NO_GAME_PASS;
const SERVICE: &str = "online.tecnistudio.kerolauncher.next";
pub const ACTIVE_FILE: &str = "accounts.json";

/// Lo que se guarda en el almacén de credenciales por cuenta.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    name: String,
    uuid: String,
    refresh_token: String,
    #[serde(default)]
    xuid: Option<String>,
}

/// Almacén de secretos: el del sistema en la app, en memoria en las pruebas.
pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: &str, value: &str) -> Result<(), String>;
    fn delete(&self, key: &str);
}

pub struct SystemStore;

/// Linux sin Secret Service (GNOME Keyring, KWallet…): el núcleo guarda la sesión, pero solo hasta
/// reiniciar. Mejor eso que no poder entrar.
#[cfg(target_os = "linux")]
fn until_reboot(key: &str) -> keyring::Result<keyring::Entry> {
    let c = keyring::keyutils::KeyutilsCredential::new_with_target(None, SERVICE, key)?;
    Ok(keyring::Entry::new_with_credential(Box::new(c)))
}

impl SecretStore for SystemStore {
    fn get(&self, key: &str) -> Option<String> {
        let saved = keyring::Entry::new(SERVICE, key).and_then(|e| e.get_password());
        #[cfg(target_os = "linux")]
        let saved = saved.or_else(|_| until_reboot(key)?.get_password());
        saved.ok()
    }
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        let saved = keyring::Entry::new(SERVICE, key).and_then(|e| e.set_password(value));
        #[cfg(target_os = "linux")]
        let saved = saved.or_else(|_| until_reboot(key)?.set_password(value));
        saved.map_err(|e| format!("No se pudo guardar la sesión en el sistema: {e}"))
    }
    fn delete(&self, key: &str) {
        if let Ok(e) = keyring::Entry::new(SERVICE, key) {
            let _ = e.delete_credential();
        }
        #[cfg(target_os = "linux")]
        if let Ok(e) = until_reboot(key) {
            let _ = e.delete_credential();
        }
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

#[cfg(test)]
impl SecretStore for MemoryStore {
    fn get(&self, key: &str) -> Option<String> {
        self.0.lock().unwrap().get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
    fn delete(&self, key: &str) {
        self.0.lock().unwrap().remove(key);
    }
}

/// Con qué se juega.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Active {
    #[default]
    Offline,
    Microsoft,
    Tecnistudio,
}

impl Active {
    fn kind(self) -> Option<AccountKind> {
        match self {
            Self::Offline => None,
            Self::Microsoft => Some(AccountKind::Microsoft),
            Self::Tecnistudio => Some(AccountKind::Tecnistudio),
        }
    }
}

impl From<AccountKind> for Active {
    fn from(k: AccountKind) -> Self {
        match k {
            AccountKind::Microsoft => Self::Microsoft,
            AccountKind::Tecnistudio => Self::Tecnistudio,
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
struct ActiveFile {
    active: Active,
}

pub struct Accounts {
    store: Box<dyn SecretStore>,
    active_file: Option<PathBuf>,
    cache: Mutex<HashMap<AccountKind, Session>>,
    /// Una renovación de token a la vez: el de Supabase solo sirve una vez.
    refreshing: Mutex<()>,
    /// Guardar o borrar una sesión (almacén y caché) de una vez.
    saving: Mutex<()>,
    /// Elección hecha en esta ejecución (vale aunque no haya carpeta de configuración).
    chosen: Mutex<Option<Active>>,
    /// Inicio de sesión de Microsoft en curso (código de dispositivo y señal de cancelar).
    pending: Mutex<
        Option<(
            microsoft::DeviceCode,
            std::sync::Arc<std::sync::atomic::AtomicBool>,
        )>,
    >,
    /// Clave pública de Supabase (al compilar; las pruebas ponen otra).
    pub anon_key: Option<String>,
    /// Transporte HTTP (real en la app, falso en las pruebas).
    pub transport: Box<dyn kero_auth::Transport>,
}

/// Cuenta conectada, para la interfaz. Sin tokens.
#[derive(Serialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AccountInfo {
    pub name: String,
    pub uuid: String,
}

/// Código que el usuario escribe en `verification_uri` (no es secreto).
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
}

#[derive(Serialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AccountsView {
    pub active: Active,
    pub microsoft: Option<AccountInfo>,
    pub tecnistudio: Option<AccountInfo>,
    pub tecnistudio_available: bool,
}

impl AccountsView {
    /// Nombre de la cuenta en uso (Microsoft o TecniStudio); `None` si es offline.
    pub fn active_name(&self) -> Option<String> {
        match self.active {
            Active::Microsoft => self.microsoft.as_ref().map(|a| a.name.clone()),
            Active::Tecnistudio => self.tecnistudio.as_ref().map(|a| a.name.clone()),
            Active::Offline => None,
        }
    }
}

fn key(k: AccountKind) -> &'static str {
    match k {
        AccountKind::Microsoft => "microsoft",
        AccountKind::Tecnistudio => "tecnistudio",
    }
}

impl Accounts {
    pub fn system(config_dir: Option<PathBuf>) -> Self {
        Self {
            store: Box::new(SystemStore),
            active_file: config_dir.map(|d| d.join(ACTIVE_FILE)),
            cache: Mutex::default(),
            refreshing: Mutex::default(),
            saving: Mutex::default(),
            chosen: Mutex::default(),
            pending: Mutex::default(),
            anon_key: tecnistudio::ANON_KEY.map(str::to_owned),
            transport: Box::new(kero_auth::HttpTransport::new()),
        }
    }

    #[cfg(test)]
    pub fn memory(transport: Box<dyn kero_auth::Transport>, anon_key: Option<&str>) -> Self {
        Self {
            store: Box::new(MemoryStore::default()),
            active_file: None,
            cache: Mutex::default(),
            refreshing: Mutex::default(),
            saving: Mutex::default(),
            chosen: Mutex::default(),
            pending: Mutex::default(),
            anon_key: anon_key.map(str::to_owned),
            transport,
        }
    }

    fn stored(&self, k: AccountKind) -> Option<Stored> {
        serde_json::from_str(&self.store.get(key(k))?).ok()
    }

    fn active_raw(&self) -> Active {
        if let Some(a) = *self.chosen.lock().unwrap() {
            return a;
        }
        self.active_file
            .as_ref()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| serde_json::from_slice::<ActiveFile>(&b).ok())
            .map(|a| a.active)
            .unwrap_or_default()
    }

    /// Activa en uso; si esa cuenta ya no está, offline.
    pub fn active(&self) -> Active {
        let a = self.active_raw();
        match a.kind() {
            Some(k) if self.stored(k).is_none() => Active::Offline,
            _ => a,
        }
    }

    pub fn set_active(&self, a: Active) -> Result<(), AuthError> {
        if let Some(k) = a.kind() {
            if self.stored(k).is_none() {
                return Err(AuthError::new(
                    AuthErrorCode::InvalidCredentials,
                    "Primero inicia sesión con esa cuenta.",
                ));
            }
        }
        *self.chosen.lock().unwrap() = Some(a);
        if let Some(f) = &self.active_file {
            if let Some(d) = f.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let bytes = serde_json::to_vec_pretty(&ActiveFile { active: a }).unwrap();
            std::fs::write(f, bytes).map_err(|e| {
                AuthError::new(
                    AuthErrorCode::Unavailable,
                    format!("No se pudo guardar la cuenta elegida: {e}"),
                )
            })?;
        }
        Ok(())
    }

    pub fn view(&self) -> AccountsView {
        let info = |k| {
            self.stored(k).map(|s| AccountInfo {
                name: s.name,
                uuid: s.uuid,
            })
        };
        AccountsView {
            active: self.active(),
            microsoft: info(AccountKind::Microsoft),
            tecnistudio: info(AccountKind::Tecnistudio),
            tecnistudio_available: self
                .anon_key
                .as_deref()
                .map_or(false, |k| !k.trim().is_empty()),
        }
    }

    /// Guarda una sesión nueva y la deja en uso.
    pub fn save(&self, s: Session) -> Result<AccountsView, AuthError> {
        let kind = s.kind;
        {
            let _g = self.saving.lock().unwrap();
            self.store_session(s)?;
        }
        self.set_active(kind.into())?;
        Ok(self.view())
    }

    /// Guarda la sesión sin cambiar la cuenta en uso. Llamar con `saving` tomado.
    fn store_session(&self, s: Session) -> Result<(), AuthError> {
        let stored = Stored {
            name: s.name.clone(),
            uuid: s.uuid.clone(),
            refresh_token: s.refresh_token.clone(),
            xuid: s.xuid.clone(),
        };
        self.store
            .set(key(s.kind), &serde_json::to_string(&stored).unwrap())
            .map_err(|m| AuthError::new(AuthErrorCode::Unavailable, m))?;
        self.cache.lock().unwrap().insert(s.kind, s);
        Ok(())
    }

    pub fn logout(&self, k: AccountKind) -> AccountsView {
        // Primero se borra aquí: avisar al servidor puede tardar.
        let cached = {
            let _g = self.saving.lock().unwrap();
            self.store.delete(key(k));
            self.cache.lock().unwrap().remove(&k)
        };
        if self.active_raw().kind() == Some(k) {
            let _ = self.set_active(Active::Offline);
        }
        if let (AccountKind::Tecnistudio, Some(s)) = (k, cached) {
            tecnistudio::logout(
                self.transport.as_ref(),
                self.anon_key.as_deref(),
                &s.access_token,
            );
        }
        self.view()
    }

    /// Pide un código de dispositivo y lo deja pendiente. Devuelve lo que se muestra.
    pub fn microsoft_start(&self) -> Result<DeviceView, AuthError> {
        let code = microsoft::start_device(self.transport.as_ref())?;
        let view = DeviceView {
            user_code: code.user_code.clone(),
            verification_uri: code.verification_uri.clone(),
            expires_in: code.expires_in,
        };
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        if let Some((_, old)) = self.pending.lock().unwrap().replace((code, cancel)) {
            old.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        Ok(view)
    }

    /// Espera a que el usuario termine en el navegador (bloquea; llamar fuera del hilo principal).
    pub fn microsoft_wait(&self) -> Result<AccountsView, AuthError> {
        let (code, cancel) = self.pending.lock().unwrap().clone().ok_or_else(|| {
            AuthError::new(
                AuthErrorCode::Cancelled,
                "No hay ningún inicio de sesión en curso.",
            )
        })?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(code.expires_in);
        loop {
            for _ in 0..code.interval * 4 {
                if cancel.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err(AuthError::new(
                        AuthErrorCode::Cancelled,
                        "Inicio de sesión cancelado.",
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            if std::time::Instant::now() > deadline {
                return Err(AuthError::new(
                    AuthErrorCode::Cancelled,
                    "El código caducó. Vuelve a intentarlo.",
                ));
            }
            match microsoft::poll_device(self.transport.as_ref(), &code) {
                Ok(None) => continue,
                Ok(Some(s)) => {
                    self.pending.lock().unwrap().take();
                    return self.save(s);
                }
                Err(e) if e.code == AuthErrorCode::Network => continue,
                Err(e) => {
                    self.pending.lock().unwrap().take();
                    return Err(e);
                }
            }
        }
    }

    pub fn microsoft_cancel(&self) {
        if let Some((_, c)) = self.pending.lock().unwrap().take() {
            c.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    pub fn login_tecnistudio(
        &self,
        email: &str,
        password: &str,
    ) -> Result<AccountsView, AuthError> {
        let s = tecnistudio::login(
            self.transport.as_ref(),
            self.anon_key.as_deref(),
            email,
            password,
        )?;
        self.save(s)
    }

    /// Cuenta para jugar ahora (`None` = offline). Renueva el token si hace falta (red).
    pub fn for_play(&self) -> Result<Option<OnlineAccount>, AuthError> {
        let Some(k) = self.active().kind() else {
            return Ok(None);
        };
        let session = self.session_for(k)?;
        let access_token = match k {
            AccountKind::Microsoft => session.access_token.clone(),
            // Sin pase se puede jugar, pero no entrar a mundos. El token de la cuenta no se da nunca.
            AccountKind::Tecnistudio => {
                tecnistudio::game_pass(self.transport.as_ref(), &session.access_token)
                    .unwrap_or_else(|_| NO_PASS.to_owned())
            }
        };
        Ok(Some(OnlineAccount {
            name: session.name.clone(),
            uuid: session.uuid.clone(),
            access_token,
            user_type: session.user_type().to_owned(),
            xuid: session.xuid.clone(),
            skins_api: (k == AccountKind::Tecnistudio)
                .then(kero_auth::skin::tecnistudio_skins_api),
        }))
    }

    /// Cuenta en línea activa (para Amigos), sin pasar por la de jugar.
    pub fn active_online(&self) -> Option<AccountKind> {
        self.active().kind()
    }

    /// Sesión válida de una cuenta; renueva el token si hace falta (red).
    pub fn session_for(&self, k: AccountKind) -> Result<Session, AuthError> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let cached = || {
            self.cache
                .lock()
                .unwrap()
                .get(&k)
                .filter(|s| s.valid_for(now, 300))
                .cloned()
        };
        if let Some(s) = cached() {
            return Ok(s);
        }
        let _one = self.refreshing.lock().unwrap();
        // Quizá la renovó otro mientras se esperaba.
        if let Some(s) = cached() {
            return Ok(s);
        }
        let again =
            || AuthError::new(AuthErrorCode::InvalidCredentials, "Vuelve a iniciar sesión.");
        let used = self.stored(k).ok_or_else(again)?.refresh_token;
        let t = self.transport.as_ref();
        let fresh = match k {
            AccountKind::Microsoft => microsoft::refresh(t, &used),
            AccountKind::Tecnistudio => tecnistudio::refresh(t, self.anon_key.as_deref(), &used),
        };
        // Mientras tanto se pudo cerrar la sesión o entrar con otra: esa decisión manda.
        let same = || self.stored(k).is_some_and(|s| s.refresh_token == used);
        match fresh {
            Ok(fresh) => {
                let _g = self.saving.lock().unwrap();
                if !same() {
                    return Err(again());
                }
                // El refresh token puede cambiar en cada uso (Supabase siempre).
                self.store_session(fresh.clone())?;
                Ok(fresh)
            }
            Err(e) => {
                if e.code == AuthErrorCode::InvalidCredentials && same() {
                    // Sesión caducada o revocada: se olvida para no reintentar siempre.
                    self.logout(k);
                }
                Err(e)
            }
        }
    }
}
