//! Loaders: Fabric, Quilt, Forge y NeoForge sobre una versión Vanilla ya instalada.
//!
//! - **Fabric y Quilt:** se baja el perfil oficial (`…/profile/json`) y sus bibliotecas.
//! - **Forge y NeoForge:** se baja el instalador oficial (comprobado con su `.sha1`) y se ejecuta
//!   con el Java de Mojang en modo cliente sobre la misma raíz (`Global/`). Él baja sus
//!   bibliotecas y prepara los archivos del cliente.
//! - Si la versión del loader ya está en `versions/` (por ejemplo, instalada por el WPF), se
//!   reutiliza sin bajar nada.
//!
//! El resultado es una versión «hija» (`inheritsFrom`) que se combina con la Vanilla como hace el
//! launcher oficial: bibliotecas de la hija primero, argumentos de la Vanilla y luego los de la
//! hija, y el jar del cliente copiado a `versions/<hija>/<hija>.jar`.

use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::Deserialize;

use crate::catalog::CatalogLoader;
use crate::error::{McError, McErrorCode};
use crate::install::{
    file_sha1, hex_sha1, install, read_json, safe_join, validate_version_id, write_atomic,
    InstallLock, Installed, Layout, Progress, Stage,
};
use crate::meta::{Arguments, Download, Library, LibraryDownloads, Rule};
use crate::net::{check_url, short, Cancel, Fetcher};
use crate::platform::Platform;

const MAX_META: u64 = 8 * 1024 * 1024;
const MAX_LIB: u64 = 128 * 1024 * 1024;

/// Versión hija tal como la escriben Fabric, Quilt, Forge y NeoForge.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChildJson {
    id: String,
    inherits_from: String,
    main_class: String,
    #[serde(default)]
    arguments: Option<Arguments>,
    /// Forge antiguo (≤ 1.12): sustituye a los argumentos de la Vanilla.
    #[serde(default)]
    minecraft_arguments: Option<String>,
    #[serde(default)]
    libraries: Vec<ChildLibrary>,
}

#[derive(Debug, Clone, Deserialize)]
struct ChildLibrary {
    name: String,
    /// Fabric/Quilt: base del repositorio maven.
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    sha1: Option<String>,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    downloads: Option<LibraryDownloads>,
    #[serde(default)]
    rules: Vec<Rule>,
    /// Forge antiguo: `false` = solo para el servidor.
    #[serde(default)]
    clientreq: Option<bool>,
}

/// Forge antiguo publica sus bibliotecas en `http://files.minecraftforge.net/maven/`, que hoy
/// redirige a su maven por HTTPS.
fn fix_maven_base(base: &str) -> String {
    let b = base.trim_end_matches('/');
    for old in [
        "http://files.minecraftforge.net/maven",
        "https://files.minecraftforge.net/maven",
        "http://maven.minecraftforge.net",
    ] {
        if b == old {
            return "https://maven.minecraftforge.net".to_owned();
        }
    }
    b.to_owned()
}

/// ID de la versión hija, con los nombres que usan los instaladores oficiales.
pub fn child_id(loader: CatalogLoader, minecraft: &str, loader_version: &str) -> String {
    match loader {
        CatalogLoader::Fabric => format!("fabric-loader-{loader_version}-{minecraft}"),
        CatalogLoader::Quilt => format!("quilt-loader-{loader_version}-{minecraft}"),
        CatalogLoader::Forge => format!("{minecraft}-forge-{loader_version}"),
        CatalogLoader::Neoforge => format!("neoforge-{loader_version}"),
    }
}

fn name(loader: CatalogLoader) -> &'static str {
    match loader {
        CatalogLoader::Fabric => "Fabric",
        CatalogLoader::Quilt => "Quilt",
        CatalogLoader::Forge => "Forge",
        CatalogLoader::Neoforge => "NeoForge",
    }
}

/// Ruta maven de `grupo:artefacto:versión[:clasificador][@ext]`.
pub fn maven_path(coord: &str) -> Option<String> {
    let (coord, ext) = match coord.split_once('@') {
        Some((c, e)) => (c, e),
        None => (coord, "jar"),
    };
    let parts: Vec<&str> = coord.split(':').collect();
    if !(3..=4).contains(&parts.len()) || parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    let (g, a, v) = (parts[0], parts[1], parts[2]);
    let file = match parts.get(3) {
        Some(c) => format!("{a}-{v}-{c}.{ext}"),
        None => format!("{a}-{v}.{ext}"),
    };
    Some(format!("{}/{a}/{v}/{file}", g.replace('.', "/")))
}

