//! Pruebas del comando `kero-inspect` (se ejecuta el binario real).

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use common::{fixture, snapshot, TempDir};

const SUMMARY: &str = "lectura solamente; no se modificó ningún dato";

fn inspect(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kero-inspect"))
        .args(args)
        .output()
        .expect("no se pudo ejecutar kero-inspect")
}

fn inspect_root(root: &Path) -> Output {
    inspect(&["--legacy-root".as_ref(), root.as_os_str()])
}

fn text(out: &Output) -> (String, String) {
    (
        String::from_utf8(out.stdout.clone()).expect("stdout UTF-8"),
        String::from_utf8(out.stderr.clone()).expect("stderr UTF-8"),
    )
}

/// Texto de una sección del informe (desde su título hasta la línea en blanco).
fn section<'a>(stdout: &'a str, title: &str) -> &'a str {
    let start = stdout
        .find(title)
        .unwrap_or_else(|| panic!("falta la sección {title}\n{stdout}"));
    let rest = &stdout[start..];
    &rest[..rest.find("\n\n").unwrap_or(rest.len())]
}

#[test]
fn normal_preview() {
    let out = inspect_root(&fixture("normal"));
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(0), "{stderr}");

    let perfiles = section(&stdout, "PERFILES ENCONTRADOS (5)");
    for name in ["Survival 1.21", "Fabric Mods", "Pack Ñandú", "Neo", "Quilt"] {
        assert!(perfiles.contains(name), "falta {name}");
    }
    assert!(perfiles.contains("Minecraft 1.20.4 · Fabric 0.15.11"));
    assert!(perfiles.contains("jugado: 2 h 1 min"));
    assert!(perfiles.contains("remoto https://cdn.modrinth.com/data/abc/icon.png"));

    assert!(section(&stdout, "ÚLTIMO PERFIL USADO").contains("Fabric Mods"));

    let config = section(&stdout, "CONFIGURACIÓN");
    assert!(config
        .contains("Nombre offline: Ñandú_07 (UUID offline: e136ffce-ba30-3412-a11c-39be0b9d9bb1)"));
    assert!(config.contains("Idioma: es-ES"));
    assert!(config.contains("1280 × 720"));
    assert!(config.contains("Fuente preferida: CurseForge"));
    assert!(config.contains("Sesión TecniStudio: no se importa"));

    let windows = section(&stdout, "RUTAS ABSOLUTAS DE WINDOWS DETECTADAS (5)");
    assert!(windows.contains(r"C:\Users\Test\AppData\Roaming\.TecniLauncher\Instances\Pack Ñandú"));

    let avisos = section(&stdout, "ADVERTENCIAS (6)");
    assert!(avisos.contains("perfil «Quilt»: memoria RAM no válida (0 MB)"));
    assert!(section(&stdout, "ENTRADAS OMITIDAS (0)").contains("(ninguna)"));

    assert!(
        stdout.trim_end().ends_with(&format!("Resumen: {SUMMARY}.")),
        "{stdout}"
    );
}

#[test]
fn messy_preview_lists_skipped_and_warnings() {
    let out = inspect_root(&fixture("messy"));
    let (stdout, _) = text(&out);
    assert_eq!(out.status.code(), Some(0));

    let omitidas = section(&stdout, "ENTRADAS OMITIDAS (6)");
    assert!(omitidas.contains("entrada #2 «Bueno»: nombre repetido"));
    assert!(omitidas.contains("entrada #4: no tiene nombre"));
    assert!(omitidas.contains("entrada #7 «TiposMalos»: campos con tipo incorrecto"));
    assert!(omitidas.contains("entrada #8: la entrada no es un perfil"));

    let avisos = section(&stdout, "ADVERTENCIAS");
    assert!(avisos.contains("perfil «Raro»: loader desconocido «LiteLoader»"));
    assert!(avisos.contains("perfil «SinLoader»: no tiene loader"));
    assert!(avisos.contains("idioma «fr-FR» no admitido"));
    assert!(avisos.contains("el último perfil usado («NoEsta»)"));
    assert!(section(&stdout, "ÚLTIMO PERFIL USADO").contains("(ninguno)"));
    assert!(stdout.contains(SUMMARY));
}

#[test]
fn backup_is_reported() {
    let out = inspect_root(&fixture("corrupt_with_bak"));
    let (stdout, _) = text(&out);
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout.contains("se usó la copia Data/perfiles.json.bak"));
    assert!(section(&stdout, "CONFIGURACIÓN").contains("no se pudo leer"));
}

#[test]
fn missing_folder_exits_3() {
    for root in [fixture("no_existe"), fixture("no_data")] {
        let out = inspect_root(&root);
        let (stdout, stderr) = text(&out);
        assert_eq!(out.status.code(), Some(3), "{}", root.display());
        assert!(stdout.is_empty());
        assert!(stderr.contains("no se encontraron datos del launcher anterior"));
        assert!(stderr.contains(SUMMARY));
    }
}

#[test]
fn no_valid_data_exits_4() {
    for name in ["empty", "corrupt_no_bak"] {
        let out = inspect_root(&fixture(name));
        let (stdout, stderr) = text(&out);
        assert_eq!(out.status.code(), Some(4), "{name}");
        assert!(stdout.contains("PERFILES ENCONTRADOS (0)"));
        assert!(stdout.contains(SUMMARY), "el informe se muestra igualmente");
        assert!(stderr.contains("no contiene perfiles ni configuración legibles"));
    }
}

