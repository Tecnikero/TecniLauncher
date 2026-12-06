# Jugar: Minecraft Vanilla con cuenta offline (fase 3A)

Primera entrega de Jugar en KeroLauncher Next. Instala y abre **Minecraft Vanilla** para perfiles
**creados en Next**, con una **cuenta offline**. Versión probada en juego: **1.21.1** (Windows).

## Alcance

| Sí | No (todavía) |
| --- | --- |
| Vanilla, versiones *release* con formato moderno (`arguments`, sin natives a extraer: 1.19+) | Snapshots, versiones antiguas (`minecraftArguments`) |
| Perfiles creados en Next (`instances/<id>`) | Perfiles importados del WPF (su carpeta es del launcher antiguo) |
| Cuenta offline | Cuenta Microsoft / premium |
| Java de Mojang descargado en la carpeta de datos | Java del sistema, elegir Java |
| Cancelar mientras se descarga | Cerrar el juego desde Next (se cierra desde el juego) |
| Salida del juego en `logs/kero-launch-output.log` | Contar tiempo jugado, «último jugado», flags de Aikar (modo rendimiento) |

Fabric, Forge, NeoForge y Quilt quedan **bloqueados** con el motivo a la vista hasta tener sus
instaladores probados.

## Carpetas

Todo dentro de la carpeta de datos de Next. **Nunca** se lee ni se escribe `.TecniLauncher` (el WPF
guarda sus archivos en `.TecniLauncher/Global`; Next no los comparte).

```
<datos>/
  state.json                 # no cambia al jugar
  minecraft/                 # compartido por los perfiles de Next
    versions/<id>/<id>.json, <id>.jar
    libraries/…
    assets/indexes, objects, log_configs
    runtime/<componente>/<sistema>/…   # Java de Mojang (+ .manifest.json y .version)
    natives/<id>/
    kero-install.lock         # solo mientras se instala
  instances/<id>/            # partida: saves, options, logs…
```

## Descarga y verificación

- Solo HTTPS y solo hosts de Mojang (`piston-meta`, `piston-data`, `launchermeta`,
  `launcher.mojang.com`, `libraries.minecraft.net`, `resources.download.minecraft.net`). Sin
  redirecciones. Rutas de los metadatos validadas: nada sale de `minecraft/`.
- Cada archivo se comprueba por tamaño y SHA-1. Lo que falta o está dañado se baja a `.kero-part`,
  se verifica y se renombra. Un archivo con hash distinto nunca se queda.
- Repetir sin cambios: cero peticiones de red (los JSON ya verificados se reutilizan).
- Java se resuelve **antes** de bajar el juego: si Mojang no publica Java para el sistema, se dice
  y no se baja nada más. No se instala nada en el sistema ni se cambia el `PATH`.
- Un bloqueo (`kero-install.lock`) evita dos instalaciones a la vez en la misma carpeta.

## Cuenta offline

- Nombre: 3–16 caracteres `[A-Za-z0-9_]`. Se propone el guardado en ajustes (importado del WPF);
  si no cumple, se pide otro. **No se guarda** en esta entrega.
- UUID: `kero_core::offline_uuid`, el mismo algoritmo probado del WPF (`GenerarUuidOffline`), así la
  identidad en los mundos es estable.
- Sin token: `--accessToken offline`, `--userType legacy`. La interfaz dice «Sin cuenta · modo
  offline» y avisa de que los servidores que exigen cuenta oficial no dejarán entrar.

## Dependencias elegidas

- `ureq` 2.12 (HTTP síncrono, rustls + ring, raíces `webpki-roots`; sin OpenSSL del sistema). La 3.x
  pide Rust 1.85 (el núcleo está en 1.75).
- `sha1` 0.10.
- Descartadas: `lighty-launcher` (Rust 1.98, asíncrono, alcance enorme), `daedalus` (solo tipos),
  `minecraft-launcher-core` 0.1 (muy pequeño), `reqwest` (asíncrono; no hace falta).

## Pruebas

Automáticas (sin red, carpetas temporales, Mojang falso en `kero-minecraft` con la función
`testing`):

- `crates/kero-minecraft/tests/install.rs`: instalación nueva, repetición sin peticiones, archivo
  dañado (solo se vuelve a bajar ese), error de red (sin temporales; reanuda), descarga
  manipulada, cancelación, Java ausente (Linux ARM) y sin red, versión no soportada/desconocida/
  snapshot, hosts y rutas fuera de lo permitido, bloqueo, línea de arranque (UUID del WPF, sin
  demo, classpath por sistema, memoria), nombres y seguimiento del proceso.
- `crates/kero-play/tests/play.rs`: qué perfiles se pueden jugar, sesión completa con un «juego»
  falso, cierre con error, Java roto, error de red y cancelación.
- App: `src-tauri/src/tests.rs` (IPC: sin carpeta, importados y con loader rechazados sin
  descargar) y `tests/play.test.ts` (barra de Jugar).

**Juego real (Windows 10, 5-12-2026):** carpeta aislada nueva, perfil Vanilla 1.21.1 creado en la
app, nombre `KeroTest`. Descargó unos 990 MB (4364 archivos, Java 21.0.13 de Mojang) con avance,
abrió Minecraft (`Setting user: KeroTest` en el registro), la app mostró «En juego» y, al cerrarlo,
«Minecraft se cerró correctamente». Segunda vez: «Todo estaba descargado», abrió en segundos.
Daño de archivos, red, cancelación y Java ausente solo se probaron con las pruebas automáticas.

## Pendiente de comprobar

- **Linux x64 y macOS (Intel y Apple Silicon):** abrir el juego de verdad y revisar la barra en
  pantalla. Las pruebas automáticas corren en CI, pero nadie ha visto Minecraft abrirse allí.
  macOS: `jre.bundle/Contents/Home/bin/java`, enlaces del runtime y permisos de ejecución.
- **Linux ARM:** Mojang no publica Java; Jugar lo explica y no descarga nada.
- Registrar tiempo jugado y «último jugado», modo rendimiento (Aikar), elegir Java, loaders.
- La salida del juego en `kero-launch-output.log` usa el formato XML de log4j de Mojang; el
  registro legible está en `logs/latest.log` de la instancia.