/// `grupo:artefacto[:clasificador]`, sin versión: para no repetir una biblioteca.
fn lib_key(coord: &str) -> String {
    let coord = coord.split('@').next().unwrap_or(coord);
    let p: Vec<&str> = coord.split(':').collect();
    match p.len() {
        4 => format!("{}:{}:{}", p[0], p[1], p[3]),
        n if n >= 2 => format!("{}:{}", p[0], p[1]),
        _ => coord.to_owned(),
    }
}

fn meta_error(loader: CatalogLoader, why: impl std::fmt::Display) -> McError {
    McError::new(
        McErrorCode::DownloadCorrupt,
        format!("Los datos de {} no se pudieron leer: {why}", name(loader)),
    )
}

/// Instala Minecraft `minecraft` y encima el loader. Devuelve la versión combinada lista para
/// [`crate::launch::build`].
#[allow(clippy::too_many_arguments)]
pub fn install_loader(
    layout: &Layout,
    minecraft: &str,
    loader: CatalogLoader,
    loader_version: &str,
    platform: Platform,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
    on_progress: &(dyn Fn(&Progress) + Sync),
) -> Result<Installed, McError> {
    let base = install(layout, minecraft, platform, fetcher, cancel, on_progress)?;
    cancel.check()?;
    let id = child_id(loader, minecraft, loader_version);
    validate_version_id(&id)?;
    let _lock = InstallLock::acquire(layout)?;
    let step = |what: String| {
        on_progress(&Progress {
            stage: Stage::Metadata,
            files_done: 0,
            files_total: 0,
            bytes_done: 0,
            bytes_total: 0,
            current: Some(what),
        })
    };
    let json_path = layout.version_json(&id);
    let mut requests = 0usize;
    let mut downloaded = 0usize;
    let mut downloaded_bytes = 0u64;

    let child: ChildJson = match read_json::<ChildJson>(&json_path)
        .filter(|c| c.id == id)
        .filter(|c| forge_complete(layout, loader, minecraft, loader_version, c))
    {
        Some(c) => c,
        None => match loader {
            CatalogLoader::Fabric | CatalogLoader::Quilt => {
                step(format!("perfil de {}", name(loader)));
                let base_url = match loader {
                    CatalogLoader::Fabric => crate::catalog::FABRIC_META,
                    _ => crate::catalog::QUILT_META,
                };
                let url = format!("{base_url}{minecraft}/{loader_version}/profile/json");
                requests += 1;
                let bytes = get(fetcher, &url, MAX_META, cancel).map_err(|e| {
                    if e.code == McErrorCode::Network && e.message.contains("respondió 4") {
                        McError::new(
                            McErrorCode::VersionNotFound,
                            format!(
                                "{} {loader_version} no existe para Minecraft {minecraft}.",
                                name(loader)
                            ),
                        )
                    } else {
                        e
                    }
                })?;
                let c: ChildJson =
                    serde_json::from_slice(&bytes).map_err(|e| meta_error(loader, e))?;
                if c.id != id || c.inherits_from != minecraft {
                    return Err(meta_error(loader, "la versión no coincide"));
                }
                write_atomic(&json_path, &bytes)?;
                c
            }
            CatalogLoader::Forge | CatalogLoader::Neoforge => {
                run_installer(
                    layout,
                    &base,
                    loader,
                    minecraft,
                    loader_version,
                    platform,
                    fetcher,
                    cancel,
                    &step,
                )?;
                requests += 2;
                read_json::<ChildJson>(&json_path)
                    .filter(|c| c.id == id)
                    .ok_or_else(|| {
                        McError::new(
                            McErrorCode::LaunchFailed,
                            format!(
                                "El instalador de {} terminó pero no creó la versión {id}.",
                                name(loader)
                            ),
                        )
                    })?
            }
        },
    };
    if child.inherits_from != minecraft {
        return Err(meta_error(loader, "la versión de Minecraft no coincide"));
    }

    // Bibliotecas de la hija.
    let mut libs: Vec<Library> = Vec::new();
    let mut keys = BTreeSet::new();
    let wanted: Vec<&ChildLibrary> = child
        .libraries
        .iter()
        .filter(|l| crate::meta::rules_allow(&l.rules, platform) && l.clientreq != Some(false))
        .collect();
    let total = wanted.len();
    for (i, l) in wanted.into_iter().enumerate() {
        cancel.check()?;
        let art = l.downloads.as_ref().and_then(|d| d.artifact.clone());
        let (rel, url, sha1, size) = match art {
            Some(a) => {
                let rel = match a.path.clone() {
                    Some(p) => p,
                    None => maven_path(&l.name).ok_or_else(|| meta_error(loader, &l.name))?,
                };
                (rel, a.url.clone(), Some(a.sha1.clone()), Some(a.size))
            }
            None => {
                let rel = maven_path(&l.name).ok_or_else(|| meta_error(loader, &l.name))?;
                let url = match &l.url {
                    Some(b) => format!("{}/{rel}", fix_maven_base(b)),
                    None => format!("https://libraries.minecraft.net/{rel}"),
                };
                (rel, url, l.sha1.clone(), l.size)
            }
        };
        let dest = safe_join(&layout.libraries(), &rel)?;
        let sha1 = sha1
            .filter(|s| s.len() == 40)
            .map(|s| s.to_ascii_lowercase());
        let ok = match &sha1 {
            Some(h) => file_sha1(&dest).as_deref() == Some(h.as_str()),
            None => dest.is_file(),
        };
        if !ok {
            if url.is_empty() {
                return Err(McError::new(
                    McErrorCode::DownloadCorrupt,
                    format!(
                        "Falta {rel}, que prepara el instalador de {}. Vuelve a intentarlo.",
                        name(loader)
                    ),
                ));
            }
            on_progress(&Progress {
                stage: Stage::Downloading,
                files_done: i,
                files_total: total,
                bytes_done: downloaded_bytes,
                bytes_total: 0,
                current: Some(short(&url).to_owned()),
            });
            requests += 1;
            let bytes = get(fetcher, &url, size.unwrap_or(MAX_LIB), cancel)?;
            if let Some(h) = &sha1 {
                if hex_sha1(&bytes) != *h || size.map_or(false, |s| s != bytes.len() as u64) {
                    return Err(McError::new(
                        McErrorCode::DownloadCorrupt,
                        format!("{} no coincide con su hash publicado.", short(&url)),
                    ));
                }
            }
            write_atomic(&dest, &bytes)?;
            downloaded += 1;
            downloaded_bytes += bytes.len() as u64;
        }
        keys.insert(lib_key(&l.name));
        libs.push(Library {
            name: l.name.clone(),
            downloads: Some(LibraryDownloads {
                artifact: Some(Download {
                    sha1: sha1.unwrap_or_default(),
                    size: size.unwrap_or(0),
                    url,
                    path: Some(rel),
                }),
                classifiers: None,
            }),
            rules: Vec::new(),
            natives: None,
            extract: None,
        });
    }
    let mut version = base.version.clone();
    for l in &version.libraries {
        if !keys.contains(&lib_key(&l.name)) {
            libs.push(l.clone());
        }
    }
    version.libraries = libs;
    version.id = id.clone();
    version.main_class = child.main_class.clone();
    if let Some(extra) = child.arguments {
        let mut args = version.arguments.take().unwrap_or(Arguments {
            game: Vec::new(),
            jvm: Vec::new(),
        });
        args.game.extend(extra.game);
        args.jvm.extend(extra.jvm);
        version.arguments = Some(args);
    }
    if let Some(line) = child.minecraft_arguments {
        version.minecraft_arguments = Some(line);
    }

    // El jar del cliente con el nombre de la hija (como el launcher oficial).
    let src = layout.client_jar(minecraft);
    let dst = layout.client_jar(&id);
    if file_sha1(&dst) != file_sha1(&src) {
        let bytes = fs::read(&src).map_err(|e| McError::io("No se pudo leer el jar", &e))?;
        write_atomic(&dst, &bytes)?;
    }
    fs::create_dir_all(layout.natives(&id))
        .map_err(|e| McError::io("No se pudo crear la carpeta de natives", &e))?;
    // Natives antiguos: la hija usa su propia carpeta; se copian los de la Vanilla.
    copy_natives(&layout.natives(minecraft), &layout.natives(&id))?;

    Ok(Installed {
        version,
        java: base.java,
        java_version: base.java_version,
        downloaded_files: base.downloaded_files + downloaded,
        downloaded_bytes: base.downloaded_bytes + downloaded_bytes,
        requests: base.requests + requests,
    })
}