#[test]
fn usage_errors_exit_2() {
    let root = fixture("normal");
    let cases: Vec<Vec<&std::ffi::OsStr>> = vec![
        vec![],
        vec!["--legacy-root".as_ref()],
        vec!["--otra".as_ref()],
        vec!["--legacy-root=".as_ref()],
        vec![
            "--legacy-root".as_ref(),
            root.as_os_str(),
            "--legacy-root".as_ref(),
            root.as_os_str(),
        ],
    ];
    for args in cases {
        let out = inspect(&args);
        let (_, stderr) = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(
            stderr.starts_with("error:") && stderr.contains("Uso: kero-inspect"),
            "{stderr}"
        );
    }
}

#[test]
fn help_and_equals_form() {
    let out = inspect(&["--help".as_ref()]);
    assert_eq!(out.status.code(), Some(0));
    assert!(text(&out).0.contains("--legacy-root <RUTA>"));

    let arg = format!("--legacy-root={}", fixture("normal").display());
    let out = inspect(&[arg.as_ref()]);
    assert_eq!(out.status.code(), Some(0));
    assert!(text(&out).0.contains("PERFILES ENCONTRADOS (5)"));
}

/// Rutas de Windows, Linux y macOS en el mismo archivo: la clasificación depende del texto,
/// no del sistema donde corre la prueba.
#[test]
fn path_styles_from_all_systems() {
    let root = TempDir::new("path_styles");
    let data = root.path().join("Data");
    fs::create_dir_all(&data).unwrap();
    let json = serde_json::json!([
        { "Nombre": "Win", "Version": "1.21.1", "TipoLoader": "Vanilla", "MemoriaRam": 2048,
          "RutaCarpeta": r"D:\Juegos\Kero\Win" },
        { "Nombre": "Red", "Version": "1.21.1", "TipoLoader": "Vanilla", "MemoriaRam": 2048,
          "RutaCarpeta": r"\\NAS\juegos\Red" },
        { "Nombre": "Linux", "Version": "1.21.1", "TipoLoader": "Vanilla", "MemoriaRam": 2048,
          "RutaCarpeta": "/home/kero/.local/share/KeroLauncher/instances/Linux" },
        { "Nombre": "Mac", "Version": "1.21.1", "TipoLoader": "Vanilla", "MemoriaRam": 2048,
          "RutaCarpeta": "/Users/kero/Library/Application Support/KeroLauncher/instances/Mac" }
    ]);
    fs::write(data.join("perfiles.json"), json.to_string()).unwrap();

    let out = inspect_root(root.path());
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(0), "{stderr}");

    let perfiles = section(&stdout, "PERFILES ENCONTRADOS (4)");
    assert!(perfiles.contains(r"Carpeta: D:\Juegos\Kero\Win [Windows (unidad)]"));
    assert!(perfiles.contains(r"Carpeta: \\NAS\juegos\Red [Windows (red/UNC)]"));
    assert!(perfiles.contains(
        "Carpeta: /home/kero/.local/share/KeroLauncher/instances/Linux [Unix (Linux/macOS)]"
    ));
    assert!(perfiles.contains(
        "Carpeta: /Users/kero/Library/Application Support/KeroLauncher/instances/Mac [Unix (Linux/macOS)]"
    ));

    let windows = section(&stdout, "RUTAS ABSOLUTAS DE WINDOWS DETECTADAS (2)");
    assert!(windows.contains("- Win: ") && windows.contains("- Red: "));
    assert!(!windows.contains("Linux") && !windows.contains("- Mac"));
    assert!(section(&stdout, "CONFIGURACIÓN").contains("no se pudo leer"));
}

/// Sesiones y secretos del WPF: ni se leen ni se muestran, y nada cambia en la carpeta.
#[test]
fn never_reads_secrets_nor_writes() {
    const MARKER: &str = "SECRETO-NO-MOSTRAR-1234";
    let root = TempDir::new("secrets");
    let data = root.path().join("Data");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(root.path().join("Instances").join("Uno")).unwrap();
    fs::write(
        data.join("perfiles.json"),
        serde_json::json!([{ "Nombre": "Uno", "Version": "1.21.1", "TipoLoader": "Vanilla", "MemoriaRam": 2048 }])
            .to_string(),
    )
    .unwrap();
    for f in [
        "secrets.bin",
        "tecni_session.bin",
        "tecni_session.json",
        "tcl_session.json",
        "analytics.json",
    ] {
        fs::write(
            data.join(f),
            format!("{{\"access_token\":\"{MARKER}\",\"refresh_token\":\"{MARKER}\"}}"),
        )
        .unwrap();
    }

    let before = snapshot(root.path());
    let out = inspect_root(root.path());
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(
        before,
        snapshot(root.path()),
        "kero-inspect modificó la carpeta"
    );

    let all = format!("{stdout}{stderr}");
    assert!(!all.contains(MARKER), "se mostró un secreto");
    for f in [
        "secrets.bin",
        "tecni_session",
        "tcl_session",
        "analytics.json",
    ] {
        assert!(!all.contains(f), "el informe menciona {f}");
    }
    assert!(section(&stdout, "PERFILES ENCONTRADOS (1)").contains("existe en este equipo: sí"));
}

#[test]
fn fixtures_untouched_by_command() {
    let root = fixture("");
    let before = snapshot(&root);
    for name in [
        "normal",
        "empty",
        "corrupt_with_bak",
        "corrupt_no_bak",
        "messy",
        "no_data",
        "no_existe",
    ] {
        let _ = inspect_root(&fixture(name));
    }
    assert_eq!(before, snapshot(&root));
}
