//! Pruebas del comando `kero-import`. Solo carpetas temporales con datos falsos.

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use common::*;
use kero_storage::{LOCK_FILE, STATE_FILE};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kero-import"))
        .args(args)
        .output()
        .unwrap()
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn code_of(o: &Output) -> String {
    let out = stdout(o);
    let line = out
        .lines()
        .find_map(|l| l.trim().strip_prefix("--confirm "))
        .expect("la vista previa muestra --confirm");
    line.trim().to_owned()
}

#[test]
fn usage_errors() {
    assert_eq!(run(&[]).status.code(), Some(2));
    assert_eq!(
        run(&["--legacy-root", "x"]).status.code(),
        Some(2),
        "falta --dest"
    );
    assert_eq!(run(&["--dest", "x"]).status.code(), Some(2));
    assert_eq!(
        run(&["--legacy-root", "x", "--dest", "y", "--rarito"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        run(&[
            "--legacy-root",
            "x",
            "--dest",
            "y",
            "--all-profiles",
            "--profile",
            "z"
        ])
        .status
        .code(),
        Some(2)
    );
    assert_eq!(
        run(&["--legacy-root", "x", "--dest", "y", "--confirm", "abc"])
            .status
            .code(),
        Some(2),
        "--confirm sin selección"
    );
    let help = run(&["--help"]);
    assert_eq!(help.status.code(), Some(0));
    assert!(stdout(&help).contains("Códigos de salida"));
}

#[test]
fn preview_then_confirm_then_repeat() {
    let tmp = TempDir::new("cli-flow");
    let src = tmp.join("legacy");
    copy_dir(&fixture("normal"), &src);
    let dest = tmp.join("next");
    let before = snapshot(&src);
    let base = [
        "--legacy-root",
        s(&src),
        "--dest",
        s(&dest),
        "--all-profiles",
        "--settings",
    ];

    let preview = run(&base);
    assert_eq!(preview.status.code(), Some(0));
    let out = stdout(&preview);
    assert!(out.contains("SE CREARÁN (5)"), "{out}");
    assert!(out.contains("vista previa; no se escribió nada"));
    assert!(!dest.exists());
    let code = code_of(&preview);

    // Código equivocado: no escribe.
    let mut wrong = base.to_vec();
    wrong.extend(["--confirm", "0000000000000000"]);
    assert_eq!(run(&wrong).status.code(), Some(6));
    assert!(!dest.join(STATE_FILE).exists());

    let mut confirm = base.to_vec();
    confirm.extend(["--confirm", &code]);
    let applied = run(&confirm);
    assert_eq!(
        applied.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&applied.stderr)
    );
    let out = stdout(&applied);
    assert!(out.contains("Guardado en la revisión 1."), "{out}");
    assert!(out.contains("Perfiles creados: 5"));
    assert!(dest.join(STATE_FILE).exists());
    assert!(!dest.join(LOCK_FILE).exists());

    // El mismo código ya no vale: el destino cambió.
    assert_eq!(run(&confirm).status.code(), Some(6));

    let again = run(&base);
    assert_eq!(again.status.code(), Some(0));
    let out = stdout(&again);
    assert!(out.contains("YA IMPORTADOS (no se tocan) (5)"), "{out}");
    assert!(out.contains("El plan no tiene cambios"));
    assert_eq!(snapshot(&src), before, "el origen no cambia");
}

#[test]
fn selection_by_id() {
    let tmp = TempDir::new("cli-id");
    let src = tmp.join("legacy");
    copy_dir(&fixture("normal"), &src);
    let dest = tmp.join("next");

    let list = run(&["--legacy-root", s(&src), "--dest", s(&dest)]);
    assert_eq!(list.status.code(), Some(0));
    let out = stdout(&list);
    assert!(out.contains("SE CREARÁN (0)"));
    let id = out
        .lines()
        .find(|l| l.contains("«Neo»") && l.contains("[ ]"))
        .and_then(|l| l.split_whitespace().nth(2))
        .unwrap()
        .to_owned();

    let one = [
        "--legacy-root",
        s(&src),
        "--dest",
        s(&dest),
        "--profile",
        &id,
    ];
    let preview = run(&one);
    assert!(stdout(&preview).contains("SE CREARÁN (1)"));
    let code = code_of(&preview);
    let mut confirm = one.to_vec();
    confirm.extend(["--confirm", &code]);
    assert_eq!(run(&confirm).status.code(), Some(0));
    let state = fs::read_to_string(dest.join(STATE_FILE)).unwrap();
    assert!(state.contains(&id));
    assert!(!state.contains("Fabric Mods"));

    let bad = run(&[
        "--legacy-root",
        s(&src),
        "--dest",
        s(&dest),
        "--profile",
        "Neo",
    ]);
    assert_eq!(bad.status.code(), Some(2), "un nombre no es un ID");
}

#[test]
fn exit_codes_for_failures() {
    let tmp = TempDir::new("cli-codes");
    let src = tmp.join("legacy");
    copy_dir(&fixture("normal"), &src);

    // 3: origen no encontrado
    let o = run(&[
        "--legacy-root",
        s(&tmp.join("nada")),
        "--dest",
        s(&tmp.join("n")),
    ]);
    assert_eq!(o.status.code(), Some(3));
    // 4: sin datos válidos
    let empty = tmp.join("vacio");
    copy_dir(&fixture("corrupt_no_bak"), &empty);
    assert_eq!(
        run(&["--legacy-root", s(&empty), "--dest", s(&tmp.join("n"))])
            .status
            .code(),
        Some(4)
    );
    // 7: destino prohibido
    let inside = src.join("Next");
    assert_eq!(
        run(&[
            "--legacy-root",
            s(&src),
            "--dest",
            s(&inside),
            "--all-profiles"
        ])
        .status
        .code(),
        Some(7)
    );
    assert!(!inside.exists());
    // 8: almacén dañado
    let bad = tmp.join("dañado");
    fs::create_dir_all(&bad).unwrap();
    fs::write(bad.join(STATE_FILE), b"{roto").unwrap();
    assert_eq!(
        run(&["--legacy-root", s(&src), "--dest", s(&bad)])
            .status
            .code(),
        Some(8)
    );
    assert_eq!(fs::read(bad.join(STATE_FILE)).unwrap(), b"{roto");
    // 9: bloqueado
    let locked = tmp.join("bloqueado");
    let args = [
        "--legacy-root",
        s(&src),
        "--dest",
        s(&locked),
        "--all-profiles",
    ];
    let code = code_of(&run(&args));
    fs::create_dir_all(&locked).unwrap();
    fs::write(locked.join(LOCK_FILE), "pid=1\n").unwrap();
    let mut confirm = args.to_vec();
    confirm.extend(["--confirm", &code]);
    let o = run(&confirm);
    assert_eq!(o.status.code(), Some(9));
    assert!(String::from_utf8_lossy(&o.stderr).contains("bloqueo"));
    assert!(!locked.join(STATE_FILE).exists());
}
