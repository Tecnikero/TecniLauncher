//! Errores con código estable, mensaje y pasos para resolverlo (en español).

use std::fmt;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum McErrorCode {
    /// La versión no está en la lista oficial de Mojang.
    VersionNotFound,
    /// Versión que esta entrega todavía no sabe instalar (formato antiguo o natives a extraer).
    UnsupportedVersion,
    /// Mojang no publica Java para este sistema, o no se pudo preparar.
    JavaUnavailable,
    /// No se pudo descargar (sin conexión, servidor caído, tiempo agotado…).
    Network,
    /// El archivo descargado no coincide con el hash o el tamaño publicados.
    DownloadCorrupt,
    /// Un dato del servidor apunta a un host o una ruta no permitidos.
    Rejected,
    /// Otra instalación está usando la carpeta.
    InstallLocked,
    /// El usuario canceló. No queda nada a medias.
    Cancelled,
    /// Nombre offline no válido.
    InvalidPlayerName,
    /// No se pudo iniciar el proceso de Java.
    LaunchFailed,
    /// Error del sistema de archivos.
    Io,
    /// Ya hay una instalación o una partida en marcha en esta ventana.
    Busy,
    /// El perfil no se puede jugar desde Next todavía (importado, loader, carpeta externa…).
    NotPlayable,
    /// El perfil ya no existe en los datos de Next.
    ProfileNotFound,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McError {
    pub code: McErrorCode,
    pub message: String,
    pub recovery: Vec<String>,
}

impl McError {
    pub fn new(code: McErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            recovery: recovery_for(code),
        }
    }

    pub fn io(what: &str, e: &std::io::Error) -> Self {
        Self::new(McErrorCode::Io, format!("{what}: {e}"))
    }
}

impl fmt::Display for McError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for McError {}

fn recovery_for(code: McErrorCode) -> Vec<String> {
    let s = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect();
    match code {
        McErrorCode::Network => s(&[
            "Comprueba la conexión a internet y vuelve a pulsar Jugar.",
            "Lo ya descargado y comprobado se conserva; no se vuelve a bajar.",
        ]),
        McErrorCode::DownloadCorrupt => s(&[
            "El archivo dañado no se ha guardado.",
            "Vuelve a pulsar Jugar para descargarlo de nuevo. Si se repite, puede haber un \
             proxy o antivirus modificando las descargas.",
        ]),
        McErrorCode::JavaUnavailable => s(&[
            "Next usa el Java que publica Mojang y lo guarda en su carpeta de datos; no instala \
             nada en el sistema.",
            "Si tu sistema no tiene Java de Mojang (por ejemplo Linux ARM), todavía no se puede \
             jugar desde Next en este equipo.",
        ]),
        McErrorCode::UnsupportedVersion => {
            s(&["Edita el perfil y elige una versión de Minecraft 1.19 o más nueva."])
        }
        McErrorCode::VersionNotFound => s(&[
            "Revisa la versión del perfil (por ejemplo 1.21.1). Las versiones se escriben como \
             las publica Mojang.",
        ]),
        McErrorCode::InstallLocked => s(&[
            "Espera a que termine la otra instalación o cierra la otra ventana de Next.",
            "Si no hay ninguna, borra minecraft/kero-install.lock en la carpeta de datos.",
        ]),
        McErrorCode::Cancelled => {
            s(&["Lo ya comprobado se conserva. Puedes volver a pulsar Jugar."])
        }
        McErrorCode::LaunchFailed => s(&[
            "Vuelve a pulsar Jugar: se comprobarán los archivos de Java.",
            "Si se repite, revisa que el antivirus no bloquee java dentro de la carpeta de datos.",
        ]),
        McErrorCode::Io => {
            s(&["Comprueba el espacio libre y los permisos de la carpeta de datos de Next."])
        }
        McErrorCode::Busy => s(&["Espera a que termine o cierra el juego abierto."]),
        McErrorCode::ProfileNotFound => s(&["Vuelve a leer la carpeta de Jugar."]),
        McErrorCode::Rejected | McErrorCode::InvalidPlayerName | McErrorCode::NotPlayable => {
            Vec::new()
        }
    }
}