fn copy_natives(from: &Path, to: &Path) -> Result<(), McError> {
    let Ok(list) = fs::read_dir(from) else {
        return Ok(());
    };
    for e in list.flatten() {
        let Ok(t) = e.file_type() else { continue };
        if !t.is_file() {
            continue;
        }
        let dst = to.join(e.file_name());
        let same = match (e.metadata(), dst.metadata()) {
            (Ok(a), Ok(b)) => a.len() == b.len(),
            _ => false,
        };
        if !same {
            fs::copy(e.path(), &dst).map_err(|e| McError::io("No se pudieron copiar los natives", &e))?;
        }
    }
    Ok(())
}

fn get(fetcher: &dyn Fetcher, url: &str, max: u64, cancel: &Cancel) -> Result<Vec<u8>, McError> {
    check_url(url)?;
    let mut buf = Vec::new();
    fetcher.fetch(url, max, &mut buf, cancel)?;
    Ok(buf)
}

/// Nombre completo de una versión de Forge en su Maven. Muchas de 1.7 a 1.12 llevan un sufijo
/// (`1.8.9-11.15.1.2318-1.8.9`) que KeroClient y los modpacks no ponen.
fn forge_suffixed(xml: &str, minecraft: &str, v: &str) -> Option<String> {
    let prefix = format!("{minecraft}-{v}-");
    xml.split("<version>")
        .skip(1)
        .filter_map(|s| s.split("</version>").next())
        .map(str::trim)
        .find(|s| s.starts_with(&prefix))
        .map(|s| s[minecraft.len() + 1..].to_owned())
}

