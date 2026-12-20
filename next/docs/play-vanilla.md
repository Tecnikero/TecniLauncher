# Jugar: Minecraft Vanilla con cuenta offline (fase 3A)

> **Estado (0.1.7).** Este documento describe la fase 3A y sigue valiendo para la base (Global/,
> Java de Mojang, arranque confirmado, último jugado y tiempo). Desde entonces Jugar también hace:
> loaders Fabric, Quilt, Forge (1.13 a 1.20.6 abiertos en Windows; el instalador de la 1.13.x usa
> el Java 16 de Mojang) y NeoForge; versiones antiguas, snapshots y betas; cuentas Microsoft y
> TecniStudio (skins con authlib-injector y pase de juego de 24 h: si TecniStudio no lo da, se
> juega igual y la barra lo avisa); cerrar el juego desde Next; opciones de Ajustes › Minecraft.
> Lo pendiente: `docs/architecture/kero-next-pendientes.md`.

Primera entrega de Jugar en KeroLauncher Next. Instala y abre **Minecraft Vanilla** para los
perfiles de la carpeta `.TecniLauncher` (los del WPF, usados en el sitio), con una **cuenta
offline**. Versión probada en juego: **1.21.1** (Windows).

## Alcance

| Sí | No (todavía) |
| --- | --- |
| Vanilla, versiones *release* con formato moderno (`arguments`, sin natives a extraer: 1.19+) | Snapshots, versiones antiguas (`minecraftArguments`) |
| Perfiles Vanilla de `perfiles.json` con carpeta absoluta válida | Perfiles con una ruta que no vale en este sistema |
| Cuenta offline | Cuenta Microsoft / premium |
| Minecraft en `Global/` (el del WPF) y Java de Mojang | Java del sistema, elegir Java |
| Cancelar mientras se descarga | Cerrar el juego desde Next (se cierra desde el juego) |
| Salida del juego en `logs/kero-launch-output.log` | Flags de Aikar (modo rendimiento) |
| Nombre offline guardado (Ajustes › Cuenta), «último jugado» y tiempo de juego | Cuenta Microsoft |

Fabric, Forge, NeoForge y Quilt quedan **bloqueados** con el motivo a la vista hasta tener sus
instaladores probados.

## Nombre offline, último jugado y tiempo de juego

- **Nombre:** se guarda en `UltimoNombreOffline` de `Data/config.json` (el mismo campo que el WPF) y se cambia en Ajustes › Cuenta
  (o en la barra de Jugar si aún no hay uno válido). Reglas: 3 a 16 caracteres `A-Z a-z 0-9 _`.
  El UUID sale del mismo algoritmo que el WPF (`OfflinePlayer:<nombre>`, MD5, versión 3): mismo
  nombre, misma identidad. No es una cuenta Microsoft y la interfaz lo dice.
- **Arranque confirmado = se abrió la ventana de Minecraft.** El cliente escribe
  `Backend library: LWJGL version …` en su salida justo después de crear la ventana, antes de la
  pantalla de carga. Next lee la salida del juego y, al ver esa línea, escribe `UltimoPerfil` en
`config.json`,
  aunque el jugador cierre el juego a los pocos segundos.
- **Fallo de arranque:** Java no arranca, o el proceso termina sin escribir esa línea (error al
  cargar, falta memoria…). No cambia el último jugado ni suma tiempo, dure lo que dure.
- **Por qué no un plazo fijo:** con un plazo (antes 15 s), un juego que se abre y se cierra
  enseguida no contaba, y un Java atascado que tarda más del plazo sí. La línea de la ventana
  distingue los dos casos.
- **Límites:** si Java se queda colgado sin abrir la ventana, no cuenta hasta que termine (y
  entonces es un fallo). Todas las versiones que Next lanza (1.19+) escriben la línea; si una
  versión futura dejara de hacerlo, sus partidas no se registrarían, nunca de más.
- **Tiempo de juego:** reloj monotónico desde que se abre la ventana hasta que el proceso
  termina, sumado a `SegundosJugados` de `perfiles.json` (redondeado hacia abajo; también se
  actualiza `TiempoJugadoFormateado`, como hace el WPF). Las descargas y el arranque de
  Java no cuentan.
- **Cierres inesperados:**
  - El juego se cuelga después de abrir la ventana: cuenta como partida y se suma su tiempo.
  - Next se cierra o se cuelga con el juego abierto: el último jugado ya quedó guardado; el tiempo
    de esa sesión se pierde (nunca se cuenta de más).
  - No se puede guardar (bloqueo, disco): se reintenta; si sigue fallando, la barra lo avisa.
  - El perfil desaparece de `perfiles.json` durante la partida: su tiempo no se guarda en ningún
    sitio.
- Todo se guarda con el bloqueo, la copia `.bak` y la verificación de `kero-legacy` (ver
  `storage-and-import.md`).

