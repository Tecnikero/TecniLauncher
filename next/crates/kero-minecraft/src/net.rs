//! Descargas: solo HTTPS, solo hosts de Mojang (y las listas oficiales de versiones de los
//! loaders), con límite de tamaño y cancelación.
//!
//! El trait [`Fetcher`] permite probar todo el instalador sin red.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::error::{McError, McErrorCode};

/// Hosts de los que se descarga. Cualquier otro se rechaza antes de conectar.
pub const ALLOWED_HOSTS: &[&str] = &[
    "piston-meta.mojang.com",
    "piston-data.mojang.com",
    "launchermeta.mojang.com",
    "launcher.mojang.com",
    "libraries.minecraft.net",
    "resources.download.minecraft.net",
    // Solo para las listas de versiones del formulario de perfil (`catalog`).
    "meta.fabricmc.net",
    "meta.quiltmc.org",
    "maven.minecraftforge.net",
    "maven.neoforged.net",
    // Bibliotecas de Fabric y Quilt (`loader`).
    "maven.fabricmc.net",
    "maven.quiltmc.org",
    // KeroClient (`kero-client`): la lista oficial y los paquetes de mods (con su sha256).
    "raw.githubusercontent.com",
    "pub-1f134b235eba49c2a2a60d16a2f41550.r2.dev",
    // Complementos (`kero-addons`): archivos de Modrinth (con su sha1).
    "cdn.modrinth.com",
    // Complementos de CurseForge (con su sha1).
    "edge.forgecdn.net",
    "mediafilez.forgecdn.net",
    // Archivos de modpacks `.mrpack` (con su sha1/sha512): los sitios que admite el formato.
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "gitlab.com",
    // Skins de TecniStudio en el juego (`authlib`): el agente (con su sha256) y nuestro servidor.
    "authlib-injector.yushi.moe",
    "kfxffvjakkcjbwkpvxtr.supabase.co",
];

/// Únicos servidores de los que se sigue una redirección, y solo hacia [`ALLOWED_HOSTS`].
const REDIRECTING_HOSTS: &[&str] = &[
    "edge.forgecdn.net",
    "mediafilez.forgecdn.net",
    "github.com",
    "gitlab.com",
];
const MAX_REDIRECTS: usize = 4;

/// Señal de cancelación compartida entre la interfaz y los hilos de descarga.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
    pub fn check(&self) -> Result<(), McError> {
        if self.is_cancelled() {
            Err(McError::new(
                McErrorCode::Cancelled,
                "Instalación cancelada. No queda ningún archivo a medias.",
            ))
        } else {
            Ok(())
        }
    }
}

/// Host de una URL `https://host/...`, o error si no es HTTPS o el host no está permitido.
pub fn check_url(url: &str) -> Result<&str, McError> {
    let rest = url.strip_prefix("https://").ok_or_else(|| {
        McError::new(
            McErrorCode::Rejected,
            format!("Se rechazó una descarga que no es HTTPS: {url}"),
        )
    })?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.contains('@') || host.contains(':') || !ALLOWED_HOSTS.contains(&host) {
        return Err(McError::new(
            McErrorCode::Rejected,
            format!("Se rechazó una descarga de un servidor no permitido: {host}"),
        ));
    }
    Ok(host)
}

/// Obtiene una URL y escribe el cuerpo en `sink`. Debe:
/// - rechazar URLs no permitidas ([`check_url`]) sin conectar;
/// - fallar si el cuerpo supera `max_bytes`;
/// - parar en cuanto `cancel` se activa.
pub trait Fetcher: Send + Sync {
    fn fetch(
        &self,
        url: &str,
        max_bytes: u64,
        sink: &mut dyn Write,
        cancel: &Cancel,
    ) -> Result<(), McError>;
}

/// Lee de `body` a `sink` con límite y cancelación. Común al cliente real y a los de prueba.
pub fn copy_limited(
    url: &str,
    body: &mut dyn Read,
    max_bytes: u64,
    sink: &mut dyn Write,
    cancel: &Cancel,
) -> Result<u64, McError> {
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        cancel.check()?;
        let n = body.read(&mut buf).map_err(|e| {
            McError::new(
                McErrorCode::Network,
                format!("Se cortó la descarga de {}: {e}", short(url)),
            )
        })?;
        if n == 0 {
            return Ok(total);
        }
        total += n as u64;
        if total > max_bytes {
            return Err(McError::new(
                McErrorCode::DownloadCorrupt,
                format!("{} es más grande de lo publicado.", short(url)),
            ));
        }
        sink.write_all(&buf[..n])
            .map_err(|e| McError::io("No se pudo escribir la descarga", &e))?;
    }
}

/// Último tramo de la URL, para mensajes.
pub fn short(url: &str) -> &str {
    url.rsplit('/').next().unwrap_or(url)
}

/// Destino de una redirección de `from`: solo desde [`REDIRECTING_HOSTS`] y hacia un host permitido.
fn redirect_target(from: &str, location: Option<&str>) -> Result<String, McError> {
    let host = check_url(from)?;
    let to = match location {
        Some(l) if REDIRECTING_HOSTS.contains(&host) => l,
        _ => {
            return Err(McError::new(
                McErrorCode::Network,
                format!("No se pudo descargar {}: redirección inesperada", short(from)),
            ))
        }
    };
    let to = if to.starts_with('/') && !to.starts_with("//") {
        format!("https://{host}{to}")
    } else {
        to.to_owned()
    };
    check_url(&to)?;
    Ok(to)
}