fn installer_url(loader: CatalogLoader, minecraft: &str, v: &str) -> String {
    match loader {
        CatalogLoader::Forge => format!(
            "https://maven.minecraftforge.net/net/minecraftforge/forge/{minecraft}-{v}/forge-{minecraft}-{v}-installer.jar"
        ),
        _ => format!(
            "https://maven.neoforged.net/releases/net/neoforged/neoforge/{v}/neoforge-{v}-installer.jar"
        ),
    }
}

/// Forge moderno (1.13 en adelante) solo está instalado si su instalador terminó y generó el jar
/// `-client`. Un intento que falló a medias dejaba la versión escrita y el juego no arrancaba
/// («Missing minecraft resource»): así se vuelve a instalar.
fn forge_complete(layout: &Layout, loader: CatalogLoader, minecraft: &str, v: &str, c: &ChildJson) -> bool {
    if loader != CatalogLoader::Forge || c.main_class == "net.minecraft.launchwrapper.Launch" {
        return true;
    }
    let full = format!("{minecraft}-{v}");
    layout
        .libraries()
        .join(format!("net/minecraftforge/forge/{full}/forge-{full}-client.jar"))
        .is_file()
}

#[allow(clippy::too_many_arguments)]
fn run_installer(
    layout: &Layout,
    base: &Installed,
    loader: CatalogLoader,
    minecraft: &str,
    loader_version: &str,
    platform: Platform,
    fetcher: &dyn Fetcher,
    cancel: &Cancel,
    step: &dyn Fn(String),
) -> Result<(), McError> {
    let label = name(loader);
    if !loader_version
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
        || loader_version.is_empty()
    {
        return Err(McError::new(
            McErrorCode::VersionNotFound,
            format!("«{loader_version}» no es una versión de {label} válida."),
        ));
    }
    step(format!("instalador de {label}"));
    let missing = |e: &McError| e.code == McErrorCode::Network && e.message.contains("respondió 4");
    let mut url = installer_url(loader, minecraft, loader_version);
    let mut hash = get(fetcher, &format!("{url}.sha1"), 1024, cancel);
    if loader == CatalogLoader::Forge && hash.as_ref().err().map_or(false, missing) {
        let xml = get(fetcher, crate::catalog::FORGE_METADATA, MAX_META, cancel)?;
        if let Some(full) = forge_suffixed(&String::from_utf8_lossy(&xml), minecraft, loader_version)
        {
            url = installer_url(loader, minecraft, &full);
            hash = get(fetcher, &format!("{url}.sha1"), 1024, cancel);
        }
    }
    let expected = hash.map_err(|e| {
        if missing(&e) {
            McError::new(
                McErrorCode::VersionNotFound,
                format!("{label} {loader_version} no existe para Minecraft {minecraft}."),
            )
        } else {
            e
        }
    })?;
    let expected = String::from_utf8_lossy(&expected)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let dir = layout.root().join("kero-installers");
    let jar = dir.join(format!(
        "{}-{loader_version}-installer.jar",
        label.to_lowercase()
    ));
    if file_sha1(&jar).as_deref() != Some(expected.as_str()) {
        let bytes = get(fetcher, &url, 64 * 1024 * 1024, cancel)?;
        if hex_sha1(&bytes) != expected {
            return Err(McError::new(
                McErrorCode::DownloadCorrupt,
                format!("El instalador de {label} no coincide con su hash publicado."),
            ));
        }
        write_atomic(&jar, &bytes)?;
    }
    // Forge antiguo (≤ 1.12): el instalador no tiene modo consola. Trae la versión y el jar
    // universal dentro; se colocan igual que lo haría él.
    if loader == CatalogLoader::Forge && legacy_forge(&jar, layout, child_id(loader, minecraft, loader_version).as_str(), minecraft)? {
        return Ok(());
    }
    // El instalador exige este archivo en la carpeta de destino.
    let profiles = layout.root().join("launcher_profiles.json");
    if !profiles.exists() {
        write_atomic(&profiles, b"{\"profiles\":{}}")?;
    }
    step(format!(
        "{label} {loader_version} (puede tardar unos minutos)"
    ));
    let flag = match loader {
        CatalogLoader::Forge => "--installClient",
        _ => "--install-client",
    };
    let log_path = dir.join(format!("{}-{loader_version}.log", label.to_lowercase()));
    // Forge 1.13.x: con el Java 8 de Mojang (8u51) sus jars no pasan su propia comprobación
    // («Processor failed, invalid outputs»); con Java 16 sí. Solo el instalador usa ese Java.
    let installer_java = if loader == CatalogLoader::Forge && (minecraft == "1.13" || minecraft.starts_with("1.13.")) {
        step("Java para el instalador de Forge".to_owned());
        // Si Mojang no publica ese Java para este sistema, se intenta con el de la versión.
        match crate::install::runtime_java(layout, "java-runtime-alpha", platform, fetcher, cancel) {
            Ok(j) => j,
            Err(e) if e.code == McErrorCode::Cancelled => return Err(e),
            Err(_) => base.java.clone(),
        }
    } else {
        base.java.clone()
    };
    let (ok, tail) = run_java(&installer_java, &jar, flag, layout.root(), &log_path, cancel)?;
    if !ok {
        // El instalador escribe la versión antes de sus procesos: si falla a medias, se borra para
        // que el próximo intento vuelva a instalar en vez de arrancar un Forge roto.
        let _ = fs::remove_file(layout.version_json(&child_id(loader, minecraft, loader_version)));
        return Err(McError::new(
            McErrorCode::LaunchFailed,
            format!(
                "El instalador de {label} falló. Registro: {}\n{}",
                log_path.display(),
                tail
            ),
        ));
    }
    Ok(())
}

