//! Mundos de amigos P2P v1 (MVP). Ver `docs/architecture/kero-next-mundos-p2p.md`.
//!
//! - Túnel QUIC cifrado de iroh. Primero directo (LAN, IP pública, UPnP/PCP/NAT-PMP, hole
//!   punching); si no se puede, por los **relays públicos de n0** (solo ven tráfico cifrado).
//!   Sin el servicio de direcciones de n0 (pkarr/DNS): el relay del anfitrión va en la invitación.
//! - Otra red: la invitación se calcula de nuevo cada vez que se pide (relay y direcciones del
//!   momento), así que una invitación nueva siempre trae cómo llegar aunque al compartir aún no
//!   hubiera relay o el router tardara en abrir el puerto. Se puede compilar con un relay propio
//!   (`KERO_RELAY_URL`, ver `next/infra/iroh-relay`); sin él, solo los de n0.
//! - El anfitrión solo reenvía a `127.0.0.1:<puerto LAN de Minecraft>`. Ningún otro puerto.
//! - Cada invitado se presenta con el secreto de la invitación; iroh autentica la clave pública
//!   de ambos extremos (TLS con clave cruda), y el invitado comprueba que habla con el anfitrión
//!   de la invitación. El anfitrión puede expulsar y bloquear claves.
//! - El invitado abre un puerto local (`127.0.0.1`) y Minecraft se conecta ahí.

use std::collections::{BTreeMap, HashSet};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iroh::endpoint::{presets, Connection, RelayMode};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayUrl, TransportAddr};
use serde::Serialize;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};

pub const ALPN: &[u8] = b"kerolauncher/world/1";
const PREFIX: &str = "kero-world:1;";
const MAX_GUESTS: usize = 8;
const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// Espera máxima a que el endpoint tenga su relay listo.
const RELAY_TIMEOUT: Duration = Duration::from_secs(6);
/// Relays públicos de n0. Las pruebas normales no salen a internet.
const USE_RELAY: bool = !cfg!(test);
/// Dominio de los relays de n0; en la invitación solo va la primera parte (`euc1-1`).
const N0_RELAY_DOMAIN: &str = ".relay.n0.iroh.link.";
/// Relay propio de TecniStudio (`iroh-relay`), si esta compilación lo trae:
/// `KERO_RELAY_URL=https://relay.ejemplo.com` al compilar. Sin él, solo los de n0.
const OWN_RELAY: Option<&str> = option_env!("KERO_RELAY_URL");
/// Código del relay propio en la invitación. Next 0.1.7 y anteriores no lo conocen.
const OWN_RELAY_CODE: &str = "kero";
/// Cerrado por el anfitrión (expulsión).
const CODE_KICKED: u32 = 4;
/// Rechazado (secreto malo, lleno, bloqueado).
const CODE_DENIED: u32 = 3;

/// Dirección con el nombre del anfitrión: `<nombre>.mundo.tecnistudio.online`. En el DNS, el
/// comodín `*.mundo` apunta a `127.0.0.1`: es otro nombre para el túnel local, no una IP pública.
const WORLD_DOMAIN: &str = "mundo.tecnistudio.online";
/// Puerto normal de Minecraft: con él la dirección no necesita número.
const MC_PORT: u16 = 25565;
const DNS_TIMEOUT: Duration = Duration::from_secs(2);

fn err(m: impl Into<String>) -> String {
    m.into()
}

// --- Invitación -----------------------------------------------------------------------------------

/// Lo que el anfitrión comparte con un amigo (por el chat). Sirve solo mientras el mundo está
/// abierto: el secreto cambia en cada sesión.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    pub host: EndpointId,
    pub secret: [u8; 16],
    pub version: String,
    pub loader: String,
    pub addrs: Vec<SocketAddr>,
    /// Cuenta del anfitrión: `microsoft`, `tecnistudio` u `offline` (vacío en invitaciones viejas).
    pub account: String,
    /// Relay de n0 del anfitrión (`euc1-1`); vacío si no tiene.
    pub relay: String,
}

/// Nombre del servidor con punto final (`euc1-1.relay.n0.iroh.link.`).
fn host_dot(url: &RelayUrl) -> Option<String> {
    let h = url.host_str()?;
    Some(if h.ends_with('.') { h.to_string() } else { format!("{h}.") })
}

/// Relay propio de esta compilación, si lo tiene y la URL es válida.
fn own_relay() -> Option<RelayUrl> {
    parse_relay(OWN_RELAY?)
}

/// Solo `https://` con nombre de servidor (sin IP suelta ni usuario).
fn parse_relay(text: &str) -> Option<RelayUrl> {
    let url: RelayUrl = text.trim().parse().ok()?;
    let ok = url.scheme() == "https" && url.username().is_empty() && url.domain().is_some();
    ok.then_some(url)
}

/// Relays que usa Next: los de n0 y, si lo hay, el propio.
fn relay_mode() -> RelayMode {
    if !USE_RELAY {
        return RelayMode::Disabled;
    }
    relay_mode_with(own_relay())
}

fn relay_mode_with(own: Option<RelayUrl>) -> RelayMode {
    match own {
        Some(own) => {
            let n0: Vec<RelayUrl> = RelayMode::Default.relay_map().urls();
            RelayMode::custom(n0.into_iter().chain([own]))
        }
        None => RelayMode::Default,
    }
}

/// Código corto del relay (`euc1-1`, o `kero` para el propio) si es uno de los conocidos.
fn relay_code(url: &RelayUrl) -> Option<String> {
    relay_code_with(url, own_relay().as_ref())
}

fn relay_code_with(url: &RelayUrl, own: Option<&RelayUrl>) -> Option<String> {
    let host = host_dot(url)?;
    if own.and_then(host_dot).as_deref() == Some(host.as_str()) {
        return Some(OWN_RELAY_CODE.into());
    }
    let code = host.strip_suffix(N0_RELAY_DOMAIN)?;
    relay_url(code).map(|_| code.to_string())
}

/// URL del relay a partir del código; solo se aceptan los de n0 y el propio de esta compilación.
fn relay_url(code: &str) -> Option<RelayUrl> {
    relay_url_with(code, own_relay())
}

fn relay_url_with(code: &str, own: Option<RelayUrl>) -> Option<RelayUrl> {
    if !clean(code) {
        return None;
    }
    if code == OWN_RELAY_CODE {
        return own;
    }
    let want = format!("{code}{N0_RELAY_DOMAIN}");
    RelayMode::Default
        .relay_map()
        .urls::<Vec<RelayUrl>>()
        .into_iter()
        .find(|u| host_dot(u).as_deref() == Some(want.as_str()))
}

/// Nombre de la cuenta en uso para la invitación.
pub fn account_id(a: crate::accounts::Active) -> &'static str {
    use crate::accounts::Active;
    match a {
        Active::Microsoft => "microsoft",
        Active::Tecnistudio => "tecnistudio",
        Active::Offline => "offline",
    }
}

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
}

