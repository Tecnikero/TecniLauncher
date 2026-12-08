//! Con red real: `cargo test -p kero-minecraft --test catalog_live -- --ignored`.
//! No corre en CI (depende de servidores externos).

use kero_minecraft::catalog::{loader_versions, minecraft_versions, CatalogLoader};
use kero_minecraft::HttpFetcher;

#[test]
#[ignore]
fn real_lists() {
    let f = HttpFetcher::new();
    let mc = minecraft_versions(&f, false).unwrap();
    assert!(mc.iter().any(|v| v.id == "1.21.1"));
    assert!(mc.iter().all(|v| v.kind == "release"));
    for l in [
        CatalogLoader::Fabric,
        CatalogLoader::Quilt,
        CatalogLoader::Forge,
        CatalogLoader::Neoforge,
    ] {
        let v = loader_versions(&f, l, "1.21.1").unwrap();
        println!("{l:?}: {} versiones, primera {:?}", v.len(), v.first());
        assert!(!v.is_empty(), "{l:?}");
    }
    assert!(loader_versions(&f, CatalogLoader::Fabric, "9.9.9")
        .unwrap()
        .is_empty());
}
