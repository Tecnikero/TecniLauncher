//! Pruebas del asistente de importación. Todo en carpetas temporales con datos falsos.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

use kero_storage::{CommitOptions, FailPoint, LOCK_FILE, STATE_FILE};
use kero_view::library_view;
use kero_wizard::{run_apply, ApplyOptions, ImportWizard, PlanView, WizardErrorCode};
use serde_json::Value;

// --- utilidades --------------------------------------------------------------------------------

struct TempDir(PathBuf);

static COUNTER: AtomicU32 = AtomicU32::new(0);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!(
            "kero-wizard-{tag}-{}-{nanos}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&p).unwrap();
        Self(kero_storage::canonical(&p).unwrap())
    }
    fn join(&self, s: &str) -> PathBuf {
        self.0.join(s)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kero-legacy/tests/fixtures")
        .join(name)
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            fs::copy(e.path(), t).unwrap();
        }
    }
}

type Snapshot = BTreeMap<PathBuf, (Vec<u8>, Option<SystemTime>)>;

fn snapshot(dir: &Path) -> Snapshot {
    fn walk(dir: &Path, out: &mut Snapshot) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                out.insert(p.clone(), (Vec::new(), None));
                walk(&p, out);
            } else {
                let m = fs::metadata(&p).unwrap().modified().ok();
                out.insert(p.clone(), (fs::read(&p).unwrap(), m));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, &mut out);
    out
}

/// Origen (copia del fixture) y destino vacío, ya elegidos en el asistente.
struct Setup {
    tmp: TempDir,
    src: PathBuf,
    dest: PathBuf,
    wiz: ImportWizard,
}

fn setup(fixture_name: &str) -> Setup {
    let tmp = TempDir::new(fixture_name);
    let src = tmp.join("legacy");
    copy_dir(&fixture(fixture_name), &src);
    let dest = tmp.join("next");
    fs::create_dir_all(&dest).unwrap();
    let mut wiz = ImportWizard::new();
    wiz.set_source(&src).unwrap();
    wiz.set_dest(&dest).unwrap();
    Setup {
        tmp,
        src,
        dest,
        wiz,
    }
}

fn ids_by_name(s: &mut Setup, names: &[&str]) -> Vec<String> {
    let preview = kero_view::legacy_preview_view(&s.src).unwrap();
    names
        .iter()
        .map(|n| {
            preview
                .profiles
                .iter()
                .find(|p| p.name == *n)
                .unwrap_or_else(|| panic!("no existe {n}"))
                .id
                .clone()
        })
        .collect()
}

fn all_ids(s: &Setup) -> Vec<String> {
    kero_view::legacy_preview_view(&s.src)
        .unwrap()
        .profiles
        .into_iter()
        .map(|p| p.id)
        .collect()
}

fn status_of<'a>(plan: &'a PlanView, name: &str) -> &'a str {
    plan.profiles
        .iter()
        .find(|p| p.profile.name == name)
        .unwrap()
        .status
}

fn state(dest: &Path) -> Value {
    serde_json::from_slice(&fs::read(dest.join(STATE_FILE)).unwrap()).unwrap()
}

fn no_opts() -> ApplyOptions {
    ApplyOptions::default()
}

fn fail_at(p: FailPoint) -> ApplyOptions {
    ApplyOptions {
        commit: CommitOptions { fail_at: Some(p) },
    }
}

// --- pruebas -----------------------------------------------------------------------------------