fn clean(s: &str) -> bool {
    !s.is_empty() && s.len() <= 32 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

impl Invite {
    pub fn encode(&self) -> String {
        use base64::Engine;
        let addrs: Vec<String> = self.addrs.iter().map(|a| a.to_string()).collect();
        format!(
            "{PREFIX}{};{};{};{};{};{};{}",
            self.host,
            b64().encode(self.secret),
            self.version,
            self.loader,
            addrs.join(","),
            self.account,
            self.relay
        )
    }

    pub fn decode(text: &str) -> Result<Self, String> {
        use base64::Engine;
        let bad = || err("La invitación no es válida.");
        let rest = text.trim().strip_prefix(PREFIX).ok_or_else(bad)?;
        let parts: Vec<&str> = rest.split(';').collect();
        // 0.1.1 no mandaba la cuenta; 0.1.2, el relay.
        let (id, secret, version, loader, addrs, account, relay) = match parts[..] {
            [i, s, v, l, a] => (i, s, v, l, a, "", ""),
            [i, s, v, l, a, c] => (i, s, v, l, a, c, ""),
            [i, s, v, l, a, c, r] => (i, s, v, l, a, c, r),
            _ => return Err(bad()),
        };
        // Un relay que este Next no conoce (de una versión más nueva) no se usa, pero la invitación
        // vale: se intenta por las direcciones directas y, si no, se explica por qué no se pudo.
        if (!account.is_empty() && !clean(account)) || (!relay.is_empty() && !clean(relay)) {
            return Err(bad());
        }
        let host: EndpointId = id.parse().map_err(|_| bad())?;
        let secret: [u8; 16] = b64()
            .decode(secret)
            .ok()
            .and_then(|v| v.try_into().ok())
            .ok_or_else(bad)?;
        if !clean(version) || !clean(loader) {
            return Err(bad());
        }
        let addrs: Vec<SocketAddr> = addrs
            .split(',')
            .filter(|a| !a.is_empty())
            .take(16)
            .map(|a| a.parse().map_err(|_| bad()))
            .collect::<Result<_, _>>()?;
        if addrs.is_empty() && relay.is_empty() {
            return Err(bad());
        }
        Ok(Self {
            host,
            secret,
            version: version.into(),
            loader: loader.into(),
            addrs,
            account: account.into(),
            relay: relay.into(),
        })
    }
}

// --- Detección del puerto LAN ------------------------------------------------------------------------

/// Último puerto LAN abierto en el registro del juego, si sigue abierto.
/// Vanilla: `Started serving on 51234`; el chat: `Local game hosted on port 51234`.
#[cfg(test)]
fn lan_port_from_log(log: &str) -> Option<u16> {
    lan_update(WorldState::default(), log).port
}

/// Lo que se sabe del mundo del jugador por el registro del juego.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct WorldState {
    /// Dentro de un mundo de un jugador (servidor integrado en marcha).
    pub in_world: bool,
    /// Puerto LAN si el mundo está abierto en LAN.
    pub port: Option<u16>,
}

/// Minecraft 1.12 y anteriores: «Started on 51234». El texto es muy corto: solo vale si es el
/// mensaje entero, para que no lo active alguien escribiéndolo en el chat.
fn old_lan_port(line: &str) -> Option<u16> {
    let i = line.find("Started on ")?;
    if !line[..i].ends_with("CDATA[") && !line[..i].ends_with("]: ") {
        return None;
    }
    let rest = line[i + "Started on ".len()..].trim_end();
    rest.split("]]>").next()?.parse().ok().filter(|p| *p > 0)
}

/// Aplica las líneas nuevas del registro al estado que ya se sabía.
fn lan_update(mut st: WorldState, log: &str) -> WorldState {
    for line in log.lines() {
        if line.contains("Starting integrated minecraft server") {
            st = WorldState { in_world: true, port: None };
        }
        // Viejas: «Started serving on»; chat: «Local game hosted on port»;
        // nuevas (26.x): «Published LAN server on port».
        for key in ["Started serving on ", "Local game hosted on port ", "Published LAN server on port "] {
            if let Some(i) = line.find(key) {
                let digits: String = line[i + key.len()..].chars().take_while(char::is_ascii_digit).collect();
                if let Ok(p) = digits.parse::<u16>() {
                    if p > 0 {
                        st = WorldState { in_world: true, port: Some(p) };
                    }
                }
            }
        }
        if let Some(p) = old_lan_port(line) {
            st = WorldState { in_world: true, port: Some(p) };
        }
        if line.contains("Stopping server") {
            st = WorldState::default();
        }
    }
    st
}

// --- Copia de bytes entre TCP y QUIC -------------------------------------------------------------------

async fn pipe(tcp: TcpStream, mut send: iroh::endpoint::SendStream, mut recv: iroh::endpoint::RecvStream) {
    let _ = tcp.set_nodelay(true);
    let (mut r, mut w) = tcp.into_split();
    let up = async {
        let _ = tokio::io::copy(&mut r, &mut send).await;
        let _ = send.finish();
    };
    let down = async {
        let _ = tokio::io::copy(&mut recv, &mut w).await;
        let _ = w.shutdown().await;
    };
    tokio::join!(up, down);
}

async fn endpoint(host: bool) -> Result<Endpoint, String> {
    // Minimal: sin el servicio de direcciones de n0. Relays: los de n0 (y el propio, si hay).
    let mut b = Endpoint::builder(presets::Minimal).relay_mode(relay_mode());
    if host {
        b = b.alpns(vec![ALPN.to_vec()]);
    }
    b.bind().await.map_err(|e| err(format!("No se pudo abrir la conexión P2P: {e}")))
}

/// Espera a tener relay (si se usan), como mucho [`RELAY_TIMEOUT`]. Con relay, iroh también sabe
/// su IP pública y puede coordinar el hole punching.
async fn wait_online(ep: &Endpoint) {
    if USE_RELAY {
        let _ = tokio::time::timeout(RELAY_TIMEOUT, ep.online()).await;
    }
}

/// Código del relay de casa ahora mismo (vacío si no hay o no es uno conocido).
fn current_relay(ep: &Endpoint) -> String {
    ep.addr()
        .addrs
        .iter()
        .find_map(|a| match a {
            TransportAddr::Relay(u) => relay_code(u),
            _ => None,
        })
        .unwrap_or_default()
}

fn direct_addrs(ep: &Endpoint) -> Vec<SocketAddr> {
    ep.addr()
        .addrs
        .iter()
        .filter_map(|a| match a {
            TransportAddr::Ip(s) => Some(*s),
            _ => None,
        })
        .collect()
}

// --- Anfitrión ---------------------------------------------------------------------------------------

#[derive(Default)]
struct LanScan {
    /// Partida (pid) de la que es `state`. Cada partida empieza un registro nuevo en la misma ruta.
    pid: u32,
    path: Option<PathBuf>,
    offset: u64,
    /// Última línea a medias (se completa en la siguiente lectura).
    carry: String,
    state: WorldState,
}

impl LanScan {
    /// Igual que [`Self::update`], olvidando lo leído si la partida es otra.
    fn update_run(&mut self, pid: u32, path: &Path) -> Option<WorldState> {
        if self.pid != pid {
            *self = Self { pid, ..Self::default() };
        }
        self.update(path)
    }

