fn main() {
    // Solo estos comandos de la app existen para la interfaz, y cada uno necesita además un
    // permiso concedido en `capabilities/`. Todos son de lectura.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "choose_library_folder",
            "reload_library",
            "choose_legacy_folder",
            "reload_legacy_preview",
        ]),
    ))
    .expect("error al preparar la compilación de Tauri");
}
