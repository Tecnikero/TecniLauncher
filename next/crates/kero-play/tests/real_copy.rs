//! Prueba manual sobre una copia de prueba (no el .TecniLauncher real):
//! `KERO_TEST_ROOT=<copia> cargo test -p kero-play --test real_copy -- --ignored --nocapture`.
//! Solo copia `Data/` a una carpeta temporal; la caché se mide sin borrar nada.

use std::path::PathBuf;

#[test]
#[ignore]
fn options_on_a_copy() {
    let Ok(src) = std::env::var("KERO_TEST_ROOT") else {
        return;
    };
    let src = PathBuf::from(src);
    let tmp = std::env::temp_dir().join(format!("kero-real-copy-{}", std::process::id()));
    std::fs::create_dir_all(tmp.join("Data")).unwrap();
    for f in ["config.json", "perfiles.json"] {
        std::fs::copy(src.join("Data").join(f), tmp.join("Data").join(f)).unwrap();
    }
    let before = std::fs::read_to_string(tmp.join("Data/config.json")).unwrap();
    kero_play::update_store(&tmp, |s| {
        let o = s.settings.as_mut().unwrap();
        o.game_width = 1280;
        o.game_height = 720;
        o.fullscreen = true;
        o.show_snapshots = true;
        o.preferred_source = "curseforge".into();
        o.prefer_latest_version = true;
        true
    })
    .unwrap();
    let after = std::fs::read_to_string(tmp.join("Data/config.json")).unwrap();
    println!("ANTES:\n{before}\nDESPUÉS:\n{after}");
    let s = kero_legacy::store::load_wpf(&tmp)
        .unwrap()
        .state
        .settings
        .unwrap();
    assert_eq!(
        (s.game_width, s.game_height, s.fullscreen, s.show_snapshots),
        (1280, 720, true, true)
    );
    assert_eq!(s.preferred_source, "curseforge");
    assert!(s.prefer_latest_version);
    let p = std::fs::read(tmp.join("Data/perfiles.json")).unwrap();
    assert_eq!(
        p,
        std::fs::read(src.join("Data/perfiles.json")).unwrap(),
        "perfiles.json no se toca"
    );
    let c = kero_play::cache::cache_size(&src, &[]);
    println!("CACHÉ (solo medir): {c:?}");
    let _ = std::fs::remove_dir_all(&tmp);
}