    /// Lee solo lo añadido al registro desde la última vez (o todo si cambió de archivo).
    fn update(&mut self, path: &Path) -> Option<WorldState> {
        use std::io::{Read, Seek, SeekFrom};
        let len = std::fs::metadata(path).ok()?.len();
        if self.path.as_deref() != Some(path) || len < self.offset {
            *self = Self { pid: self.pid, path: Some(path.to_path_buf()), ..Self::default() };
        }
        if len > self.offset {
            let mut f = std::fs::File::open(path).ok()?;
            f.seek(SeekFrom::Start(self.offset)).ok()?;
            let mut buf = Vec::with_capacity((len - self.offset) as usize);
            f.take(len - self.offset).read_to_end(&mut buf).ok()?;
            self.offset += buf.len() as u64;
            let text = std::mem::take(&mut self.carry) + &String::from_utf8_lossy(&buf);
            let (done, rest) = match text.rfind('\n') {
                Some(i) => text.split_at(i + 1),
                None => ("", text.as_str()),
            };
            self.state = lan_update(self.state, done);
            self.carry = rest.to_string();
        }
        Some(self.state)
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GuestView {
    pub id: String,
    pub name: String,
    /// Ruta hasta ese invitado: `direct`, `relay` o `unknown` (ver [`PathInfo`]).
    pub path: String,
    /// Ping en milisegundos por esa ruta, si se sabe.
    pub rtt_ms: Option<u32>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct HostView {
    pub port: u16,
    pub invite: String,
    pub addrs: Vec<String>,
    pub guests: Vec<GuestView>,
    /// `internet`: la invitación trae relay o una IP pública, sirve desde otra red.
    /// `lan`: solo direcciones de la red de casa; un amigo de otra red no podrá entrar.
    pub reach: String,
}

/// Ruta que usa una conexión ahora mismo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathInfo {
    /// `direct` (IP a IP: misma red, UPnP o hole punching), `relay` (por el relay) o `unknown`.
    pub kind: &'static str,
    pub rtt_ms: Option<u32>,
}

/// La ruta elegida para enviar datos; si aún no hay una elegida, `unknown`.
fn path_info(conn: &Connection) -> PathInfo {
    let paths = conn.paths();
    let Some(p) = paths.iter().find(|p| p.is_selected()) else {
        return PathInfo { kind: "unknown", rtt_ms: None };
    };
    let kind = if p.is_relay() {
        "relay"
    } else if p.is_ip() {
        "direct"
    } else {
        "unknown"
    };
    let rtt = p.rtt().as_millis();
    PathInfo { kind, rtt_ms: (rtt > 0).then(|| rtt.min(u128::from(u32::MAX)) as u32) }
}

/// ¿Sirve solo dentro de la misma casa? Privada, de enlace local, CGNAT (100.64/10) o el propio PC.
fn only_local(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(v) => {
            let [a, b, ..] = v.octets();
            v.is_private() || v.is_loopback() || v.is_link_local() || v.is_unspecified() || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(v) => {
            let first = v.segments()[0];
            v.is_loopback() || v.is_unspecified() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
        }
    }
}

/// `internet` si la invitación trae relay o alguna IP pública; si no, `lan`.
fn reach(inv: &Invite) -> &'static str {
    if !inv.relay.is_empty() || inv.addrs.iter().any(|a| !only_local(a.ip())) {
        "internet"
    } else {
        "lan"
    }
}

struct Guest {
    name: String,
    conn: Connection,
}

pub struct Host {
    ep: Endpoint,
    port: u16,
    /// Todo menos el secreto, que puede cambiar (ver `secret`).
    invite: Invite,
    /// Secreto que vale ahora. Cambia al expulsar. Se toma siempre después de `guests`.
    secret: Arc<Mutex<[u8; 16]>>,
    guests: Arc<Mutex<BTreeMap<EndpointId, Guest>>>,
    banned: Arc<Mutex<HashSet<EndpointId>>>,
}

impl Host {
    pub async fn start(port: u16, version: &str, loader: &str, account: &str) -> Result<Self, String> {
        let ep = endpoint(true).await?;
        // Da tiempo a que el router conceda el puerto (UPnP/PCP/NAT-PMP) y a tener relay. Si tarda
        // más, no pasa nada: cada invitación se calcula de nuevo con lo que haya en ese momento.
        tokio::join!(wait_online(&ep), tokio::time::sleep(Duration::from_millis(1500)));
        let relay = current_relay(&ep);
        let mut secret = [0u8; 16];
        getrandom(&mut secret)?;
        let invite = Invite {
            host: ep.id(),
            secret,
            version: if clean(version) { version.into() } else { "?".into() },
            loader: if clean(loader) { loader.into() } else { "vanilla".into() },
            addrs: direct_addrs(&ep),
            account: account.into(),
            relay,
        };
        let mut invite = invite;
        fit_in_chat(&mut invite);
        if invite.addrs.is_empty() && invite.relay.is_empty() {
            return Err(err("No hay ninguna red disponible para compartir el mundo."));
        }
        let host = Self {
            ep: ep.clone(),
            port,
            invite,
            secret: Arc::new(Mutex::new(secret)),
            guests: Arc::default(),
            banned: Arc::default(),
        };
        let (guests, banned, secret, port) = (host.guests.clone(), host.banned.clone(), host.secret.clone(), port);
        tokio::spawn(async move {
            while let Some(incoming) = ep.accept().await {
                let (guests, banned, secret) = (guests.clone(), banned.clone(), secret.clone());
                tokio::spawn(async move {
                    let Ok(conn) = incoming.await else { return };
                    serve_guest(conn, guests, banned, secret, port).await;
                });
            }
        });
        Ok(host)
    }

    /// Invitación con lo que se sabe ahora: el secreto vigente, el relay de casa de este momento
    /// (puede llegar o cambiar después de compartir) y las direcciones directas actuales (la IP
    /// pública y el puerto del router pueden aparecer más tarde). Si ahora no hay nada, se queda lo
    /// de antes.
    fn live_invite(&self) -> Invite {
        let secret = *self.secret.lock().unwrap();
        let mut inv = Invite { secret, ..self.invite.clone() };
        let relay = current_relay(&self.ep);
        if !relay.is_empty() {
            inv.relay = relay;
        }
        let addrs = direct_addrs(&self.ep);
        if !addrs.is_empty() {
            inv.addrs = addrs;
        }
        fit_in_chat(&mut inv);
        inv
    }

    pub fn view(&self) -> HostView {
        let invite = self.live_invite();
        let guests = self.guests.lock().unwrap();
        HostView {
            port: self.port,
            invite: invite.encode(),
            addrs: invite.addrs.iter().map(|a| a.to_string()).collect(),
            guests: guests
                .iter()
                .map(|(id, g)| {
                    let p = path_info(&g.conn);
                    GuestView { id: id.to_string(), name: g.name.clone(), path: p.kind.into(), rtt_ms: p.rtt_ms }
                })
                .collect(),
            reach: reach(&invite).into(),
        }
    }

    /// Expulsa a un invitado y anula las invitaciones ya enviadas. Bloquear su clave no basta:
    /// cada conexión estrena una. Los demás que ya están dentro siguen jugando.
    pub fn kick(&self, id: &str) -> Result<(), String> {
        let Ok(id) = id.parse::<EndpointId>() else { return Ok(()) };
        self.banned.lock().unwrap().insert(id);
        let mut fresh = [0u8; 16];
        let renewed = getrandom(&mut fresh);
        let mut guests = self.guests.lock().unwrap();
        if renewed.is_ok() {
            *self.secret.lock().unwrap() = fresh;
        }
        if let Some(g) = guests.remove(&id) {
            g.conn.close(CODE_KICKED.into(), b"expulsado");
        }
        renewed
    }