#[test]
fn selective_import_of_profiles_and_settings() {
    let mut s = setup("normal");
    let ids = ids_by_name(&mut s, &["Survival 1.21", "Neo"]);
    let plan = s.wiz.prepare(ids.clone(), false).unwrap();
    assert_eq!(plan.summary.create, 2);
    assert_eq!(plan.summary.not_selected, 3);
    assert_eq!(plan.settings.status, "not_selected");
    assert_eq!(status_of(&plan, "Fabric Mods"), "not_selected");
    // Destino sin estado: se crea state.json y nada más.
    assert_eq!(plan.writes[0].action, "create");
    assert!(plan.writes[0].path.ends_with(STATE_FILE));

    let r = s.wiz.apply(&plan.token, &no_opts()).unwrap();
    assert!(r.verified);
    assert!(!r.settings_applied);
    assert_eq!(
        r.created
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        ["Survival 1.21", "Neo"]
    );
    let st = state(&s.dest);
    assert_eq!(st["profiles"].as_array().unwrap().len(), 2);
    assert!(st["settings"].is_null());

    // Después, solo los ajustes: se guardan sin tocar los perfiles.
    let plan = s.wiz.prepare(Vec::new(), true).unwrap();
    assert_eq!(plan.summary.create, 0);
    assert_eq!(plan.settings.status, "apply");
    assert_eq!(plan.writes[0].action, "backup");
    let r = s.wiz.apply(&plan.token, &no_opts()).unwrap();
    assert!(r.settings_applied);
    assert!(r.backup.is_some());
    let st = state(&s.dest);
    assert_eq!(st["profiles"].as_array().unwrap().len(), 2);
    assert!(st["settings"].is_object());
}

#[test]
fn cancelling_before_applying_writes_nothing() {
    let mut s = setup("normal");
    let before_src = snapshot(&s.src);
    let before_dest = snapshot(&s.dest);
    let plan = s.wiz.prepare(all_ids(&s), true).unwrap();
    s.wiz.cancel().unwrap();
    let err = s.wiz.apply(&plan.token, &no_opts()).unwrap_err();
    assert_eq!(err.code, WizardErrorCode::PlanExpired);
    assert_eq!(snapshot(&s.src), before_src);
    assert_eq!(snapshot(&s.dest), before_dest);
    assert!(!s.dest.join(STATE_FILE).exists());

    // Cerrar el asistente también anula el plan.
    let plan = s.wiz.prepare(all_ids(&s), true).unwrap();
    s.wiz.reset().unwrap();
    assert!(!s.wiz.has_pending_plan());
    assert_eq!(
        s.wiz.apply(&plan.token, &no_opts()).unwrap_err().code,
        WizardErrorCode::PlanExpired
    );
    assert_eq!(snapshot(&s.dest), before_dest);
}

#[test]
fn repeating_does_not_duplicate() {
    let mut s = setup("normal");
    let plan = s.wiz.prepare(all_ids(&s), true).unwrap();
    s.wiz.apply(&plan.token, &no_opts()).unwrap();
    let first = fs::read(s.dest.join(STATE_FILE)).unwrap();

    let again = s.wiz.prepare(all_ids(&s), true).unwrap();
    assert_eq!(again.summary.create, 0);
    assert_eq!(again.summary.already_imported, 5);
    assert_eq!(again.settings.status, "already_imported");
    assert!(!again.has_changes);
    assert!(again.writes.is_empty());
    let err = s.wiz.apply(&again.token, &no_opts()).unwrap_err();
    assert_eq!(err.code, WizardErrorCode::NothingToImport);
    assert_eq!(fs::read(s.dest.join(STATE_FILE)).unwrap(), first);
}

