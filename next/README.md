# KeroLauncher Next

Núcleo Rust de la próxima versión multiplataforma de KeroLauncher.
Plan completo: [`docs/architecture/kero-next-foundation.md`](../docs/architecture/kero-next-foundation.md).

El launcher WPF (`../TecniLauncher`) sigue siendo la versión en producción. Next **usa sus datos en
el sitio** (decisión D3 revisada): la carpeta `.TecniLauncher` con `Data/perfiles.json`,
`Data/config.json`, `Instances/<Nombre>/` y `Global/`, sin importar ni copiar. El WPF se retira
cuando Next se publique. Detalles: [`docs/storage-and-import.md`](docs/storage-and-import.md).

## Crates

| Crate | Qué hace |
|---|---|
| `kero-core` | Tipos de dominio (perfil, loader, ajustes) y UUID offline. Sin E/S. |
| `kero-legacy` | Lee y escribe `Data/perfiles.json` y `Data/config.json` del WPF con su mismo formato (System.Text.Json), solo con los cambios, temporal y copia `.bak`. Carga esos archivos en el modelo de Next (`store`). |
| `kero-storage` | Modelo en memoria de perfiles y ajustes, bloqueo de la carpeta y comprobación de rutas. Su `state.json` propio ya no se usa en la app. |
| `kero-view` | Vista de solo lectura para la interfaz: perfiles de la carpeta `.TecniLauncher`. |
| `kero-prefs` | Preferencias locales de la app (solo la carpeta `.TecniLauncher` elegida en Jugar), fuera de los datos del launcher. |
| `kero-minecraft` | Minecraft: metadatos de Mojang, descarga verificada (SHA-1 y tamaño) en `Global/`, Java de Mojang, loaders (Fabric, Quilt, Forge y NeoForge), línea de arranque (offline, Microsoft o TecniStudio con authlib-injector) y seguimiento del proceso. Ver `docs/play-vanilla.md`. |
| `kero-play` | Qué perfiles se pueden jugar y la sesión de instalación y partida que consulta la app. Guarda último jugado y tiempo de juego en los archivos del WPF. Opciones del juego de Ajustes › Minecraft (`game_options`). |
| `kero-auth` | Cuentas Microsoft y TecniStudio (Supabase), skins y pase de juego de 24 h. |
| `kero-addons` | Complementos: mods, texturas y shaders de Modrinth y CurseForge, con dependencias y actualizaciones. |
| `kero-modpacks` | Modpacks de Modrinth (`.mrpack`) y CurseForge: instalación, archivos bloqueados que se bajan a mano (`manual`) y descripción completa con galería (`describe`). |
| `kero-client` | KeroClient: lista oficial de clientes PvP y de eventos, y su instalación. |
| `kero-discord` | Discord Rich Presence como el WPF. |
| `kero-analytics` | Estadísticas voluntarias (desactivadas por defecto), con el contrato del WPF. |
| `kero-profiles` | Crear y editar perfiles en `perfiles.json`: validación en Rust (campos, nombres repetidos y nombres que Windows no admite), revisión base, bloqueo y verificación. Versión y loader no cambian al editar; renombrar mueve la carpeta, como el WPF. |

## App de escritorio

`apps/desktop`: Tauri 2 + Svelte 5 + TypeScript. Jugar (Vanilla y loaders, cuenta offline,
Microsoft o TecniStudio), perfiles, Complementos, Modpacks, KeroClient, Amigos (mundos P2P) y
Ajustes, todo sobre la carpeta `.TecniLauncher` elegida. Se publica con actualización automática
firmada (canales Stable y Beta). Detalles, seguridad y comandos:
[`apps/desktop/README.md`](apps/desktop/README.md). Lo que falta:
[`docs/architecture/kero-next-pendientes.md`](../docs/architecture/kero-next-pendientes.md).

## Inspeccionar los datos del WPF (solo lectura)

```powershell
cd next
cargo run -p kero-legacy --bin kero-inspect -- --legacy-root "$env:APPDATA\.TecniLauncher"
```

Muestra perfiles, último perfil, configuración, rutas de Windows, advertencias y entradas omitidas.
No crea, modifica, mueve ni borra archivos, y no lee sesiones ni secretos.

| Código | Significado |
|---|---|
| 0 | Vista previa generada |
| 2 | Argumentos incorrectos |
| 3 | La carpeta no existe o no tiene `Data/` |
| 4 | No hay perfiles ni configuración legibles |
| 5 | Error de lectura del sistema |

Códigos de instancia («Compartir» / «Usar código», aún no activados):
investigación del WPF y plan en [`docs/instance-codes.md`](docs/instance-codes.md).

## Pruebas

```powershell
cd next
cargo test --workspace
```

En GitHub se ejecutan en Windows, Ubuntu y macOS con `.github/workflows/kero-next-tests.yml`.