/// Instala Forge antiguo sin ejecutarlo: `install_profile.json` con `versionInfo` (la versión
/// hija) e `install.filePath` (el jar universal, que va a `libraries/` en `install.path`).
/// Devuelve `false` si el instalador es moderno.
fn legacy_forge(jar: &Path, layout: &Layout, id: &str, minecraft: &str) -> Result<bool, McError> {
    let bad = |why: &str| {
        McError::new(
            McErrorCode::DownloadCorrupt,
            format!("El instalador de Forge no se pudo leer: {why}"),
        )
    };
    let file = fs::File::open(jar).map_err(|e| McError::io("No se pudo abrir el instalador", &e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| bad("no es un jar"))?;
    let mut text = String::new();
    zip.by_name("install_profile.json")
        .map_err(|_| bad("sin install_profile.json"))?
        .read_to_string(&mut text)
        .map_err(|_| bad("install_profile.json"))?;
    let profile: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| bad("install_profile.json"))?;
    let (Some(info), Some(install)) = (profile.get("versionInfo"), profile.get("install")) else {
        return Ok(false);
    };
    let coord = install["path"].as_str().ok_or_else(|| bad("sin install.path"))?;
    let inner = install["filePath"].as_str().ok_or_else(|| bad("sin install.filePath"))?;
    let rel = maven_path(coord).ok_or_else(|| bad("install.path no válido"))?;
    let dest = safe_join(&layout.libraries(), &rel)?;
    let mut bytes = Vec::new();
    zip.by_name(inner)
        .map_err(|_| bad("sin el jar universal"))?
        .read_to_end(&mut bytes)
        .map_err(|_| bad("jar universal"))?;
    write_atomic(&dest, &bytes)?;
    let mut info = info.clone();
    info["id"] = serde_json::Value::String(id.to_owned());
    if info.get("inheritsFrom").and_then(|v| v.as_str()).is_none() {
        info["inheritsFrom"] = serde_json::Value::String(minecraft.to_owned());
    }
    let out = serde_json::to_vec_pretty(&info).map_err(|_| bad("versionInfo"))?;
    write_atomic(&layout.version_json(id), &out)?;
    Ok(true)
}

