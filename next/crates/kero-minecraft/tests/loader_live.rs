//! Con red real y una raíz de prueba:
//! `KERO_LIVE_ROOT=<carpeta Global de prueba> [KERO_LIVE_MC=1.8.9] [KERO_LIVE_LOADER=forge] cargo test -p kero-minecraft --test loader_live -- --ignored --nocapture`
//! No corre en CI (servidores externos y cientos de MB).

use std::path::PathBuf;

use kero_minecraft::catalog::{loader_versions, CatalogLoader};
use kero_minecraft::loader::install_loader;
use kero_minecraft::{build_launch, Cancel, HttpFetcher, LaunchOptions, Layout, Platform};

#[test]
#[ignore]
fn real_loaders() {
    let root = PathBuf::from(std::env::var("KERO_LIVE_ROOT").expect("KERO_LIVE_ROOT"));
    let layout = Layout::at(&root);
    let f = HttpFetcher::new();
    let platform = Platform::current().unwrap();
    let only = std::env::var("KERO_LIVE_LOADER").unwrap_or_default();
    // Versión de Minecraft (por defecto 1.21.1; p. ej. 1.8.9 para Forge antiguo).
    let mc = std::env::var("KERO_LIVE_MC").unwrap_or_else(|_| "1.21.1".into());
    let mc = mc.as_str();
    for l in [
        CatalogLoader::Fabric,
        CatalogLoader::Quilt,
        CatalogLoader::Forge,
        CatalogLoader::Neoforge,
    ] {
        if !only.is_empty() && !format!("{l:?}").eq_ignore_ascii_case(&only) {
            continue;
        }
        let v = loader_versions(&f, l, mc).unwrap();
        let lv = v.iter().find(|s| !s.contains("beta")).unwrap();
        let t = std::time::Instant::now();
        let i = install_loader(
            &layout,
            mc,
            l,
            lv,
            platform,
            &f,
            &Cancel::new(),
            &|_| {},
        )
        .unwrap_or_else(|e| panic!("{l:?} {lv}: {e:?}"));
        let spec = build_launch(
            &layout,
            &i,
            platform,
            &LaunchOptions {
                window: None,
                player_name: "KeroTest".into(),
                account: None,
                memory_mb: None,
                game_dir: root.join("..").join("Instances").join("live"),
            },
        )
        .unwrap();
        println!(
            "{l:?} {lv}: id {} main {} args {} en {:?}",
            i.version.id,
            i.version.main_class,
            spec.args.len(),
            t.elapsed()
        );
        if std::env::var("KERO_LIVE_LAUNCH").is_ok() {
            let mut g = kero_minecraft::GameProcess::spawn(&spec).unwrap();
            let t = std::time::Instant::now();
            while g.window_opened_at().is_none() && t.elapsed().as_secs() < 240 {
                if let Some(e) = g.try_exit() {
                    panic!("{l:?} se cerró: {e:?}");
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            let opened = g.window_opened_at().is_some();
            let _ = std::process::Command::new("taskkill")
                .args(["/F", "/PID", &g.pid().to_string()])
                .output();
            println!("{l:?}: ventana abierta = {opened} en {:?}", t.elapsed());
            assert!(opened, "{l:?} no abrió la ventana");
        }
    }
}
