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
| `kero-minecraft` | Minecraft Vanilla: metadatos de Mojang, descarga verificada (SHA-1 y tamaño) en `Global/`, Java de Mojang, línea de arranque offline y seguimiento del proceso. Ver `docs/play-vanilla.md`. |
| `kero-play` | Qué perfiles se pueden jugar (Vanilla con carpeta válida) y la sesión de instalación y partida que consulta la app. Guarda último jugado y tiempo de juego en los archivos del WPF. |
| `kero-profiles` | Crear y editar perfiles en `perfiles.json`: validación en Rust (campos, nombres repetidos y nombres que Windows no admite), revisión base, bloqueo y verificación. Versión y loader no cambian al editar; renombrar mueve la carpeta, como el WPF. |

## App de escritorio

`apps/desktop`: Tauri 2 + Svelte 5 + TypeScript. Jugar (Vanilla con cuenta offline), crear y editar
perfiles y Ajustes › Cuenta, todo sobre la carpeta `.TecniLauncher` elegida. Detalles, seguridad y
comandos: [`apps/desktop/README.md`](apps/desktop/README.md).

**Interfaz provisional:** es una herramienta técnica para probar el núcleo, no el diseño final. La
versión final tomará como referencia el KeroLauncher WPF actual y conservará su identidad visual;
antes de ampliar o rediseñar pantallas se revisará la interfaz actual y se aprobará una propuesta
visual.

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
