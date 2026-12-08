//! Pruebas del almacén. Solo carpetas temporales.

use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

use kero_storage::{
    commit, load, CommitOptions, LastPlayed, StoreError, StoreFile, StoreLock, LOCK_FILE,
    SCHEMA_VERSION, STATE_FILE,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p =
            std::env::temp_dir().join(format!("kero-storage-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn next_state(base: &StoreFile) -> StoreFile {
    let mut s = base.clone();
    s.revision += 1;
    s
}

#[test]
fn empty_destination_loads_as_empty_state_without_writing() {
    let t = TempDir::new("empty");
    let l = load(&t.0).unwrap();
    assert!(!l.existed);
    assert_eq!(l.state, StoreFile::empty());
    assert!(fs::read_dir(&t.0).unwrap().next().is_none());
    // Ni siquiera hace falta que exista.
    assert!(!load(&t.0.join("no-existe")).unwrap().existed);
}

#[test]
fn lock_is_exclusive_and_only_removes_its_own_file() {
    let t = TempDir::new("lock");
    let lock = StoreLock::acquire(&t.0).unwrap();
    assert!(matches!(
        StoreLock::acquire(&t.0),
        Err(StoreError::Locked { .. })
    ));
    // Si alguien sustituye el archivo, al soltar no se borra el ajeno.
    fs::write(t.0.join(LOCK_FILE), "pid=otro\n").unwrap();
    drop(lock);
    assert_eq!(
        fs::read_to_string(t.0.join(LOCK_FILE)).unwrap(),
        "pid=otro\n"
    );
    fs::remove_file(t.0.join(LOCK_FILE)).unwrap();
    drop(StoreLock::acquire(&t.0).unwrap());
    assert!(!t.0.join(LOCK_FILE).exists());
}

#[test]
fn commit_round_trip_and_backup() {
    let t = TempDir::new("commit");
    let lock = StoreLock::acquire(&t.0).unwrap();
    let base = load(&t.0).unwrap();
    let r1 = commit(
        &lock,
        &base,
        &next_state(&base.state),
        &CommitOptions::default(),
    )
    .unwrap();
    assert_eq!(r1.revision, 1);
    assert!(r1.backup.is_none());
    let first = fs::read(t.0.join(STATE_FILE)).unwrap();

    let base = load(&t.0).unwrap();
    let r2 = commit(
        &lock,
        &base,
        &next_state(&base.state),
        &CommitOptions::default(),
    )
    .unwrap();
    assert_eq!(r2.revision, 2);
    assert_eq!(fs::read(r2.backup.unwrap()).unwrap(), first);
    assert_eq!(load(&t.0).unwrap().state.revision, 2);
}

#[test]
fn commit_refuses_wrong_revision_or_changed_base() {
    let t = TempDir::new("refuse");
    let lock = StoreLock::acquire(&t.0).unwrap();
    let base = load(&t.0).unwrap();

    let mut skip = base.state.clone();
    skip.revision = 5;
    assert!(matches!(
        commit(&lock, &base, &skip, &CommitOptions::default()),
        Err(StoreError::VerifyFailed { .. })
    ));
    assert!(!t.0.join(STATE_FILE).exists());

    // Otro proceso escribió entre la lectura y el guardado.
    fs::write(
        t.0.join(STATE_FILE),
        br#"{"schema_version":1,"revision":1,"profiles":[],"settings":null,"imports":[]}"#,
    )
    .unwrap();
    let theirs = fs::read(t.0.join(STATE_FILE)).unwrap();
    assert!(matches!(
        commit(
            &lock,
            &base,
            &next_state(&base.state),
            &CommitOptions::default()
        ),
        Err(StoreError::Changed)
    ));
    assert_eq!(fs::read(t.0.join(STATE_FILE)).unwrap(), theirs);
}

#[test]
fn state_that_is_a_directory_is_not_used() {
    let t = TempDir::new("dir-state");
    fs::create_dir(t.0.join(STATE_FILE)).unwrap();
    assert!(matches!(load(&t.0), Err(StoreError::Corrupt { .. })));
}

#[cfg(unix)]
#[test]
fn state_symlink_is_rejected() {
    let t = TempDir::new("link-state");
    let real = t.0.join("otro.json");
    fs::write(
        &real,
        br#"{"schema_version":1,"revision":0,"profiles":[],"settings":null,"imports":[]}"#,
    )
    .unwrap();
    std::os::unix::fs::symlink(&real, t.0.join(STATE_FILE)).unwrap();
    assert!(matches!(load(&t.0), Err(StoreError::UnexpectedLink { .. })));
}

#[test]
fn schema_1_is_read_and_saved_as_schema_2() {
    let dir = TempDir::new("schema1");
    fs::write(
        dir.0.join(STATE_FILE),
        br#"{"schema_version":1,"revision":4,"profiles":[],"settings":null,"imports":[]}"#,
    )
    .unwrap();
    let base = load(&dir.0).unwrap();
    assert_eq!(base.state.schema_version, SCHEMA_VERSION);
    assert_eq!(base.state.last_played, None);
    let lock = StoreLock::acquire(&dir.0).unwrap();
    let mut next = base.state.clone();
    next.revision = 5;
    next.last_played = Some(LastPlayed {
        profile_id: "x".into(),
        at_unix: 1,
    });
    commit(&lock, &base, &next, &CommitOptions::default()).unwrap();
    drop(lock);
    let text = fs::read_to_string(dir.0.join(STATE_FILE)).unwrap();
    assert!(text.contains("\"schema_version\": 2"));
    assert_eq!(load(&dir.0).unwrap().state.last_played, next.last_played);

    // `last_played` en un archivo que dice ser del esquema 1: dañado, no se adivina.
    fs::write(
        dir.0.join(STATE_FILE),
        br#"{"schema_version":1,"revision":4,"profiles":[],"settings":null,"imports":[],"last_played":null}"#,
    )
    .unwrap();
    assert!(matches!(load(&dir.0), Err(StoreError::Corrupt { .. })));
}
