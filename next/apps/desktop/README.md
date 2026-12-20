# KeroLauncher Next · app de escritorio

Interfaz de Next: **Tauri 2 + Svelte 5 + TypeScript**. Next **usa en el sitio** la carpeta
`.TecniLauncher` del launcher WPF (decisión D3 revisada): `Data/perfiles.json`, `Data/config.json`,
`Instances/<Nombre>/` y `Global/`. No hay importación ni copia. Sigue el diseño aprobado en
`next/docs/ui-design-proposal.md` (decisiones D1–D14) y las maquetas de `next/design/`.

> **Estado (0.1.7, diciembre de 2026).** Lo de abajo describe la primera entrega y se conserva como
> referencia. Hoy la app también tiene: loaders (Fabric, Quilt, Forge 1.13–1.20.6 probado, NeoForge),
> cuentas Microsoft y TecniStudio, Complementos (Modrinth y CurseForge), Modpacks (con archivos
> bloqueados que se bajan a mano, descripción completa y galería), KeroClient, Amigos con mundos
> P2P, barra de título propia en Windows (`TitleBar.svelte`, `src-tauri/src/window.rs` y
> `tauri.windows.conf.json`), Ajustes › Minecraft («Aplicar mis opciones» a perfiles que ya existen), Discord y
> actualización automática firmada. La lista exacta de comandos está en
> `tests/permissions.test.ts` (la prueba exige que coincida con `build.rs` y
> `capabilities/main.json`). Lo pendiente: `docs/architecture/kero-next-pendientes.md`.

- **Barra lateral:** Jugar, Complementos, Modpacks, KeroClient, Amigos y Ajustes. Por debajo de
  1000 px solo muestra iconos.
- **Jugar:** elegir la carpeta `.TecniLauncher` (se recuerda entre aperturas, ver abajo), buscar y
  seleccionar perfiles (teclado: Ctrl+F, flechas, Inicio/Fin, Esc) y ver el detalle del perfil
  (versión, loader, tiempo jugado, memoria, carpeta). El último perfil jugado (`UltimoPerfil` de
  `config.json`, el mismo que usa el WPF) va arriba y seleccionado. Cambiar la selección no
  reordena nada.
- **Ajustes:** pestañas «Launcher» y «Cuenta». En «Cuenta» › «Modo offline» se guarda y cambia el
  nombre de jugador (`UltimoNombreOffline`, con su UUID, igual que en el WPF) y se explica que no es
  una cuenta Microsoft.
- **Carpeta recordada:** al iniciar, Jugar abre la última carpeta elegida sin volver a preguntar. Si
  ya no existe, no se puede leer, `perfiles.json` o `config.json` están dañados o las preferencias
  no se entienden, muestra un error claro y deja elegir otra; «Volver a leer» reintenta la misma.
  Una carpeta que falla al elegirla se muestra con su error pero no sustituye a la recordada.
- **Crear y editar perfiles** (Jugar → «Crear perfil», y «Editar» en el perfil seleccionado): al
  crear, nombre, versión de Minecraft, loader (Vanilla, Fabric, Forge, NeoForge, Quilt), versión
  del loader (opcional), memoria e icono (inicial o uno de los 10 incluidos). Al editar, como en el
  WPF, versión y loader no se cambian. Rust valida todo antes de guardar y devuelve los errores por
  campo (nombre vacío, demasiado largo, con `\ / : * ? " < > |`, reservado de Windows como `CON`,
  terminado en punto o ya usado sin distinguir mayúsculas; versión con caracteres no permitidos;
  Vanilla con versión de loader; memoria fuera de 0,5–64 GB; icono inexistente). El ID de un perfil
  es su nombre, como en el WPF. Un perfil nuevo se añade a `perfiles.json` con los campos y el orden
  del WPF y se crea su carpeta `Instances/<Nombre>`. Renombrar mueve la carpeta, como el WPF; si ya
  hay una carpeta con el nombre nuevo, no se mezclan y no se guarda nada. **Cancelar (o Esc) no
  escribe nada.** Un doble clic en «Guardar» solo guarda una vez.
- **Jugar (Vanilla, cuenta offline):** perfiles Vanilla con carpeta válida. Usa el nombre offline
  guardado (si falta, la barra pide uno), barra de avance, Cancelar mientras descarga, errores con
  pasos para resolverlos y últimas líneas si el juego se cierra con error. Minecraft y sus archivos
  se instalan en `Global/` (los mismos que el WPF: no se vuelven a descargar); solo Java se descarga
  aparte. La partida cuenta cuando se abre la ventana de Minecraft (lo indica su salida:
  `Backend library: …`); entonces se guarda el último jugado y, al cerrar, el tiempo de juego
  (`SegundosJugados`; sin descargas ni intentos fallidos). Fabric/Forge/NeoForge/Quilt muestran por
  qué no se pueden jugar todavía. Comandos `play_start`, `play_cancel`, `play_status`,
  `account_set_offline_name` (la interfaz consulta el estado; sin eventos). Detalles en
  `next/docs/play-vanilla.md`.

