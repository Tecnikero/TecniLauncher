//! Proceso del juego: arranque, salida y seguimiento hasta que se cierra.

use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use serde::Serialize;

use crate::error::{McError, McErrorCode};
use crate::launch::LaunchSpec;

/// Líneas de salida que se guardan en memoria para explicar un cierre con error.
pub const KEPT_LINES: usize = 60;
/// Archivo con toda la salida de la última partida, dentro de `logs/` de la instancia.
pub const OUTPUT_LOG: &str = "kero-launch-output.log";
/// Texto que el cliente de Minecraft escribe en su salida justo después de crear su ventana
/// (`Backend library: LWJGL version …`), antes de la pantalla de carga. Es la señal de que el
/// juego se abrió de verdad. Lo escriben todas las versiones que Next lanza (1.19+).
pub const WINDOW_OPENED_MARK: &str = "Backend library:";
/// Lo mismo en versiones antiguas (LWJGL 2, ≤ 1.12): se escribe al crear la ventana.
pub const LEGACY_WINDOW_OPENED_MARK: &str = "LWJGL Version:";
/// Alfa y beta no escriben la de LWJGL; esta es del adaptador de Mojang, con la ventana ya creada.
pub const OLDEST_WINDOW_OPENED_MARK: &str = "Setting gameDir to:";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameExit {
    /// `None` si el sistema no da código (proceso terminado por una señal).
    pub code: Option<i32>,
    pub success: bool,
    /// Últimas líneas de salida (sin tokens: la cuenta es offline).
    pub last_lines: Vec<String>,
}

pub struct GameProcess {
    child: Child,
    lines: Arc<Mutex<VecDeque<String>>>,
    readers: Vec<JoinHandle<()>>,
    window_opened: Arc<Mutex<Option<Instant>>>,
}

impl GameProcess {
    /// Inicia el proceso. La salida va a `logs/kero-launch-output.log` de la instancia.
    pub fn spawn(spec: &LaunchSpec) -> Result<Self, McError> {
        fs::create_dir_all(spec.cwd.join("logs"))
            .map_err(|e| McError::io("No se pudo crear la carpeta de la instancia", &e))?;
        let log = Arc::new(Mutex::new(
            fs::File::create(spec.cwd.join("logs").join(OUTPUT_LOG)).ok(),
        ));
        let mut cmd = Command::new(&spec.program);
        cmd.args(&spec.args)
            .current_dir(&spec.cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| {
            McError::new(
                McErrorCode::LaunchFailed,
                format!("No se pudo iniciar Java ({}): {e}", spec.program.display()),
            )
        })?;
        let lines = Arc::new(Mutex::new(VecDeque::with_capacity(KEPT_LINES)));
        let window_opened = Arc::new(Mutex::new(None));
        let mut readers = Vec::new();
        if let Some(out) = child.stdout.take() {
            readers.push(reader(
                out,
                lines.clone(),
                log.clone(),
                window_opened.clone(),
            ));
        }
        if let Some(err) = child.stderr.take() {
            readers.push(reader(err, lines.clone(), log, window_opened.clone()));
        }
        Ok(Self {
            child,
            lines,
            readers,
            window_opened,
        })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Cuándo apareció [`WINDOW_OPENED_MARK`] en la salida (`None` si aún no). Tras
    /// [`Self::try_exit`] o [`Self::wait`] ya se leyó toda la salida, así que el valor es final.
    pub fn window_opened_at(&self) -> Option<Instant> {
        *self.window_opened.lock().unwrap()
    }

    /// Cierra el juego a la fuerza (botón «Cerrar Minecraft» de Next).
    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }

    /// `Some` si ya terminó.
    pub fn try_exit(&mut self) -> Option<GameExit> {
        match self.child.try_wait() {
            Ok(Some(status)) => Some(self.finish(status.code(), status.success())),
            Ok(None) => None,
            Err(_) => Some(self.finish(None, false)),
        }
    }

    /// Espera a que el juego se cierre.
    pub fn wait(mut self) -> GameExit {
        match self.child.wait() {
            Ok(status) => self.finish(status.code(), status.success()),
            Err(_) => self.finish(None, false),
        }
    }

    fn finish(&mut self, code: Option<i32>, success: bool) -> GameExit {
        for r in self.readers.drain(..) {
            let _ = r.join();
        }
        GameExit {
            code,
            success,
            last_lines: self.lines.lock().unwrap().iter().cloned().collect(),
        }
    }
}

fn reader<R: Read + Send + 'static>(
    stream: R,
    lines: Arc<Mutex<VecDeque<String>>>,
    log: Arc<Mutex<Option<fs::File>>>,
    window_opened: Arc<Mutex<Option<Instant>>>,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let mut r = BufReader::new(stream);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match r.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
            let line = String::from_utf8_lossy(&buf).trim_end().to_owned();
            if [WINDOW_OPENED_MARK, LEGACY_WINDOW_OPENED_MARK, OLDEST_WINDOW_OPENED_MARK]
                .iter()
                .any(|m| line.contains(m))
            {
                window_opened
                    .lock()
                    .unwrap()
                    .get_or_insert_with(Instant::now);
            }
            if let Some(f) = log.lock().unwrap().as_mut() {
                let _ = writeln!(f, "{line}");
            }
            let mut l = lines.lock().unwrap();
            if l.len() == KEPT_LINES {
                l.pop_front();
            }
            l.push_back(line.chars().take(500).collect());
        }
    })
}

/// Ruta del registro de salida de una instancia.
pub fn output_log(game_dir: &Path) -> std::path::PathBuf {
    game_dir.join("logs").join(OUTPUT_LOG)
}