fn run_java(
    java: &Path,
    jar: &Path,
    flag: &str,
    root: &Path,
    log_path: &PathBuf,
    cancel: &Cancel,
) -> Result<(bool, String), McError> {
    let mut cmd = Command::new(java);
    cmd.arg("-jar")
        .arg(jar)
        .arg(flag)
        .arg(root)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| {
        McError::new(
            McErrorCode::LaunchFailed,
            format!("No se pudo iniciar Java: {e}"),
        )
    })?;
    let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let mut readers = Vec::new();
    let streams: Vec<Box<dyn Read + Send>> = vec![
        Box::new(child.stdout.take().expect("piped")),
        Box::new(child.stderr.take().expect("piped")),
    ];
    for s in streams {
        let lines = lines.clone();
        readers.push(std::thread::spawn(move || {
            for l in BufReader::new(s).lines().map_while(Result::ok) {
                lines.lock().unwrap().push(l);
            }
        }));
    }
    let status = loop {
        if cancel.is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(McError::new(
                McErrorCode::Cancelled,
                "Instalación cancelada. Puedes volver a intentarlo cuando quieras.",
            ));
        }
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => std::thread::sleep(Duration::from_millis(150)),
            Err(e) => return Err(McError::io("No se pudo esperar al instalador", &e)),
        }
    };
    for r in readers {
        let _ = r.join();
    }
    let all = lines.lock().unwrap().join("\n");
    let _ = fs::write(log_path, &all);
    let tail: Vec<&str> = all.lines().rev().take(8).collect();
    let tail = tail.into_iter().rev().collect::<Vec<_>>().join("\n");
    Ok((status.success(), tail))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maven_paths() {
        assert_eq!(
            maven_path("net.fabricmc:fabric-loader:0.16.9").unwrap(),
            "net/fabricmc/fabric-loader/0.16.9/fabric-loader-0.16.9.jar"
        );
        assert_eq!(
            maven_path("a.b:c:1:natives@zip").unwrap(),
            "a/b/c/1/c-1-natives.zip"
        );
        assert!(maven_path("bad").is_none());
        assert_eq!(lib_key("org.ow2.asm:asm:9.6"), "org.ow2.asm:asm");
    }

    #[test]
    fn old_forge_versions_have_a_suffix() {
        let xml = "<versions>
            <version>1.8.9-11.15.1.23180-1.8.9</version>
            <version>1.8.9-11.15.1.2318-1.8.9</version>
            <version>1.7.10-10.13.4.1614-1.7.10</version>
            <version>1.12.2-14.23.5.2860</version></versions>";
        assert_eq!(
            forge_suffixed(xml, "1.8.9", "11.15.1.2318").as_deref(),
            Some("11.15.1.2318-1.8.9")
        );
        assert_eq!(forge_suffixed(xml, "1.12.2", "14.23.5.2860"), None);
        assert_eq!(forge_suffixed(xml, "1.8.9", "11.15.1"), None);
    }

    #[test]
    fn child_ids() {
        assert_eq!(
            child_id(CatalogLoader::Forge, "1.21.1", "52.1.21"),
            "1.21.1-forge-52.1.21"
        );
        assert_eq!(
            child_id(CatalogLoader::Neoforge, "1.21.1", "21.1.268"),
            "neoforge-21.1.268"
        );
    }
}