/// Cliente real (ureq + rustls, certificados de webpki-roots). Las redirecciones se siguen a mano
/// ([`redirect_target`]): así no se puede acabar en un host no permitido.
pub struct HttpFetcher {
    agent: ureq::Agent,
}

impl Default for HttpFetcher {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpFetcher {
    pub fn new() -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(30))
            .redirects(0)
            .user_agent(concat!("KeroLauncherNext/", env!("CARGO_PKG_VERSION")))
            .build();
        Self { agent }
    }

    /// GET que repite los fallos pasajeros (corte de red, servidor saturado), hasta 3 intentos.
    /// Los que ya tardaron mucho (sin respuesta) no se repiten: solo harían esperar más.
    fn get(&self, url: &str, cancel: &Cancel) -> Result<ureq::Response, Box<ureq::Error>> {
        let mut tries = 1;
        loop {
            let start = std::time::Instant::now();
            match self.agent.get(url).call() {
                Err(e)
                    if tries < 3
                        && transient(&e)
                        && start.elapsed() < Duration::from_secs(10)
                        && !cancel.is_cancelled() =>
                {
                    std::thread::sleep(Duration::from_millis(400 * tries));
                    tries += 1;
                }
                r => return r.map_err(Box::new),
            }
        }
    }
}

fn transient(e: &ureq::Error) -> bool {
    match e {
        ureq::Error::Status(code, _) => *code == 429 || *code >= 500,
        ureq::Error::Transport(_) => true,
    }
}

impl Fetcher for HttpFetcher {
    fn fetch(
        &self,
        url: &str,
        max_bytes: u64,
        sink: &mut dyn Write,
        cancel: &Cancel,
    ) -> Result<(), McError> {
        let fail = |detail: String| {
            McError::new(
                McErrorCode::Network,
                format!("No se pudo descargar {}: {detail}", short(url)),
            )
        };
        let mut at = url.to_owned();
        for _ in 0..=MAX_REDIRECTS {
            check_url(&at)?;
            cancel.check()?;
            let resp = self.get(&at, cancel).map_err(|e| {
                fail(match *e {
                    ureq::Error::Status(code, _) => format!("el servidor respondió {code}"),
                    ureq::Error::Transport(t) => t.to_string(),
                })
            })?;
            if (300..400).contains(&resp.status()) {
                at = redirect_target(&at, resp.header("location"))?;
                continue;
            }
            let mut body = resp.into_reader();
            return copy_limited(url, &mut body, max_bytes, sink, cancel).map(|_| ());
        }
        Err(fail("demasiadas redirecciones".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirects_only_from_and_to_known_hosts() {
        let edge = "https://edge.forgecdn.net/files/1/2/a.jar";
        assert_eq!(
            redirect_target(edge, Some("https://mediafilez.forgecdn.net/files/1/2/a.jar")).unwrap(),
            "https://mediafilez.forgecdn.net/files/1/2/a.jar"
        );
        assert_eq!(
            redirect_target("https://gitlab.com/a/-/raw/m/x.jar", Some("/b/x.jar")).unwrap(),
            "https://gitlab.com/b/x.jar"
        );
        for to in [
            "https://evil.example/a.jar",
            "http://github.com/a.jar",
            "//evil.example/a.jar",
            "file:///etc/passwd",
        ] {
            assert!(redirect_target(edge, Some(to)).is_err(), "{to}");
        }
        assert!(redirect_target(edge, None).is_err());
        // Mojang no redirige: si lo hace, es un error y no se guarda la respuesta.
        assert!(redirect_target(
            "https://piston-data.mojang.com/x",
            Some("https://github.com/x")
        )
        .is_err());
    }

    /// Descargas reales pequeñas: `cargo test -p kero-minecraft -- --ignored redirects_for_real`.
    #[test]
    #[ignore = "usa internet"]
    fn redirects_for_real() {
        for url in [
            "https://github.com/cli/cli/releases/download/v2.40.0/gh_2.40.0_checksums.txt",
        ] {
            let mut b = Vec::new();
            HttpFetcher::new()
                .fetch(url, 16 * 1024 * 1024, &mut b, &Cancel::new())
                .unwrap();
            assert!(b.len() > 500, "{url}: {}", b.len());
        }
    }

    #[test]
    fn only_https_and_allowed_hosts() {
        assert!(check_url("https://piston-data.mojang.com/v1/objects/x/client.jar").is_ok());
        assert!(check_url("https://resources.download.minecraft.net/ab/abcd").is_ok());
        assert!(check_url("https://meta.fabricmc.net/v2/versions/loader/1.21.1").is_ok());
        for bad in [
            "http://piston-data.mojang.com/x",
            "https://evil.example/x",
            "https://piston-data.mojang.com.evil.example/x",
            "https://user@piston-data.mojang.com/x",
            "https://piston-data.mojang.com:8443/x",
            "file:///etc/passwd",
        ] {
            assert_eq!(
                check_url(bad).unwrap_err().code,
                McErrorCode::Rejected,
                "{bad}"
            );
        }
    }
}