## Carpetas

Todo dentro de la carpeta `.TecniLauncher`, con la misma estructura que el WPF:

```
.TecniLauncher/
  Data/perfiles.json, config.json   # último jugado, tiempo y nombre offline
  Global/                    # raíz de Minecraft compartida con el WPF
    versions/<id>/<id>.json, <id>.jar
    libraries/…
    assets/indexes, objects, log_configs
    runtime/<componente>/<sistema>/…   # Java de Mojang de Next (+ .manifest.json y .version)
    natives/<id>/
    kero-install.lock         # solo mientras se instala
  Instances/<Nombre>/        # partida (RutaCarpeta del perfil): saves, options, logs…
```

Versiones, librerías y assets que el WPF ya descargó se reutilizan sin volver a bajarlos (se
comprueban por SHA-1 y tamaño). Java no: el WPF (CmlLib) lo guarda en `runtime/<sistema>/<componente>`
con otra versión, así que Next baja el suyo aparte (unos 95 MB para Java 21; ver §5.6 del plan
maestro).

## Descarga y verificación

- Solo HTTPS y solo hosts de Mojang (`piston-meta`, `piston-data`, `launchermeta`,
  `launcher.mojang.com`, `libraries.minecraft.net`, `resources.download.minecraft.net`). Sin
  redirecciones. Rutas de los metadatos validadas: nada sale de `Global/`.
- Cada archivo se comprueba por tamaño y SHA-1. Lo que falta o está dañado se baja a `.kero-part`,
  se verifica y se renombra. Un archivo con hash distinto nunca se queda.
- Repetir sin cambios: cero peticiones de red (los JSON ya verificados se reutilizan).
- Java se resuelve **antes** de bajar el juego: si Mojang no publica Java para el sistema, se dice
  y no se baja nada más. No se instala nada en el sistema ni se cambia el `PATH`.
- Un bloqueo (`kero-install.lock`) evita dos instalaciones a la vez en la misma carpeta. Lo suelta
  el sistema si Next se cierra a medias.
- Un corte de red o un archivo que llega dañado se reintenta hasta 3 veces.

## Cuenta offline

- Nombre: 3–16 caracteres `[A-Za-z0-9_]`. Se usa el guardado (`UltimoNombreOffline`); si no
  cumple, se pide otro.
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
  manipulada, cancelación, Java ausente (Linux ARM) y sin red, versión no soportada/desconocida,
  snapshots, hosts y rutas fuera de lo permitido, bloqueo, línea de arranque (UUID del WPF, sin
  demo, classpath por sistema, memoria), nombres y seguimiento del proceso.
- `crates/kero-minecraft/tests/install.rs`, `a_wpf_global_folder_is_reused_except_java`: una
  carpeta `Global/` con la estructura del WPF se reutiliza sin bajar versiones, librerías ni
  assets.
- `crates/kero-play/tests/play.rs`: qué perfiles se pueden jugar, sesión completa con un «juego»
  falso sobre `perfiles.json`/`config.json`, cierre con error, Java roto, error de red y
  cancelación.
- App: `src-tauri/src/tests.rs` (IPC: sin carpeta y con loader rechazados sin descargar) y
  `tests/play.test.ts` (barra de Jugar).

**Juego real (Windows 10, 5-12-2026, con el modelo anterior de `state.json`):** carpeta aislada
nueva, perfil Vanilla 1.21.1 creado en la app, nombre `KeroTest`. Descargó unos 990 MB (4364 archivos, Java 21.0.13 de Mojang) con avance,
abrió Minecraft (`Setting user: KeroTest` en el registro), la app mostró «En juego» y, al cerrarlo,
«Minecraft se cerró correctamente». Segunda vez: «Todo estaba descargado», abrió en segundos.
Daño de archivos, red, cancelación y Java ausente solo se probaron con las pruebas automáticas.

## Pendiente de comprobar

- **Jugar con el modelo nuevo** (carpeta `.TecniLauncher` de prueba con `Global/` copiado): solo
  probado con las pruebas automáticas y la verificación de `Global/` del 6-12-2026; falta abrir el
  juego desde la app.

- **Linux x64 y macOS (Intel y Apple Silicon):** abrir el juego de verdad y revisar la barra en
  pantalla. Las pruebas automáticas corren en CI, pero nadie ha visto Minecraft abrirse allí.
  macOS: `jre.bundle/Contents/Home/bin/java`, enlaces del runtime y permisos de ejecución.
- **Linux ARM:** Mojang no publica Java; Jugar lo explica y no descarga nada.
- Modo rendimiento (Aikar), elegir Java, loaders.
- La salida del juego en `kero-launch-output.log` usa el formato XML de log4j de Mojang; el
  registro legible está en `logs/latest.log` de la instancia.