    pub async fn stop(self) {
        for (_, g) in std::mem::take(&mut *self.guests.lock().unwrap()) {
            g.conn.close(0u32.into(), b"cerrado");
        }
        self.ep.close().await;
    }
}

/// El chat admite 500 caracteres: primero IPv4, luego IPv6, hasta que quepa.
fn fit_in_chat(inv: &mut Invite) {
    inv.addrs.sort_by_key(|a| (a.is_ipv6(), a.ip().is_loopback()));
    inv.addrs.retain(|a| !a.ip().is_loopback() && !a.ip().is_unspecified());
    while inv.encode().len() > 480 && inv.addrs.len() > 1 {
        inv.addrs.pop();
    }
}

fn getrandom(buf: &mut [u8]) -> Result<(), String> {
    use p256::elliptic_curve::rand_core::{OsRng, RngCore};
    OsRng.try_fill_bytes(buf).map_err(|_| err("No se pudo generar la invitación."))
}

/// Saludo: [16 bytes secreto][1 byte largo][nombre UTF-8]. Respuesta: 1 = ok, 0 = no.
async fn serve_guest(
    conn: Connection,
    guests: Arc<Mutex<BTreeMap<EndpointId, Guest>>>,
    banned: Arc<Mutex<HashSet<EndpointId>>>,
    secret: Arc<Mutex<[u8; 16]>>,
    port: u16,
) {
    let id = conn.remote_id();
    let deny = |c: &Connection| c.close(CODE_DENIED.into(), b"denegado");
    if banned.lock().unwrap().contains(&id) {
        return deny(&conn);
    }
    let hello = async {
        let (send, mut recv) = conn.accept_bi().await.ok()?;
        let mut got = [0u8; 16];
        recv.read_exact(&mut got).await.ok()?;
        let mut len = [0u8; 1];
        recv.read_exact(&mut len).await.ok()?;
        let mut name = vec![0u8; usize::from(len[0]).min(32)];
        recv.read_exact(&mut name).await.ok()?;
        let name: String = String::from_utf8_lossy(&name)
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .take(16)
            .collect();
        Some((got, name, send))
    };
    let Ok(Some((got, name, mut send))) = tokio::time::timeout(HELLO_TIMEOUT, hello).await else {
        return deny(&conn);
    };
    let admitted = {
        let mut g = guests.lock().unwrap();
        // Con `guests` tomado, una expulsión no se cuela entre comprobar y admitir.
        // Comparación en tiempo constante.
        let now = *secret.lock().unwrap();
        let ok = got.iter().zip(now.iter()).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0;
        let room = g.len() < MAX_GUESTS || g.contains_key(&id);
        if ok && room {
            g.insert(id, Guest { name: if name.is_empty() { "?".into() } else { name }, conn: conn.clone() });
        }
        ok && room
    };
    if !admitted {
        let _ = send.write_all(&[0]).await;
        return deny(&conn);
    }
    let _ = send.write_all(&[1]).await;
    let _ = send.finish();
    // Cada stream bidireccional es una conexión TCP al puerto LAN local. Nada más.
    while let Ok((s, r)) = conn.accept_bi().await {
        if banned.lock().unwrap().contains(&id) {
            break;
        }
        tokio::spawn(async move {
            if let Ok(tcp) = TcpStream::connect(("127.0.0.1", port)).await {
                pipe(tcp, s, r).await;
            }
        });
    }
    let mut g = guests.lock().unwrap();
    if g.get(&id).is_some_and(|x| x.conn.stable_id() == conn.stable_id()) {
        g.remove(&id);
    }
}

// --- Invitado ----------------------------------------------------------------------------------------

/// `<nombre>.mundo.tecnistudio.online`, o `None` si el nombre no sirve para una dirección.
fn world_host_name(name: &str) -> Option<String> {
    let label = name.trim().to_ascii_lowercase().replace('_', "-");
    let label = label.trim_matches('-');
    let ok = (1..=32).contains(&label.len())
        && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    ok.then(|| format!("{label}.{WORLD_DOMAIN}"))
}

/// ¿El nombre lleva a este PC? Si el DNS falla, el router lo bloquea o apunta a otro sitio, no se usa.
async fn points_here(host: &str) -> bool {
    match tokio::time::timeout(DNS_TIMEOUT, tokio::net::lookup_host((host, MC_PORT))).await {
        Ok(Ok(found)) => {
            let found: Vec<SocketAddr> = found.collect();
            !found.is_empty() && found.iter().all(|a| a.ip() == std::net::Ipv4Addr::LOCALHOST)
        }
        _ => false,
    }
}

/// Puerto local del túnel: el normal de Minecraft si está libre. Windows deja abrirlo aunque ya haya
/// un servidor en todas las interfaces, así que primero se mira si alguien contesta.
async fn local_listener() -> std::io::Result<TcpListener> {
    let here = ("127.0.0.1", MC_PORT);
    let wait = Duration::from_millis(300);
    let used = matches!(tokio::time::timeout(wait, TcpStream::connect(here)).await, Ok(Ok(_)));
    if !used {
        if let Ok(l) = TcpListener::bind(here).await {
            return Ok(l);
        }
    }
    TcpListener::bind(("127.0.0.1", 0)).await
}

/// Dirección para mostrar: sin el puerto si es el normal de Minecraft.
fn short_address(address: &str) -> String {
    address.strip_suffix(&format!(":{MC_PORT}")).unwrap_or(address).to_owned()
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct JoinView {
    /// Dirección para Minecraft: `<nombre>.mundo.tecnistudio.online:<puerto>` o `127.0.0.1:<puerto>`.
    pub address: String,
    /// La misma, para mostrarla.
    pub shown_address: String,
    pub version: String,
    pub loader: String,
    /// `direct` (IP a IP), `relay` (por el relay, más lento) o `unknown` si aún no se sabe.
    pub path: String,
    /// Ping hasta el anfitrión en milisegundos, si se sabe.
    pub rtt_ms: Option<u32>,
    /// Cuenta del anfitrión (vacío si no se sabe).
    pub host_account: String,
    /// Tu cuenta en uso ahora.
    pub my_account: String,
}

pub struct Join {
    ep: Endpoint,
    conn: Connection,
    view: JoinView,
}

impl Join {
    pub async fn start(invite: &Invite, my_name: &str) -> Result<Self, String> {
        let ep = endpoint(false).await?;
        // Con su propio relay listo, iroh sabe la IP pública de este lado y el anfitrión puede
        // contestar al hole punching. Sin esperar, el primer intento suele ir solo por el relay.
        wait_online(&ep).await;
        let relay = relay_url(&invite.relay).filter(|_| USE_RELAY).map(TransportAddr::Relay);
        let addr = EndpointAddr::from_parts(
            invite.host,
            invite.addrs.iter().map(|a| TransportAddr::Ip(*a)).chain(relay),
        );
        let no_route = || err(no_route_reason(invite));
        let conn = tokio::time::timeout(CONNECT_TIMEOUT, ep.connect(addr, ALPN))
            .await
            .map_err(|_| no_route())?
            .map_err(|_| no_route())?;
        // iroh ya comprobó la clave: es el anfitrión de la invitación.
        if conn.remote_id() != invite.host {
            return Err(err("El anfitrión no coincide con la invitación."));
        }
        let (mut send, mut recv) = conn.open_bi().await.map_err(|_| err(NO_ROUTE))?;
        let name: Vec<u8> = my_name.bytes().take(16).collect();
        let mut hello = invite.secret.to_vec();
        hello.push(name.len() as u8);
        hello.extend(name);
        send.write_all(&hello).await.map_err(|_| err(NO_ROUTE))?;
        let mut ok = [0u8; 1];
        let answered = tokio::time::timeout(HELLO_TIMEOUT, recv.read_exact(&mut ok)).await;
        if !matches!(answered, Ok(Ok(()))) || ok[0] != 1 {
            return Err(err("El anfitrión no te dejó entrar: la invitación caducó, el mundo está lleno o te expulsaron."));
        }
        let listener = local_listener()
            .await
            .map_err(|e| err(format!("No se pudo abrir el puerto local: {e}")))?;
        let local = listener.local_addr().map_err(|e| err(e.to_string()))?;
        let c = conn.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = c.closed() => break,
                    acc = listener.accept() => {
                        let Ok((tcp, _)) = acc else { break };
                        let c = c.clone();
                        tokio::spawn(async move {
                            if let Ok((s, r)) = c.open_bi().await {
                                pipe(tcp, s, r).await;
                            }
                        });
                    }
                }
            }
        });
        Ok(Self {
            ep,
            conn,
            view: JoinView {
                address: local.to_string(),
                shown_address: short_address(&local.to_string()),
                version: invite.version.clone(),
                loader: invite.loader.clone(),
                path: "unknown".into(),
                rtt_ms: None,
                host_account: invite.account.clone(),
                my_account: String::new(),
            },
        })
    }

    /// Usa la dirección con el nombre del anfitrión, si en este equipo funciona.
    pub async fn name_address(&mut self, host_name: &str) {
        let Some(host) = world_host_name(host_name) else { return };
        if points_here(&host).await {
            let port = self.view.address.rsplit_once(':').map_or("", |(_, p)| p);
            self.view.address = format!("{host}:{port}");
            self.view.shown_address = short_address(&self.view.address);
        }
    }

    pub fn view(&self) -> Option<JoinView> {
        if self.conn.close_reason().is_some() {
            return None;
        }
        let p = path_info(&self.conn);
        Some(JoinView { path: p.kind.into(), rtt_ms: p.rtt_ms, ..self.view.clone() })
    }

    /// Motivo de cierre para la interfaz, si se cerró.
    pub fn closed_reason(&self) -> Option<String> {
        use iroh::endpoint::ConnectionError;
        self.conn.close_reason().map(|r| match r {
            ConnectionError::ApplicationClosed(c) if c.error_code == CODE_KICKED.into() => {
                "El anfitrión te expulsó del mundo.".into()
            }
            ConnectionError::ApplicationClosed(_) => "El anfitrión cerró el mundo.".into(),
            _ => "Se perdió la conexión con el anfitrión.".into(),
        })
    }

    pub async fn stop(self) {
        self.conn.close(0u32.into(), b"salir");
        self.ep.close().await;
    }
}

