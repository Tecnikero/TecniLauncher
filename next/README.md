# KeroLauncher Next

Núcleo Rust de la próxima versión multiplataforma de KeroLauncher.
Plan completo: [`docs/architecture/kero-next-foundation.md`](../docs/architecture/kero-next-foundation.md).

El launcher WPF (`../TecniLauncher`) sigue siendo la versión en producción. Nada de esta carpeta lo modifica.

## Crates

| Crate | Qué hace |
|---|---|
| `kero-core` | Tipos de dominio (perfil, loader, ajustes) y UUID offline. Sin E/S. |
| `kero-legacy` | Lee **sin escribir** `perfiles.json` y `config.json` del launcher WPF y devuelve una vista previa de la importación. |
| `kero-storage` | Almacén propio de Next (`state.json`, esquema 1): lectura, validación del destino, bloqueo y guardado seguro. |
| `kero-import` | Planifica e importa perfiles y ajustes del WPF al almacén de Next. Comando `kero-import`. |
| `kero-view` | Vistas de solo lectura para la interfaz: biblioteca de Next y vista previa del WPF. |
| `kero-prefs` | Preferencias locales de la app (solo la carpeta de datos elegida en Jugar), en un archivo propio separado de `state.json`. |
| `kero-minecraft` | Minecraft Vanilla: metadatos de Mojang, descarga verificada (SHA-1 y tamaño), Java de Mojang dentro de la carpeta de datos, línea de arranque offline y seguimiento del proceso. Ver `docs/play-vanilla.md`. |
| `kero-play` | Qué perfiles se pueden jugar (solo Vanilla creados en Next) y la sesión de instalación y partida que consulta la app. |
| `kero-profiles` | Crear y editar perfiles en `state.json`: validación en Rust (campos y nombres repetidos), revisión base, bloqueo, copia y verificación de `kero-storage`. Los perfiles importados solo cambian nombre, memoria e icono, y conservan su origen. |
| `kero-wizard` | Sesión del asistente de importación: guarda el plan en Rust, token de un solo uso, nueva comprobación antes de aplicar y errores con recuperación. Usa `kero-import` y `kero-storage`. |

## App de escritorio (Fase 2C)

`apps/desktop`: Tauri 2 + Svelte 5 + TypeScript. Jugar (Vanilla con cuenta offline), ajustes informativos y el
asistente de importación, cuyo único comando de escritura guarda en la carpeta de Next elegida. Detalles, seguridad y comandos: [`apps/desktop/README.md`](apps/desktop/README.md).

**Interfaz provisional:** es una herramienta técnica para probar el núcleo, no el diseño final. La
versión final tomará como referencia el KeroLauncher WPF actual y conservará su identidad visual;
antes de ampliar o rediseñar pantallas se revisará la interfaz actual y se aprobará una propuesta
visual.

## Vista previa de migración (solo lectura)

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

## Importación a Next

```powershell
cargo run -p kero-import --bin kero-import -- --legacy-root <ORIGEN> --dest <DESTINO> [--profile <ID>]... [--all-profiles] [--settings] [--confirm <CÓDIGO>]
```

Sin `--confirm` solo muestra el plan. Formato, reglas de identidad, conflictos, códigos de salida,
recuperación y pasos para probar con datos falsos: [`docs/storage-and-import.md`](docs/storage-and-import.md).

Códigos de instancia («Compartir» / «Usar código», otra importación distinta, aún no activada):
investigación del WPF y plan en [`docs/instance-codes.md`](docs/instance-codes.md).

## Pruebas

```powershell
cd next
cargo test --workspace
```

En GitHub se ejecutan en Windows, Ubuntu y macOS con `.github/workflows/kero-next-tests.yml`.
