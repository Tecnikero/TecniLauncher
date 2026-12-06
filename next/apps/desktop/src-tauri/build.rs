fn main() {
    // Solo estos comandos de la app existen para la interfaz, y cada uno necesita además un
    // permiso concedido en `capabilities/`. Escriben datos solo `import_apply` (el plan guardado en
    // Rust, ver `kero-wizard`) y `profile_create`/`profile_update` (validados en `kero-profiles`),
    // siempre en `state.json` de Next. Elegir carpeta en Jugar guarda además su ruta en las
    // preferencias de la app (`kero-prefs`), fuera de los datos. Jugar (`play_start`) descarga
    // Minecraft y Java de Mojang en `minecraft/` e `instances/<id>/` de la carpeta de datos.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "startup_library",
            "choose_library_folder",
            "reload_library",
            "profile_create",
            "profile_update",
            "import_reset",
            "import_cancel",
            "import_choose_source",
            "import_choose_dest",
            "import_prepare",
            "import_apply",
            "import_open_in_play",
            "play_start",
            "play_cancel",
            "play_status",
        ]),
    ))
    .expect("error al preparar la compilación de Tauri");
}
