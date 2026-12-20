//! Ajustes › Minecraft: opciones del juego con las que empieza cada perfil nuevo (1.21 en adelante).
//!
//! Se guardan tal como van en `options.txt` (`clave:valor`) y solo las que el usuario cambió. Al
//! crear un perfil se escribe un `options.txt` corto; Minecraft completa el resto al abrirse. Un
//! `options.txt` que ya existe solo se cambia con «Aplicar mis opciones» ([`apply`]), que antes
//! guarda una copia.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;

/// `clave de options.txt` → valor.
pub type GameOptions = BTreeMap<String, String>;

const FILE: &str = "options.txt";
/// Versión de datos de la 1.21. El archivo se escribe siempre con ese formato y Minecraft lo
/// convierte si es más nuevo. Sin esta línea lo trataría como anterior a la 1.13.
const FORMAT: u32 = 3953;
const MAX_BYTES: u64 = 1024 * 1024;

/// Opciones propias de los modpacks que traen su configuración con un mod: si están, mandan.
const PACK_DEFAULTS: [&str; 2] = ["config/defaultoptions/options.txt", "config/yosbr/options.txt"];

const SOUNDS: [&str; 11] = [
    "master", "music", "record", "weather", "block", "hostile", "neutral", "player", "ambient",
    "voice", "ui",
];
const SWITCHES: [&str; 6] = [
    "enableVsync", "bobView", "invertYMouse", "autoJump", "toggleCrouch", "toggleSprint",
];
const KEYS: [&str; 27] = [
    "forward", "back", "left", "right", "jump", "sneak", "sprint", "attack", "use", "pickItem",
    "inventory", "swapOffhand", "drop", "chat", "command", "playerlist", "togglePerspective",
    "screenshot", "hotbar.1", "hotbar.2", "hotbar.3", "hotbar.4", "hotbar.5", "hotbar.6",
    "hotbar.7", "hotbar.8", "hotbar.9",
];

fn int(v: &str, min: i32, max: i32) -> bool {
    v.parse::<i32>().is_ok_and(|n| (min..=max).contains(&n))
}

fn float(v: &str, min: f64, max: f64) -> bool {
    v.parse::<f64>().is_ok_and(|n| (min..=max).contains(&n))
}

/// `true` si la opción es de las que se pueden elegir y su valor le vale a Minecraft.
pub fn valid(key: &str, value: &str) -> bool {
    let plain = |s: &str, extra: char| {
        !s.is_empty()
            && s.len() <= 40
            && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == extra)
    };
    if let Some(s) = key.strip_prefix("soundCategory_") {
        return SOUNDS.contains(&s) && float(value, 0.0, 1.0);
    }
    if let Some(k) = key.strip_prefix("key_key.") {
        return KEYS.contains(&k)
            && ["key.keyboard.", "key.mouse."]
                .iter()
                .any(|p| value.strip_prefix(p).is_some_and(|v| plain(v, '.')));
    }
    if SWITCHES.contains(&key) {
        return value == "true" || value == "false";
    }
    match key {
        "guiScale" => int(value, 0, 10),
        "renderDistance" => int(value, 2, 32),
        "simulationDistance" => int(value, 5, 32),
        "maxFps" => int(value, 10, 260),
        "fov" => float(value, -1.0, 1.0),
        "gamma" | "mouseSensitivity" => float(value, 0.0, 1.0),
        "lang" => value.contains('_') && plain(value, '_'),
        _ => false,
    }
}

/// Minecraft 1.21 o posterior, incluidas las versiones por año (26.1) y sus versiones de prueba.
pub fn supported(minecraft: &str) -> bool {
    let number = |s: &str| {
        let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<u32>().ok()
    };
    // Snapshots antiguos: `25w31a`.
    if let Some((year, _)) = minecraft.split_once('w') {
        if let Ok(y) = year.parse::<u32>() {
            return y >= 25;
        }
    }
    let mut parts = minecraft.split('.');
    match (parts.next().and_then(number), parts.next().and_then(number)) {
        (Some(1), Some(minor)) => minor >= 21,
        (Some(major), Some(_)) => major >= 26,
        _ => false,
    }
}

/// Saca de un `options.txt` las opciones conocidas con un valor válido. Las teclas anteriores a la
/// 1.13 (números) no pasan.
pub fn parse(text: &str) -> GameOptions {
    text.lines()
        .filter_map(|l| l.trim().split_once(':'))
        .map(|(k, v)| (k, if k == "lang" { v.to_ascii_lowercase() } else { v.to_owned() }))
        .filter(|(k, v)| valid(k, v))
        .map(|(k, v)| (k.to_owned(), v))
        .collect()
}