Deshabilitado y explicado: eliminar perfiles, usar código, compartir, mods, abrir carpeta, cuentas
e instalaciones. «Usar código» y «Compartir» (códigos de instancia) están planificados en
`next/docs/instance-codes.md`. No hay datos ficticios ni noticias en la app.

Ventana: mínimo 800 × 520 (D14); si no cabe, el contenido se desplaza. Barra de título propia en
Windows (D11); nativa en Linux y macOS.

Identificador de la app: `online.tecnistudio.kerolauncher.next`.

## Estructura

```
apps/desktop/
  src/                 interfaz Svelte (vistas, componentes, tipos)
  src/assets/          logo de KeroLauncher e iconos 1–10 (copiados del launcher WPF)
  scripts/             comprobación "sin HTML sin escapar"
  src-tauri/           shell Tauri (Rust). Workspace propio.
    capabilities/      permisos de la ventana
    icons/             iconos de la app generados desde KeroLogo.png
```

La lógica vive en los crates `next/crates/kero-view` (vista de lectura), `kero-profiles`,
`kero-play` y `kero-legacy` (lectura y escritura de los archivos del WPF), probados con el resto
del núcleo. El plan maestro proponía `apps/desktop` y `ui/` por separado; aquí la interfaz está
dentro de `apps/desktop` (estructura estándar de Tauri).

`src-tauri` tiene su propio workspace para que `cargo test --workspace` en `next/` no necesite el
webview del sistema (WebKitGTK en Linux).

## Seguridad

- **Solo comandos propios** (la lista, en `tests/permissions.test.ts`). En la primera entrega eran
  nueve: `startup_library`, `choose_library_folder`, `reload_library`,
  `profile_create`, `profile_update`, `play_start`, `play_cancel`, `play_status` y
  `account_set_offline_name`. `build.rs` los declara con `AppManifest::commands` y
  `capabilities/main.json` los concede solo a la ventana `main`. No se conceden permisos de `core`,
  ni del diálogo, ni de sistema de archivos ni de shell.
- **Solo se escriben `Data/perfiles.json` y `Data/config.json` de la carpeta abierta** (además de
  crear o renombrar la carpeta del perfil en `Instances/` y de lo que Jugar instala en `Global/` y
  en la carpeta del perfil). Los comandos no reciben rutas: la carpeta es la que Rust tiene abierta
  (si no hay, error `no_folder`). Reciben la revisión que la interfaz está viendo (`baseRevision`,
  huella de los dos archivos); si cambiaron desde entonces, rechazan con `changed` y no guardan.
- **Mismo formato que el WPF:** se escriben con las mismas reglas que `System.Text.Json` del WPF
  (sangría de 2 espacios, CRLF, `\uXXXX` en mayúsculas para lo no ASCII, sin BOM ni salto final),
  solo cuando algo cambió y solo los campos cambiados; los campos y perfiles que Next no entiende se
  conservan tal cual. Guardado como el WPF: temporal y sustitución dejando la copia `.bak`. Un
  archivo dañado nunca se reescribe. Bloqueo `Data/kero-store.lock` entre ventanas de Next. Tras
  guardar se vuelve a leer y se comprueba.
- **La interfaz nunca envía rutas.** El diálogo de carpetas se abre desde Rust; la carpeta elegida
  queda en memoria.