pub const NO_ROUTE: &str = "No se pudo conectar con tu amigo. Revisa que su mundo siga abierto y que los dos tengan internet.";

/// La invitación no trae relay ni IP pública: solo sirve dentro de la red de tu amigo.
pub const NO_ROUTE_LAN: &str = "No se pudo conectar: esta invitación solo sirve en la misma red que tu amigo, porque cuando la envió su Next aún no tenía conexión con el servidor de respaldo. Pídele que te invite otra vez.";

/// El relay de la invitación no lo conoce este Next (por ejemplo, el propio de una versión más nueva).
pub const NO_ROUTE_OLD: &str = "No se pudo conectar: tu amigo usa un servidor de respaldo que esta versión de Next no conoce. Actualiza Next.";

/// Por qué no se pudo conectar, según lo que trae la invitación.
fn no_route_reason(inv: &Invite) -> &'static str {
    if !inv.relay.is_empty() && relay_url(&inv.relay).is_none() {
        NO_ROUTE_OLD
    } else if reach(inv) == "lan" {
        NO_ROUTE_LAN
    } else {
        NO_ROUTE
    }
}

// --- Comandos de la app -------------------------------------------------------------------------------

/// Estado de la ventana: como mucho un mundo compartido y una conexión como invitado.
#[derive(Default)]
pub struct Worlds {
    /// Lectura por partes del registro: Amigos lo mira cada 4 s y solo se lee lo nuevo.
    lan: Mutex<LanScan>,
    host: tokio::sync::Mutex<Option<Host>>,
    join: tokio::sync::Mutex<Option<Join>>,
    /// Motivo del último cierre como invitado, para avisar una vez.
    closed: Mutex<Option<String>>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LanView {
    /// `None`: dentro de un mundo, pero aún no abierto en LAN.
    pub port: Option<u16>,
    pub version: String,
    pub loader: String,
    pub profile: String,
}

fn loader_id(l: &kero_storage::StoredLoader) -> String {
    use kero_storage::StoredLoader as L;
    match l {
        L::Vanilla => "vanilla",
        L::Fabric => "fabric",
        L::Quilt => "quilt",
        L::Forge => "forge",
        L::NeoForge => "neoforge",
        L::Unknown(_) => "vanilla",
    }
    .into()
}

/// ¿Hay un mundo abierto en LAN en la partida actual? Lee el registro del juego de Next.
#[tauri::command]
pub fn world_lan<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Option<LanView> {
    use tauri::Manager;
    let play = app.state::<crate::Play>();
    let worlds = app.state::<Worlds>();
    let kero_play::PlayStatus::Running { profile_id, pid, .. } = play.0.status() else {
        // Sin partida: la siguiente se lee desde el principio.
        *worlds.lan.lock().unwrap() = LanScan::default();
        return None;
    };
    let st = worlds.lan.lock().unwrap().update_run(pid, &play.0.log_file()?)?;
    if !st.in_world {
        return None;
    }
    let port = st.port;
    if let Some(id) = profile_id.strip_prefix("keroclient:") {
        let clients = app.state::<crate::clients::Clients>();
        let list = clients.0.lock().unwrap();
        let c = list.iter().find(|c| c.id == id)?;
        return Some(LanView {
            port,
            version: c.minecraft_version.clone(),
            loader: c.loader.trim().to_ascii_lowercase(),
            profile: c.name.clone(),
        });
    }
    let folder = app.state::<crate::Library>().0.lock().unwrap().clone()?;
    let store = kero_legacy::store::load_wpf(&folder).ok()?;
    let p = store.state.profiles.into_iter().find(|p| p.id == profile_id)?;
    Some(LanView { port, version: p.minecraft_version, loader: loader_id(&p.loader), profile: p.name })
}

#[tauri::command]
pub async fn world_host_start(
    worlds: tauri::State<'_, Worlds>,
    accounts: tauri::State<'_, crate::accounts::Accounts>,
    port: u16,
    version: String,
    loader: String,
) -> Result<HostView, String> {
    let mut slot = worlds.host.lock().await;
    if let Some(old) = slot.take() {
        old.stop().await;
    }
    let account = account_id(accounts.active());
    let host = Host::start(port, &version, &loader, account).await?;
    let view = host.view();
    *slot = Some(host);
    Ok(view)
}

#[tauri::command]
pub async fn world_host_view(worlds: tauri::State<'_, Worlds>) -> Result<Option<HostView>, String> {
    Ok(worlds.host.lock().await.as_ref().map(Host::view))
}

#[tauri::command]
pub async fn world_host_kick(worlds: tauri::State<'_, Worlds>, id: String) -> Result<(), String> {
    if let Some(h) = worlds.host.lock().await.as_ref() {
        h.kick(&id)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn world_host_stop(worlds: tauri::State<'_, Worlds>) -> Result<(), String> {
    if let Some(h) = worlds.host.lock().await.take() {
        h.stop().await;
    }
    Ok(())
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct JoinState {
    pub active: Option<JoinView>,
    pub closed: Option<String>,
}

#[tauri::command]
pub async fn world_join<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    worlds: tauri::State<'_, Worlds>,
    invite: String,
    host_name: Option<String>,
) -> Result<JoinView, String> {
    use tauri::Manager;
    let invite = Invite::decode(&invite)?;
    let name = app
        .state::<crate::accounts::Accounts>()
        .view()
        .active_name()
        .unwrap_or_default();
    let mut slot = worlds.join.lock().await;
    if let Some(old) = slot.take() {
        old.stop().await;
    }
    let mut join = Join::start(&invite, &name).await?;
    if let Some(h) = host_name {
        join.name_address(&h).await;
    }
    let mut view = join.view().ok_or_else(|| err(NO_ROUTE))?;
    view.my_account = account_id(app.state::<crate::accounts::Accounts>().active()).into();
    *slot = Some(join);
    *worlds.closed.lock().unwrap() = None;
    Ok(view)
}

#[tauri::command]
pub async fn world_join_view(
    worlds: tauri::State<'_, Worlds>,
    accounts: tauri::State<'_, crate::accounts::Accounts>,
) -> Result<JoinState, String> {
    let mut slot = worlds.join.lock().await;
    if let Some(j) = slot.as_ref() {
        if let Some(mut v) = j.view() {
            // Se mira cada vez: puede cambiar de cuenta en Ajustes.
            v.my_account = account_id(accounts.active()).into();
            return Ok(JoinState { active: Some(v), closed: None });
        }
        let reason = j.closed_reason();
        if let Some(j) = slot.take() {
            j.stop().await;
        }
        *worlds.closed.lock().unwrap() = reason;
    }
    Ok(JoinState { active: None, closed: worlds.closed.lock().unwrap().take() })
}

#[tauri::command]
pub async fn world_join_stop(worlds: tauri::State<'_, Worlds>) -> Result<(), String> {
    if let Some(j) = worlds.join.lock().await.take() {
        j.stop().await;
    }
    Ok(())
}

/// Abre el perfil elegido y entra directo al mundo del amigo (por el túnel local).
#[tauri::command]
pub async fn world_play<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    profile_id: String,
) -> Result<kero_play::PlayStatus, kero_minecraft::McError> {
    use tauri::Manager;
    let address = {
        let worlds = app.state::<Worlds>();
        let slot = worlds.join.lock().await;
        slot.as_ref().and_then(Join::view).map(|v| v.address)
    };
    let Some(address) = address else {
        return Err(kero_minecraft::McError::new(
            kero_minecraft::McErrorCode::NotPlayable,
            "Primero únete al mundo de tu amigo.",
        ));
    };
    crate::start_play(app, profile_id, Some(address)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    #[test]
    fn puerto_lan_del_registro() {
        let log = "[12:00:01] [Server thread/INFO]: Started serving on 51234\n";
        assert_eq!(lan_port_from_log(log), Some(51234));
        let log2 = format!("{log}[12:10:00] [Server thread/INFO]: Stopping server\n");
        assert_eq!(lan_port_from_log(&log2), None);
        assert_eq!(lan_port_from_log("[CHAT] Local game hosted on port 25565"), Some(25565));
        assert_eq!(lan_port_from_log("nada"), None);
        // Minecraft 1.12 y anteriores, sin depender del idioma del juego.
        let old = "<log4j:Message><![CDATA[Started on 50123]]></log4j:Message>";
        assert_eq!(lan_port_from_log(old), Some(50123));
        assert_eq!(lan_port_from_log("[12:00:01] [Client thread/INFO]: Started on 50123\r\n"), Some(50123));
        assert_eq!(lan_port_from_log("<![CDATA[[CHAT] <pepe> Started on 50123]]>"), None);
        assert_eq!(lan_port_from_log("[Client thread/INFO]: Started on 50123 mods"), None);
        // Minecraft 26.3 (registro XML de log4j).
        let new = "<log4j:Message><![CDATA[Starting integrated minecraft server version 26.3]]></log4j:Message>\n\
                   <log4j:Message><![CDATA[Published LAN server on port 54054]]></log4j:Message>\n";
        assert_eq!(lan_port_from_log(new), Some(54054));
    }

    #[test]
    fn direccion_con_el_nombre_del_anfitrion() {
        let name = |n| world_host_name(n);
        assert_eq!(name("t3cnikero").unwrap(), "t3cnikero.mundo.tecnistudio.online");
        assert_eq!(name("_Kero_01_").unwrap(), "kero-01.mundo.tecnistudio.online");
        for bad in ["", "___", "a.b", "evil.com/", "ñandú", "con espacio", &"a".repeat(40)] {
            assert_eq!(name(bad), None, "{bad}");
        }
        assert_eq!(short_address("k.mundo.tecnistudio.online:25565"), "k.mundo.tecnistudio.online");
        assert_eq!(short_address("k.mundo.tecnistudio.online:51234"), "k.mundo.tecnistudio.online:51234");
        // Minecraft debe aceptarla para entrar directo.
        assert!(kero_play::join_args("kero-01.mundo.tecnistudio.online:25565").is_some());
    }

    #[tokio::test]
    async fn el_puerto_ocupado_no_se_pisa() {
        let a = local_listener().await.unwrap();
        let b = local_listener().await.unwrap();
        assert_ne!(a.local_addr().unwrap().port(), b.local_addr().unwrap().port());
        assert!(b.local_addr().unwrap().ip().is_loopback());
    }

    /// Sale a internet. `nip.io` hace de comodín: responde con la IP que va en el nombre.
    #[tokio::test]
    #[ignore = "usa internet"]
    async fn solo_vale_un_nombre_que_lleva_a_este_pc() {
        assert!(points_here("kero.127.0.0.1.nip.io").await);
        assert!(!points_here("kero.1.1.1.1.nip.io").await);
        assert!(!points_here("no-existe.invalid").await);
    }

    #[test]
    fn otra_partida_no_hereda_el_mundo_de_la_anterior() {
        let log = std::env::temp_dir().join(format!("kero-lan-run-{}.log", std::process::id()));
        std::fs::write(&log, "[Server thread/INFO]: Started serving on 40000\n").unwrap();
        let mut scan = LanScan::default();
        assert_eq!(scan.update_run(1, &log).unwrap().port, Some(40000));
        // Se cerró sin avisar y el registro nuevo ya es más largo que el viejo.
        std::fs::write(&log, "arranque de la partida nueva\n".repeat(10)).unwrap();
        assert_eq!(scan.update_run(2, &log), Some(WorldState::default()));
        let _ = std::fs::remove_file(&log);
    }

    #[test]
    fn el_registro_se_lee_por_partes() {
        let dir = std::env::temp_dir().join(format!("kero-lan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("out.log");
        let add = |s: &str| {
            use std::io::Write;
            std::fs::OpenOptions::new().create(true).append(true).open(&log).unwrap().write_all(s.as_bytes()).unwrap();
        };
        let st = |in_world, port| Some(WorldState { in_world, port });
        let mut scan = LanScan::default();
        add("arranque\n");
        assert_eq!(scan.update(&log), st(false, None), "en el menú");
        add("[Server thread/INFO]: Starting integrated minecraft server version 1.21.1\n");
        assert_eq!(scan.update(&log), st(true, None), "en un mundo, sin LAN");
        add("[Server thread/INFO]: Started serv");
        assert_eq!(scan.update(&log), st(true, None), "línea a medias");
        add("ing on 40000\n");
        assert_eq!(scan.update(&log), st(true, Some(40000)));
        add("mucho texto\n".repeat(100).as_str());
        assert_eq!(scan.update(&log), st(true, Some(40000)), "sigue abierto");
        add("Stopping server\n");
        assert_eq!(scan.update(&log), st(false, None), "salió del mundo");
        // Partida nueva: el registro se vuelve a crear más corto.
        std::fs::write(&log, "Local game hosted on port 41000\n").unwrap();
        assert_eq!(scan.update(&log), st(true, Some(41000)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn invitacion_ida_y_vuelta_y_rechazos() {
        let ep = endpoint(false).await.unwrap();
        let inv = Invite {
            host: ep.id(),
            secret: [7; 16],
            version: "1.21.1".into(),
            loader: "fabric".into(),
            addrs: vec!["192.168.1.5:1234".parse().unwrap(), "[::1]:99".parse().unwrap()],
            account: "microsoft".into(),
            relay: "euc1-1".into(),
        };
        let text = inv.encode();
        assert!(text.ends_with(";microsoft;euc1-1"));
        // 0.1.2 (sin relay) y 0.1.1 (sin cuenta): siguen valiendo.
        let v012 = text.trim_end_matches(";euc1-1");
        assert_eq!(Invite::decode(v012).unwrap().relay, "");
        let v011 = v012.trim_end_matches(";microsoft");
        assert_eq!(Invite::decode(v011).unwrap().account, "");
        assert!(Invite::decode(&format!("{text};extra")).is_err());
        assert!(Invite::decode(&text.replace(";microsoft", ";<x>")).is_err());
        // Solo se usan los relays de n0 (y el propio de la compilación): uno desconocido no se
        // usa nunca, aunque la invitación se lea para poder explicar el fallo.
        let mut unknown_codes = vec!["evil", "euc1-1.evil.com"];
        if own_relay().is_none() {
            unknown_codes.push("kero");
        }
        for unknown in unknown_codes {
            let inv = Invite::decode(&text.replace(";euc1-1", &format!(";{unknown}"))).unwrap();
            assert!(relay_url(&inv.relay).is_none(), "{unknown}");
        }
        assert!(Invite::decode(&text.replace(";euc1-1", ";evil/x")).is_err());
        assert!(Invite::decode(&text.replace(";euc1-1", ";https:x")).is_err());
        for code in ["use1-1", "usw1-1", "euc1-1", "aps1-1"] {
            let url = relay_url(code).unwrap_or_else(|| panic!("relay de n0: {code}"));
            assert_eq!(relay_code(&url).as_deref(), Some(code));
        }
        // Sin direcciones directas pero con relay: vale.
        let only_relay = text.replace("192.168.1.5:1234,[::1]:99", "");
        assert!(Invite::decode(&only_relay).unwrap().addrs.is_empty());
        assert!(Invite::decode(&only_relay.replace(";euc1-1", ";")).is_err());
        assert!(text.len() < 400, "cabe en un mensaje del chat: {}", text.len());
        assert_eq!(Invite::decode(&text).unwrap(), inv);
        assert!(Invite::decode("hola").is_err());
        let mut many = inv.clone();
        many.addrs = (0..30).map(|i| format!("[2001:db8::{i:x}:abcd:1234]:4{i:04}").parse().unwrap()).collect();
        many.addrs.push("127.0.0.1:5".parse().unwrap());
        many.addrs.push("10.0.0.2:5".parse().unwrap());
        fit_in_chat(&mut many);
        assert!(many.encode().len() <= 480);
        assert_eq!(many.addrs[0], "10.0.0.2:5".parse::<SocketAddr>().unwrap());
        assert!(!many.addrs.iter().any(|a| a.ip().is_loopback()));
        assert!(Invite::decode(&text.replace("1.21.1", "1.21;1")).is_err());
        assert!(Invite::decode(&text.replace("fabric", "<b>")).is_err());
        ep.close().await;
    }

    #[test]
    fn relay_propio_solo_si_la_compilacion_lo_trae() {
        let own = parse_relay("https://relay.tecnistudio.online").unwrap();
        // Con relay propio: código `kero` de ida y vuelta, y los de n0 siguen.
        assert_eq!(relay_url_with("kero", Some(own.clone())).as_ref(), Some(&own));
        assert_eq!(relay_code_with(&own, Some(&own)).as_deref(), Some("kero"));
        let n0 = relay_url_with("euc1-1", Some(own.clone())).unwrap();
        assert_eq!(relay_code_with(&n0, Some(&own)).as_deref(), Some("euc1-1"));
        let map: Vec<RelayUrl> = relay_mode_with(Some(own.clone())).relay_map().urls();
        assert!(map.contains(&own) && map.contains(&n0), "{map:?}");
        // Sin relay propio: `kero` no lleva a ningún sitio y el mapa es el de n0.
        assert_eq!(relay_url_with("kero", None), None);
        assert_eq!(relay_code_with(&own, None), None);
        assert!(matches!(relay_mode_with(None), RelayMode::Default));
        // Solo https con nombre: nada de http, IP suelta ni usuario.
        for bad in ["http://relay.x.com", "https://1.2.3.4", "https://u:p@relay.x.com", "relay", ""] {
            assert!(parse_relay(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn redes_de_casa_y_alcance_de_la_invitacion() {
        let ip = |s: &str| s.parse::<std::net::IpAddr>().unwrap();
        for local in ["192.168.1.5", "10.0.0.2", "172.16.4.1", "100.64.0.1", "100.127.255.1", "169.254.1.1", "127.0.0.1", "fd12::1", "fe80::1", "::1"] {
            assert!(only_local(ip(local)), "{local}");
        }
        for public in ["181.43.10.2", "8.8.8.8", "100.128.0.1", "2800:150::1"] {
            assert!(!only_local(ip(public)), "{public}");
        }
        let id = test_id();
        let inv = |addrs: &[&str], relay: &str| Invite {
            host: id,
            secret: [1; 16],
            version: "1.21.1".into(),
            loader: "fabric".into(),
            addrs: addrs.iter().map(|a| a.parse().unwrap()).collect(),
            account: "microsoft".into(),
            relay: relay.into(),
        };
        assert_eq!(reach(&inv(&["192.168.1.5:5000"], "")), "lan");
        assert_eq!(reach(&inv(&["192.168.1.5:5000"], "use1-1")), "internet");
        assert_eq!(reach(&inv(&["192.168.1.5:5000", "181.43.10.2:5000"], "")), "internet");
        // El mensaje dice por qué: solo en casa, relay desconocido o lo de siempre.
        assert_eq!(no_route_reason(&inv(&["192.168.1.5:5000"], "")), NO_ROUTE_LAN);
        assert_eq!(no_route_reason(&inv(&["192.168.1.5:5000"], "evil")), NO_ROUTE_OLD);
        assert_eq!(no_route_reason(&inv(&["192.168.1.5:5000"], "use1-1")), NO_ROUTE);
    }

    /// Clave fija para pruebas, sin abrir ningún endpoint.
    fn test_id() -> EndpointId {
        iroh::SecretKey::from_bytes(&[7u8; 32]).public()
    }

    /// Espera (como mucho 3 s) a que la conexión tenga una ruta elegida.
    async fn path_of(j: &Join) -> String {
        for _ in 0..30 {
            let p = j.view().unwrap().path;
            if p != "unknown" {
                return p;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        "unknown".into()
    }

    /// Servidor TCP falso (como Minecraft): devuelve lo que recibe en mayúsculas.
    async fn fake_minecraft() -> u16 {
        let l = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    while let Ok(n) = s.read(&mut buf).await {
                        if n == 0 {
                            break;
                        }
                        let up: Vec<u8> = buf[..n].to_ascii_uppercase();
                        if s.write_all(&up).await.is_err() {
                            break;
                        }
                    }
                });
            }
        });
        port
    }

    async fn roundtrip(addr: &str, msg: &[u8]) -> Vec<u8> {
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(msg).await.unwrap();
        let mut out = vec![0u8; msg.len()];
        s.read_exact(&mut out).await.unwrap();
        out
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn tunel_completo_varios_invitados_y_expulsion() {
        let port = fake_minecraft().await;
        let host = Host::start(port, "1.21.1", "fabric", "microsoft").await.unwrap();
        let invite = Invite::decode(&host.view().invite).unwrap();

        // Dos invitados, varias conexiones TCP cada uno.
        let a = Join::start(&invite, "Alex").await.unwrap();
        let b = Join::start(&invite, "Steve").await.unwrap();
        let va = a.view().unwrap();
        assert!(va.address.starts_with("127.0.0.1:"));
        // En el mismo equipo y sin relay, la ruta es directa, y el anfitrión lo ve igual.
        assert_eq!(path_of(&a).await, "direct");
        assert_eq!(path_of(&b).await, "direct");
        let mut guests = host.view().guests;
        for _ in 0..30 {
            if guests.iter().all(|g| g.path == "direct") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
            guests = host.view().guests;
        }
        assert!(guests.iter().all(|g| g.path == "direct"), "{guests:?}");
        // Sin relay (pruebas): `lan` con solo direcciones de casa, `internet` si el equipo tiene IP pública.
        let v = host.view();
        let live = Invite::decode(&v.invite).unwrap();
        assert!(live.relay.is_empty());
        assert_eq!(v.reach, if live.addrs.iter().all(|a| only_local(a.ip())) { "lan" } else { "internet" });
        assert_eq!(roundtrip(&va.address, b"hola mundo").await, b"HOLA MUNDO");
        assert_eq!(roundtrip(&va.address, b"otra").await, b"OTRA");
        assert_eq!(roundtrip(&b.view().unwrap().address, b"steve").await, b"STEVE");
        let big = vec![b'x'; 300_000];
        let mut s = TcpStream::connect(&va.address).await.unwrap();
        s.write_all(&big).await.unwrap();
        let mut out = vec![0u8; big.len()];
        s.read_exact(&mut out).await.unwrap();
        assert!(out.iter().all(|&c| c == b'X'));

        let names: Vec<String> = host.view().guests.into_iter().map(|g| g.name).collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"Alex".to_string()) && names.contains(&"Steve".to_string()));

        // Secreto equivocado: no entra.
        let mut wrong = invite.clone();
        wrong.secret = [0; 16];
        assert!(Join::start(&wrong, "Malo").await.is_err());

        // Expulsar a Alex: se le cierra y no puede volver con la invitación que tiene.
        let alex = host.view().guests.into_iter().find(|g| g.name == "Alex").unwrap();
        host.kick(&alex.id).unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(a.view().is_none());
        assert_eq!(a.closed_reason().unwrap(), "El anfitrión te expulsó del mundo.");
        assert_eq!(host.view().guests.len(), 1);
        assert!(Join::start(&invite, "Alex").await.is_err(), "la invitación vieja ya no vale");
        assert_eq!(host.view().guests.len(), 1);

        // Con una invitación nueva sí entra.
        let again = Invite::decode(&host.view().invite).unwrap();
        assert_ne!(again.secret, invite.secret);
        let c = Join::start(&again, "Alex").await.unwrap();
        assert_eq!(roundtrip(&c.view().unwrap().address, b"vuelvo").await, b"VUELVO");
        c.stop().await;

        // Steve sigue jugando.
        assert_eq!(roundtrip(&b.view().unwrap().address, b"sigo").await, b"SIGO");

        // El anfitrión cierra: el invitado lo nota.
        host.stop().await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(b.view().is_none());
        b.stop().await;
        a.stop().await;
    }

    /// Con los relays reales de n0 (sale a internet): el invitado entra **solo** por el relay,
    /// sin direcciones directas. `cargo test -- --ignored por_el_relay`.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "usa internet y los relays de n0"]
    async fn por_el_relay_de_n0() {
        let port = fake_minecraft().await;
        let alpn = vec![ALPN.to_vec()];
        let host_ep = Endpoint::builder(presets::Minimal)
            .relay_mode(RelayMode::Default)
            .alpns(alpn)
            .bind()
            .await
            .unwrap();
        tokio::time::timeout(RELAY_TIMEOUT, host_ep.online()).await.expect("relay del anfitrión");
        let relay = host_ep
            .addr()
            .addrs
            .iter()
            .find_map(|a| match a {
                TransportAddr::Relay(u) => relay_code(u),
                _ => None,
            })
            .expect("relay de n0");
        let secret = [9u8; 16];
        let ep = host_ep.clone();
        tokio::spawn(async move {
            while let Some(inc) = ep.accept().await {
                if let Ok(conn) = inc.await {
                    let g = Arc::default();
                    let b = Arc::default();
                    tokio::spawn(serve_guest(conn, g, b, Arc::new(Mutex::new(secret)), port));
                }
            }
        });
        let guest = Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Default).bind().await.unwrap();
        let addr = EndpointAddr::from_parts(host_ep.id(), [TransportAddr::Relay(relay_url(&relay).unwrap())]);
        let conn = tokio::time::timeout(CONNECT_TIMEOUT, guest.connect(addr, ALPN))
            .await
            .expect("a tiempo")
            .expect("conecta por el relay");
        let (mut send, mut recv) = conn.open_bi().await.unwrap();
        let mut hello = secret.to_vec();
        hello.extend([4, b'R', b'e', b'l', b'y']);
        send.write_all(&hello).await.unwrap();
        let mut ok = [0u8; 1];
        recv.read_exact(&mut ok).await.unwrap();
        assert_eq!(ok[0], 1, "el anfitrión lo dejó entrar");
        let (mut s, mut r) = conn.open_bi().await.unwrap();
        s.write_all(b"por el relay").await.unwrap();
        let mut out = vec![0u8; 12];
        r.read_exact(&mut out).await.unwrap();
        assert_eq!(&out, b"POR EL RELAY");
        println!("relay usado: {relay}");
        guest.close().await;
        host_ep.close().await;
    }
}