/// Opciones conocidas del perfil cuya carpeta es `game_dir`. `None` si aún no tiene `options.txt`.
pub fn read(game_dir: &Path) -> io::Result<Option<GameOptions>> {
    let mut bytes = Vec::new();
    match fs::File::open(game_dir.join(FILE)) {
        Ok(f) => f.take(MAX_BYTES).read_to_end(&mut bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    Ok(Some(parse(&String::from_utf8_lossy(&bytes))))
}

/// Escribe las opciones en un perfil recién creado. `false` si no hacía falta o no se debe: no hay
/// ninguna elegida, la versión es anterior a la 1.21 o el perfil (un modpack) ya trae las suyas.
pub fn write_new(game_dir: &Path, minecraft: &str, options: &GameOptions) -> io::Result<bool> {
    let mut body = format!("version:{FORMAT}\n");
    let mut any = false;
    for (k, v) in options.iter().filter(|(k, v)| valid(k, v)) {
        body.push_str(&format!("{k}:{v}\n"));
        any = true;
    }
    if !any || !supported(minecraft) || PACK_DEFAULTS.iter().any(|f| game_dir.join(f).exists()) {
        return Ok(false);
    }
    fs::create_dir_all(game_dir)?;
    let path = game_dir.join(FILE);
    let mut file = match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(e),
    };
    if let Err(e) = file.write_all(body.as_bytes()) {
        drop(file);
        let _ = fs::remove_file(&path);
        return Err(e);
    }
    Ok(true)
}

/// Copia que deja [`apply`] del `options.txt` anterior (la última; se pisa en cada uso).
pub const BACKUP: &str = "options.txt.copia-kero";

/// «Aplicar mis opciones» a un perfil que ya existe (1.21 en adelante): cambia o añade solo las
/// opciones elegidas y deja el resto del archivo igual. Antes copia el archivo a [`BACKUP`].
/// Devuelve cuántas opciones cambiaron. Si el perfil aún no tiene `options.txt`, lo crea (aunque el
/// modpack traiga las suyas: el usuario lo pidió).
pub fn apply(game_dir: &Path, minecraft: &str, options: &GameOptions) -> io::Result<usize> {
    if !supported(minecraft) {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "solo Minecraft 1.21 o más nuevo"));
    }
    let chosen: Vec<(&String, &String)> = options.iter().filter(|(k, v)| valid(k, v)).collect();
    if chosen.is_empty() {
        return Ok(0);
    }
    let path = game_dir.join(FILE);
    let old = match fs::File::open(&path) {
        Ok(f) => {
            if f.metadata()?.len() > MAX_BYTES {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "options.txt demasiado grande"));
            }
            let mut text = String::new();
            f.take(MAX_BYTES).read_to_string(&mut text)?;
            Some(text)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let mut changed = 0;
    let body = match &old {
        None => {
            changed = chosen.len();
            let mut b = format!("version:{FORMAT}\n");
            for (k, v) in &chosen {
                b.push_str(&format!("{k}:{v}\n"));
            }
            b
        }
        Some(text) => {
            let mut done = std::collections::BTreeSet::new();
            let mut b = String::with_capacity(text.len() + 256);
            for line in text.lines() {
                let key = line.split_once(':').map(|(k, _)| k.trim());
                match key.and_then(|k| options.get_key_value(k)).filter(|(k, v)| valid(k, v)) {
                    Some((k, v)) if done.insert(k.as_str()) => {
                        if line.split_once(':').map(|(_, old)| old) != Some(v.as_str()) {
                            changed += 1;
                        }
                        b.push_str(&format!("{k}:{v}\n"));
                    }
                    // Repetida: Minecraft usa la última; se quita para que gane la elegida.
                    Some(_) => {}
                    None => {
                        b.push_str(line);
                        b.push('\n');
                    }
                }
            }
            for (k, v) in &chosen {
                if !done.contains(k.as_str()) {
                    b.push_str(&format!("{k}:{v}\n"));
                    changed += 1;
                }
            }
            b
        }
    };
    if changed == 0 {
        return Ok(0);
    }
    fs::create_dir_all(game_dir)?;
    if let Some(text) = &old {
        fs::write(game_dir.join(BACKUP), text)?;
    }
    let tmp = game_dir.join("options.txt.kero-tmp");
    fs::write(&tmp, body)?;
    if let Err(e) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(list: &[(&str, &str)]) -> GameOptions {
        list.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("kero-gameopt-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn only_known_options_with_good_values() {
        for (k, v) in [
            ("soundCategory_master", "0.3"),
            ("fov", "-0.5"),
            ("maxFps", "260"),
            ("lang", "es_mx"),
            ("key_key.hotbar.9", "key.keyboard.9"),
            ("key_key.sprint", "key.mouse.4"),
            ("toggleSprint", "true"),
        ] {
            assert!(valid(k, v), "{k}:{v}");
        }
        for (k, v) in [
            ("soundCategory_master", "1.5"),
            ("soundCategory_master", "NaN"),
            ("soundCategory_otro", "1.0"),
            ("guiScale", "tres"),
            ("toggleSprint", "quizás"),
            ("key_key.forward", "17"),
            ("key_key.forward", "key.keyboard.w\nlang:xx"),
            ("lang", "../es"),
            ("resourcePacks", "[]"),
            ("lastServer", "a.example"),
        ] {
            assert!(!valid(k, v), "{k}:{v}");
        }
    }

    #[test]
    fn apply_changes_only_the_chosen_ones_and_keeps_a_copy() {
        let d = tmp("apply");
        let old = "version:4189\nfov:0.0\nlastServer:mi.server\nresourcePacks:[\"vanilla\",\"file/x.zip\"]\nfov:0.2\nlang:en_us\n";
        fs::write(d.join(FILE), old).unwrap();
        let o = opts(&[("fov", "0.5"), ("lang", "en_us"), ("toggleSprint", "true"), ("guiScale", "mal")]);
        assert_eq!(apply(&d, "1.21.4", &o).unwrap(), 2);
        let new = fs::read_to_string(d.join(FILE)).unwrap();
        assert_eq!(
            new,
            "version:4189\nfov:0.5\nlastServer:mi.server\nresourcePacks:[\"vanilla\",\"file/x.zip\"]\nlang:en_us\ntoggleSprint:true\n"
        );
        assert_eq!(fs::read_to_string(d.join(BACKUP)).unwrap(), old);
        // Otra vez: nada cambia, la copia sigue siendo la de antes.
        assert_eq!(apply(&d, "1.21.4", &o).unwrap(), 0);
        assert_eq!(fs::read_to_string(d.join(BACKUP)).unwrap(), old);
        // Versión vieja: no se toca.
        assert!(apply(&d, "1.20.1", &o).is_err());
        // Sin options.txt: se crea.
        let e = tmp("apply-new");
        assert_eq!(apply(&e, "26.1", &o).unwrap(), 3);
        assert!(fs::read_to_string(e.join(FILE)).unwrap().starts_with("version:3953\n"));
        assert!(!e.join(BACKUP).exists());
    }

    #[test]
    fn versions_from_1_21() {
        for v in ["1.21", "1.21.11", "1.21-pre1", "26.1", "26.4", "26.1-snapshot-1", "25w31a"] {
            assert!(supported(v), "{v}");
        }
        for v in ["1.20.6", "1.8.9", "1.2.5", "23w13a", "b1.7.3", "", "26"] {
            assert!(!supported(v), "{v}");
        }
    }

    #[test]
    fn writes_once_and_never_over_another_file() {
        let d = tmp("write");
        let o = opts(&[("guiScale", "3"), ("fov", "0.5"), ("desconocida", "1")]);
        let game = d.join("Nuevo");
        assert!(write_new(&game, "1.21.1", &o).unwrap());
        let text = fs::read_to_string(game.join(FILE)).unwrap();
        assert_eq!(text, "version:3953\nfov:0.5\nguiScale:3\n");
        assert_eq!(read(&game).unwrap(), Some(opts(&[("guiScale", "3"), ("fov", "0.5")])));

        assert!(!write_new(&game, "1.21.1", &opts(&[("guiScale", "1")])).unwrap());
        assert_eq!(fs::read_to_string(game.join(FILE)).unwrap(), text);

        assert!(!write_new(&d.join("Viejo"), "1.20.1", &o).unwrap());
        assert!(!write_new(&d.join("Nada"), "1.21.1", &GameOptions::new()).unwrap());
        assert!(!d.join("Viejo").exists() && !d.join("Nada").exists());
        assert_eq!(read(&d.join("Nada")).unwrap(), None);

        // Un modpack que trae sus opciones con un mod.
        let pack = d.join("Pack");
        fs::create_dir_all(pack.join("config/defaultoptions")).unwrap();
        fs::write(pack.join(PACK_DEFAULTS[0]), "guiScale:2").unwrap();
        assert!(!write_new(&pack, "1.21.1", &o).unwrap());
        assert!(!pack.join(FILE).exists());
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn reads_old_and_new_files() {
        let o = parse(
            "version:4786\r\nguiScale:2\r\nkey_key.forward:key.keyboard.up\r\nlang:es_ES\r\n\
             lastServer:a.example\r\nresourcePacks:[\"x\"]\r\nkey_key.jump:57\r\nrota\r\n",
        );
        assert_eq!(
            o,
            opts(&[("guiScale", "2"), ("key_key.forward", "key.keyboard.up"), ("lang", "es_es")])
        );
    }
}