#[test]
fn existing_changes_in_next_are_kept() {
    let mut s = setup("normal");
    let ids = ids_by_name(&mut s, &["Neo"]);
    let plan = s.wiz.prepare(ids, false).unwrap();
    s.wiz.apply(&plan.token, &no_opts()).unwrap();

    // El usuario renombra «Neo» en Next.
    let mut st = state(&s.dest);
    st["profiles"][0]["name"] = Value::from("Neo editado en Next");
    fs::write(
        s.dest.join(STATE_FILE),
        serde_json::to_vec_pretty(&st).unwrap(),
    )
    .unwrap();

    let plan = s.wiz.prepare(all_ids(&s), false).unwrap();
    assert_eq!(status_of(&plan, "Neo"), "already_imported");
    s.wiz.apply(&plan.token, &no_opts()).unwrap();
    let st = state(&s.dest);
    let names: Vec<&str> = st["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 5);
    assert!(names.contains(&"Neo editado en Next"));
    assert!(!names.contains(&"Neo"));
}

#[test]
fn conflicts_and_skipped_entries_are_reported_and_not_written() {
    let mut s = setup("normal");
    // Next ya tiene un perfil propio llamado «Fabric Mods».
    let other = s.tmp.join("otro-legacy");
    copy_dir(&fixture("normal"), &other);
    let mut w2 = ImportWizard::new();
    w2.set_source(&other).unwrap();
    w2.set_dest(&s.dest).unwrap();
    let preview = kero_view::legacy_preview_view(&other).unwrap();
    let fabric = preview
        .profiles
        .iter()
        .find(|p| p.name == "Fabric Mods")
        .unwrap()
        .id
        .clone();
    let p2 = w2.prepare(vec![fabric], false).unwrap();
    w2.apply(&p2.token, &no_opts()).unwrap();

    let plan = s.wiz.prepare(all_ids(&s), false).unwrap();
    assert_eq!(status_of(&plan, "Fabric Mods"), "conflict");
    let reason = plan
        .profiles
        .iter()
        .find(|p| p.profile.name == "Fabric Mods")
        .unwrap()
        .reason
        .clone()
        .unwrap();
    assert!(reason.contains("Fabric Mods"), "{reason}");
    assert_eq!(plan.summary.conflicts, 1);
    assert_eq!(plan.summary.create, 4);
    let r = s.wiz.apply(&plan.token, &no_opts()).unwrap();
    assert_eq!(r.created.len(), 4);
    let st = state(&s.dest);
    let fabric_count = st["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["name"] == "Fabric Mods")
        .count();
    assert_eq!(
        fabric_count, 1,
        "el conflicto no se sobrescribe ni se duplica"
    );

    // Entradas del origen que no se pueden leer: se listan como omitidas.
    let mut m = setup("messy");
    let plan = m.wiz.prepare(all_ids(&m), true).unwrap();
    assert!(plan.summary.skipped_entries > 0);
    assert_eq!(plan.skipped.len(), plan.summary.skipped_entries);
    assert!(plan.skipped.iter().all(|e| !e.reason.is_empty()));
}

#[test]
fn changing_source_destination_or_selection_invalidates_the_confirmation() {
    let mut s = setup("normal");
    let ids = all_ids(&s);

    // Otra selección: el token anterior deja de valer.
    let old = s.wiz.prepare(ids.clone(), true).unwrap();
    let _new = s.wiz.prepare(ids[..1].to_vec(), true).unwrap();
    assert_eq!(
        s.wiz.apply(&old.token, &no_opts()).unwrap_err().code,
        WizardErrorCode::PlanExpired
    );

    // Elegir otra vez el destino (aunque sea el mismo) también.
    let p = s.wiz.prepare(ids.clone(), true).unwrap();
    s.wiz.set_dest(&s.dest.clone()).unwrap();
    assert_eq!(
        s.wiz.apply(&p.token, &no_opts()).unwrap_err().code,
        WizardErrorCode::PlanExpired
    );

    // Y el origen.
    let p = s.wiz.prepare(ids.clone(), true).unwrap();
    s.wiz.set_source(&s.src.clone()).unwrap();
    assert_eq!(
        s.wiz.apply(&p.token, &no_opts()).unwrap_err().code,
        WizardErrorCode::PlanExpired
    );
    assert!(!s.dest.join(STATE_FILE).exists());
}

#[test]
fn source_or_destination_changed_after_showing_the_confirmation() {
    // Cambia el origen en disco.
    let mut s = setup("normal");
    let p = s.wiz.prepare(all_ids(&s), true).unwrap();
    let cfg = s.src.join("Data").join("config.json");
    let mut v: Value = serde_json::from_slice(&fs::read(&cfg).unwrap()).unwrap();
    v["JuegoAncho"] = Value::from(1920);
    fs::write(&cfg, serde_json::to_vec(&v).unwrap()).unwrap();
    let err = s.wiz.apply(&p.token, &no_opts()).unwrap_err();
    assert_eq!(err.code, WizardErrorCode::PlanStale);
    assert!(err.message.contains("origen"), "{}", err.message);
    assert!(!err.recovery.is_empty());
    assert!(!s.dest.join(STATE_FILE).exists());
    // El plan caducado no se aplica solo: hay que revisarlo otra vez.
    assert!(!s.wiz.has_pending_plan());
    assert_eq!(
        s.wiz.apply(&p.token, &no_opts()).unwrap_err().code,
        WizardErrorCode::PlanExpired
    );

    // Cambia el destino en disco (otro programa guarda state.json).
    let mut s = setup("normal");
    let neo = ids_by_name(&mut s, &["Neo"]);
    let first = s.wiz.prepare(neo, false).unwrap();
    s.wiz.apply(&first.token, &no_opts()).unwrap();
    let p = s.wiz.prepare(all_ids(&s), false).unwrap();
    let mut st = state(&s.dest);
    st["profiles"][0]["memory_mb"] = Value::from(2048);
    fs::write(s.dest.join(STATE_FILE), serde_json::to_vec(&st).unwrap()).unwrap();
    let before = fs::read(s.dest.join(STATE_FILE)).unwrap();
    let err = s.wiz.apply(&p.token, &no_opts()).unwrap_err();
    assert_eq!(err.code, WizardErrorCode::PlanStale);
    assert!(err.message.contains("destino"), "{}", err.message);
    assert_eq!(fs::read(s.dest.join(STATE_FILE)).unwrap(), before);
}

#[test]
fn double_submit_applies_once() {
    let mut s = setup("normal");
    let p = s.wiz.prepare(all_ids(&s), true).unwrap();

    // Primer clic: retira el plan. Segundo clic mientras se guarda: ocupado.
    let ticket = s.wiz.begin_apply(&p.token).unwrap();
    assert!(s.wiz.is_applying());
    assert_eq!(
        s.wiz.begin_apply(&p.token).unwrap_err().code,
        WizardErrorCode::Busy
    );
    assert_eq!(s.wiz.reset().unwrap_err().code, WizardErrorCode::Busy);
    let dest = ticket.dest().to_path_buf();
    let result = run_apply(ticket, &no_opts());
    s.wiz.finish_apply(&dest, &result);
    let r = result.unwrap();
    assert_eq!(r.revision, 1);

    // Tercer clic después: el plan ya se consumió.
    assert_eq!(
        s.wiz.apply(&p.token, &no_opts()).unwrap_err().code,
        WizardErrorCode::PlanExpired
    );
    let st = state(&s.dest);
    assert_eq!(st["revision"], 1);
    assert_eq!(st["imports"].as_array().unwrap().len(), 1);
    assert_eq!(st["profiles"].as_array().unwrap().len(), 5);
}

#[test]
fn locked_destination_is_refused_and_reported() {
    let mut s = setup("normal");
    let p = s.wiz.prepare(all_ids(&s), true).unwrap();
    fs::write(
        s.dest.join(LOCK_FILE),
        "pid=1 host=otro created_unix_nanos=0",
    )
    .unwrap();
    let err = s.wiz.apply(&p.token, &no_opts()).unwrap_err();
    assert_eq!(err.code, WizardErrorCode::Locked);
    assert!(!s.wiz.is_applying());
    let checked = err.checked_state.unwrap();
    assert!(checked.contains("no se guardó nada"), "{checked}");
    assert!(checked.contains(LOCK_FILE), "{checked}");
    assert!(err.recovery.iter().any(|r| r.contains("kero-store.lock")));
    assert!(!s.dest.join(STATE_FILE).exists());
    // El bloqueo ajeno no se toca.
    assert!(s.dest.join(LOCK_FILE).exists());
}

#[test]
fn forbidden_destinations_are_refused() {
    let s = setup("normal");
    let mut wiz = ImportWizard::new();
    wiz.set_source(&s.src).unwrap();
    // El propio origen y una carpeta dentro de él.
    let err = wiz.set_dest(&s.src).unwrap_err();
    assert_eq!(err.code, WizardErrorCode::ForbiddenDestination);
    let inside = s.src.join("Data");
    let err = wiz.set_dest(&inside).unwrap_err();
    assert_eq!(err.code, WizardErrorCode::ForbiddenDestination);
    // Sin destino no hay plan.
    assert_eq!(
        wiz.prepare(Vec::new(), true).unwrap_err().code,
        WizardErrorCode::NoDestination
    );
    // Elegido antes que el origen: el plan lo rechaza igual.
    let mut wiz = ImportWizard::new();
    wiz.set_dest(&s.src).unwrap();
    wiz.set_source(&s.src).unwrap();
    assert_eq!(
        wiz.prepare(Vec::new(), true).unwrap_err().code,
        WizardErrorCode::ForbiddenDestination
    );
}

#[test]
fn a_failed_save_never_reports_success() {
    for point in [FailPoint::AfterTempWrite, FailPoint::AfterBackup] {
        let mut s = setup("normal");
        // Estado previo, para que haya copia de seguridad.
        let neo = ids_by_name(&mut s, &["Neo"]);
        let first = s.wiz.prepare(neo, false).unwrap();
        s.wiz.apply(&first.token, &no_opts()).unwrap();
        let before = fs::read(s.dest.join(STATE_FILE)).unwrap();

        let p = s.wiz.prepare(all_ids(&s), true).unwrap();
        let err = s.wiz.apply(&p.token, &fail_at(point)).unwrap_err();
        assert_eq!(err.code, WizardErrorCode::WriteFailed, "{point:?}");
        let checked = err.checked_state.unwrap();
        assert!(checked.contains("no ha cambiado (revisión 1)"), "{checked}");
        assert!(!err.recovery.is_empty());
        assert_eq!(fs::read(s.dest.join(STATE_FILE)).unwrap(), before);
        assert!(!s.dest.join(LOCK_FILE).exists());
        assert!(!s.wiz.is_applying());
        // Sigue siendo el destino de la importación anterior, que sí se guardó.
        assert_eq!(s.wiz.imported_dest(), Some(s.dest.as_path()));
        // Revisar otra vez y aplicar funciona.
        let p = s.wiz.prepare(all_ids(&s), true).unwrap();
        let r = s.wiz.apply(&p.token, &no_opts()).unwrap();
        assert_eq!(r.revision, 2);
    }
    // Sin importaciones previas, un fallo no deja destino importado.
    let mut s = setup("normal");
    let p = s.wiz.prepare(all_ids(&s), true).unwrap();
    s.wiz
        .apply(&p.token, &fail_at(FailPoint::AfterTempWrite))
        .unwrap_err();
    assert_eq!(s.wiz.imported_dest(), None);
    assert!(!s.dest.join(STATE_FILE).exists());
}

#[test]
fn imported_profiles_appear_in_play() {
    let mut s = setup("normal");
    let p = s.wiz.prepare(all_ids(&s), true).unwrap();
    let r = s.wiz.apply(&p.token, &no_opts()).unwrap();
    let dest = s.wiz.imported_dest().unwrap().to_path_buf();
    let lib = library_view(&dest).unwrap();
    assert!(lib.has_data);
    assert_eq!(lib.revision, r.revision);
    for c in &r.created {
        let q = lib.profiles.iter().find(|q| q.id == c.id).unwrap();
        assert_eq!(q.name, c.name);
        assert!(q.imported);
    }
    assert_eq!(lib.profiles.len(), 5);
}

#[test]
fn source_stays_intact_and_sessions_are_never_read() {
    let mut s = setup("normal");
    // Archivos de sesión y secretos falsos en el origen.
    let data = s.src.join("Data");
    let secret = "SECRETO-DE-PRUEBA-NO-IMPORTAR";
    for f in [
        "secrets.bin",
        "tecni_session.bin",
        "tcl_session.json",
        "analytics.json",
    ] {
        fs::write(data.join(f), format!("{{\"token\":\"{secret}\"}}")).unwrap();
    }
    let before = snapshot(&s.src);
    let p = s.wiz.prepare(all_ids(&s), true).unwrap();
    let r = s.wiz.apply(&p.token, &no_opts()).unwrap();
    assert!(r.settings_applied);
    assert_eq!(snapshot(&s.src), before, "el origen no cambia");

    let text = fs::read_to_string(s.dest.join(STATE_FILE)).unwrap();
    assert!(!text.contains(secret));
    let lower = text.to_lowercase();
    for word in ["session", "token", "password", "contraseña"] {
        assert!(!lower.contains(word), "state.json contiene «{word}»");
    }
    // Las carpetas de juego quedan como referencias externas.
    let st = state(&s.dest);
    assert!(st["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .all(|p| p["game_dir"]["external"] == true));
}
