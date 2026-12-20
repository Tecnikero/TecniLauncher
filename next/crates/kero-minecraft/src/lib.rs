//! Minecraft Vanilla para KeroLauncher Next: instalación verificada, Java de Mojang y arranque
//! con una cuenta offline.
//!
//! Alcance de esta entrega:
//! - Versiones *release*, incluidas las antiguas (natives y `minecraftArguments`, p. ej. 1.8.9). Probado en
//!   juego con 1.21.1 y Forge 1.8.9.
//! - Los archivos se guardan en `<datos de Next>/minecraft/` y la partida en
//!   `<datos de Next>/instances/<id>/`. Nunca se lee ni se escribe la carpeta del launcher WPF.
//! - Java: el runtime que publica Mojang para la versión, dentro de la carpeta de datos. No se
//!   usa ni se cambia el Java del sistema.
//! - Cuenta offline: UUID igual al del launcher WPF; no es una cuenta oficial.

mod assets;
pub mod authlib;
pub mod catalog;
pub mod error;
pub mod install;
pub mod launch;
pub mod loader;
pub mod meta;
pub mod net;
pub mod platform;
pub mod process;
#[cfg(feature = "testing")]
pub mod testing;

pub use assets::prepare_named_assets;
pub use error::{McError, McErrorCode};
pub use install::{install, Installed, Layout, Progress, Stage};
pub use launch::{
    build as build_launch, validate_player_name, GameWindow, LaunchOptions, LaunchSpec,
    OnlineAccount, NO_GAME_PASS,
};
pub use net::{Cancel, Fetcher, HttpFetcher};
pub use platform::Platform;
pub use process::{GameExit, GameProcess, WINDOW_OPENED_MARK};

/// Versión con la que se ha probado el juego de verdad en esta entrega.
pub const TESTED_VERSION: &str = "1.21.1";
