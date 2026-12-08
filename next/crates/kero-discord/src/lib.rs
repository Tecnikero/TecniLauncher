//! Discord Rich Presence como `DiscordRpcService` del WPF: misma aplicación de Discord, mismo
//! texto e imagen. Habla con Discord por su canal local (`discord-ipc-N`: tubería con nombre en
//! Windows, socket Unix en Linux y macOS). Si Discord no está abierto, se reintenta en segundo
//! plano; nunca bloquea a quien llama ni muestra errores.

use std::io::{Read, Write};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

/// Aplicación de Discord del launcher (la del WPF).
pub const APP_ID: &str = "1495130192572580012";
const RETRY: Duration = Duration::from_secs(15);

/// Lo que se muestra en el perfil de Discord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Presence {
    pub details: String,
    pub state: String,
}

enum Msg {
    Enabled(bool),
    Set(Presence),
}

/// Cliente en segundo plano. Al soltarlo, el hilo termina y Discord borra la presencia.
pub struct DiscordRpc {
    tx: Sender<Msg>,
}

impl DiscordRpc {
    pub fn start() -> Self {
        let (tx, rx) = channel::<Msg>();
        std::thread::spawn(move || {
            let mut enabled = false;
            let mut want: Option<Presence> = None;
            let mut sent: Option<Presence> = None;
            let mut since = now();
            let mut conn: Option<Conn> = None;
            loop {
                match rx.recv_timeout(RETRY) {
                    Ok(Msg::Enabled(e)) => enabled = e,
                    Ok(Msg::Set(p)) => {
                        if want.as_ref() != Some(&p) {
                            // Como `Timestamps.Now` del WPF: el contador empieza al cambiar.
                            since = now();
                            want = Some(p);
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                if !enabled {
                    if let Some(mut c) = conn.take() {
                        let _ = c.activity(None, since);
                    }
                    sent = None;
                    continue;
                }
                if conn.is_none() {
                    conn = Conn::open();
                    sent = None;
                }
                if let (Some(c), Some(p)) = (conn.as_mut(), want.as_ref()) {
                    if sent.as_ref() != Some(p) {
                        if c.activity(Some(p), since).is_ok() {
                            sent = Some(p.clone());
                        } else {
                            conn = None;
                        }
                    }
                }
            }
        });
        Self { tx }
    }

    /// Ajustes › «Discord Rich Presence».
    pub fn set_enabled(&self, enabled: bool) {
        let _ = self.tx.send(Msg::Enabled(enabled));
    }

    pub fn set(&self, presence: Presence) {
        let _ = self.tx.send(Msg::Set(presence));
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(windows)]
type Pipe = std::fs::File;
#[cfg(unix)]
type Pipe = std::os::unix::net::UnixStream;

struct Conn {
    pipe: Pipe,
    nonce: u64,
}

#[cfg(windows)]
fn connect(i: u8) -> Option<Pipe> {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(format!(r"\\.\pipe\discord-ipc-{i}"))
        .ok()
}

#[cfg(unix)]
fn connect(i: u8) -> Option<Pipe> {
    let mut dirs: Vec<std::path::PathBuf> = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
        .iter()
        .filter_map(|k| std::env::var_os(k).map(Into::into))
        .collect();
    dirs.push("/tmp".into());
    let s = dirs.iter().find_map(|d| {
        std::os::unix::net::UnixStream::connect(d.join(format!("discord-ipc-{i}"))).ok()
    })?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    Some(s)
}

/// Marco del protocolo: código y longitud (u32 little-endian) y el JSON.
pub fn frame(op: u32, body: &Value) -> Vec<u8> {
    let data = body.to_string().into_bytes();
    let mut out = Vec::with_capacity(8 + data.len());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// Cuerpo de `SET_ACTIVITY` igual que el del WPF (imagen `tecnilogo`, texto «KeroLauncher»).
pub fn activity_body(p: Option<&Presence>, since: u64, pid: u32, nonce: u64) -> Value {
    let activity = p.map(|p| {
        json!({
            "details": p.details,
            "state": p.state,
            "assets": {"large_image": "tecnilogo", "large_text": "KeroLauncher"},
            "timestamps": {"start": since},
        })
    });
    json!({
        "cmd": "SET_ACTIVITY",
        "args": {"pid": pid, "activity": activity},
        "nonce": nonce.to_string(),
    })
}

impl Conn {
    fn open() -> Option<Self> {
        let pipe = (0..10).find_map(connect)?;
        let mut c = Conn { pipe, nonce: 0 };
        c.send(0, &json!({"v": 1, "client_id": APP_ID})).ok()?;
        c.read().ok()?; // READY
        Some(c)
    }

    fn send(&mut self, op: u32, body: &Value) -> std::io::Result<()> {
        self.pipe.write_all(&frame(op, body))?;
        self.pipe.flush()
    }

    fn read(&mut self) -> std::io::Result<Value> {
        let mut head = [0u8; 8];
        self.pipe.read_exact(&mut head)?;
        let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        if len > 64 * 1024 {
            return Err(std::io::Error::other(
                "respuesta de Discord demasiado grande",
            ));
        }
        let mut data = vec![0u8; len];
        self.pipe.read_exact(&mut data)?;
        serde_json::from_slice(&data).map_err(std::io::Error::other)
    }

    fn activity(&mut self, p: Option<&Presence>, since: u64) -> std::io::Result<()> {
        self.nonce += 1;
        let body = activity_body(p, since, std::process::id(), self.nonce);
        self.send(1, &body)?;
        let reply = self.read()?;
        if reply.get("evt").and_then(Value::as_str) == Some("ERROR") {
            return Err(std::io::Error::other("Discord rechazó la presencia"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_and_activity_match_the_protocol() {
        let f = frame(0, &json!({"v": 1}));
        assert_eq!(&f[..4], &0u32.to_le_bytes());
        assert_eq!(
            u32::from_le_bytes([f[4], f[5], f[6], f[7]]) as usize,
            f.len() - 8
        );
        let p = Presence {
            details: "Jugando a Survival".into(),
            state: "Versión 1.21.1".into(),
        };
        let b = activity_body(Some(&p), 100, 7, 3);
        assert_eq!(b["cmd"], "SET_ACTIVITY");
        assert_eq!(b["args"]["pid"], 7);
        assert_eq!(b["args"]["activity"]["details"], "Jugando a Survival");
        assert_eq!(b["args"]["activity"]["assets"]["large_image"], "tecnilogo");
        assert_eq!(b["args"]["activity"]["timestamps"]["start"], 100);
        assert!(activity_body(None, 0, 7, 4)["args"]["activity"].is_null());
    }
}