- **Preferencias aparte (`kero-prefs`).** Solo se recuerda la carpeta de Jugar, en
  `preferences.json` dentro de la carpeta de configuración de la app (Windows:
  `%APPDATA%\online.tecnistudio.kerolauncher.next\`; Linux:
  `~/.config/online.tecnistudio.kerolauncher.next/`; macOS:
  `~/Library/Application Support/online.tecnistudio.kerolauncher.next/`). Contenido:
  `{"schema": 1, "libraryFolder": "<ruta absoluta>"}`. Nada de sesiones, credenciales ni perfiles;
  no está en la carpeta `.TecniLauncher`. Se guarda con temporal + renombrado; un enlace o un
  archivo de una versión más nueva no se sustituyen. Un archivo dañado se informa y se sustituye
  solo cuando el usuario elige otra carpeta.
- **Validación de rutas:** la carpeta recordada o elegida debe ser absoluta, real y sin «..».
- **Al arrancar solo se lee la carpeta recordada**, nunca otras. En el primer inicio no se lee ni se
  crea nada.
- **Lecturas limitadas:** solo `Data/perfiles.json`, `Data/perfiles.json.bak` y `Data/config.json`.
  De las carpetas de juego solo se consulta si existen (nunca rutas de red). No se leen sesiones,
  tokens ni secretos (los campos de sesión de `config.json` se conservan sin mostrarse).
- **Sin efectos al leer:** elegir la carpeta y volver a leerla no crean carpetas, bloqueos, copias
  ni temporales (pruebas en `crates/kero-view/tests/view.rs`).
- **Iconos:** solo los 10 incluidos. Los iconos por URL llegan como «remoto» sin la URL y se
  muestra la inicial del perfil.
- **Texto, no HTML:** todo se muestra con interpolación de Svelte (escapada). `npm run check`
  falla si aparece `{@html}`, `innerHTML` o similares.
- **CSP:** `default-src 'self'`, sin scripts ni estilos en línea en producción, sin red externa
  (`connect-src` solo IPC). En desarrollo (`devCsp`) se permiten estilos en línea y la conexión de
  recarga de Vite.

## Dependencias

| Paquete | Versión | Para qué |
|---|---|---|
| `tauri` (crate) | 2.13 | Ventana, webview y comandos |
| `tauri-build` (crate) | 2.8 | Genera contexto y permisos en compilación |
| `tauri-plugin-dialog` (crate) | 2.9 | Diálogo nativo de carpetas, usado solo desde Rust |
| `@tauri-apps/api` | 2.13.0 | `invoke` desde la interfaz |
| `@tauri-apps/cli` | 2.13.0 | `tauri build` / `tauri dev` (local, no global) |
| `svelte` | 5.60.2 | Interfaz |
| `@sveltejs/vite-plugin-svelte` | 7.3.3 | Integración de Svelte con Vite |
| `vite` | 8.4.1 | Servidor de desarrollo y compilación de la interfaz |
| `typescript` | 6.0.3 | Tipos. No la 7: `svelte-check` 4.7 solo admite TS 5 y 6 |
| `svelte-check` | 4.7.9 | Comprobación de tipos de `.svelte` |
| `@tsconfig/svelte` | 5.0.9 | Configuración base de TypeScript para Svelte |
| `@types/node` | 24.19.4 | Tipos de `node:test` para las pruebas de `tests/` |

Requisitos del sistema: Rust 1.92 o posterior, Node.js (probado con 24), y el webview de cada
sistema (Windows: WebView2; Linux: `libwebkit2gtk-4.1-dev` y los paquetes de
https://tauri.app/start/prerequisites/; macOS: Xcode Command Line Tools).

## Comandos

```powershell
cd next/apps/desktop
npm ci                     # dependencias locales
npm run check              # svelte-check + comprobación de HTML
npm test                   # pruebas de src/lib, del formulario de perfiles, de Jugar y de permisos (node --test)
npm run build              # necesario antes de las pruebas de Rust (genera dist/)
cargo test --manifest-path src-tauri/Cargo.toml   # comandos Tauri con IPC simulado y permisos reales
npm run build              # solo la interfaz (dist/)
npm run tauri -- dev       # app con recarga en caliente
npm run tauri -- build --debug --no-bundle   # ejecutable sin instalador
```

El ejecutable queda en `src-tauri/target/debug/kero-desktop.exe` (Windows).

## Probar con datos ficticios

No uses tu `.TecniLauncher` real. Crea una copia de prueba desde `next/`:

```powershell
$d = Join-Path $env:TEMP "kero-ui-demo"
Copy-Item -Recurse crates\kero-legacy\tests\fixtures\normal "$d\tecni-normal"
Copy-Item -Recurse crates\kero-legacy\tests\fixtures\messy  "$d\tecni-messy"
New-Item -ItemType Directory "$d\tecni-vacia" | Out-Null
```

Luego, en la app, elige esas carpetas con «Elegir carpeta…». Crea un perfil (aparece al final de
`Data\perfiles.json` y se crea `Instances\<Nombre>`), edita otro (versión y loader bloqueados) y
renómbralo (su carpeta se renombra si se llamaba como él). Borra `$d` al terminar.

## Pendiente

- Detección de `.TecniLauncher` al arrancar (D12): sin hacer; la carpeta se elige a mano.
- Eliminar perfiles, duplicarlos y cambiar la carpeta del juego: sin hacer.
- Lista de versiones de Minecraft y de loaders desde internet: sin hacer (la versión se escribe a
  mano y Rust solo comprueba su forma).
- «Usar código» y «Compartir»: planificados (`next/docs/instance-codes.md`), no activados.
- Olvidar la carpeta recordada sin elegir otra: sin hacer (se puede cambiar, no borrar).
- Tipos TypeScript escritos a mano en `src/lib/types.ts`; generarlos desde Rust más adelante.
- Solo español.
- Linux y macOS: el CI comprueba que compila; no se ha probado la interfaz en esos sistemas.
