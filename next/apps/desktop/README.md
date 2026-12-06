# KeroLauncher Next · app de escritorio (Fase 2D: crear y editar perfiles)

Interfaz de Next: **Tauri 2 + Svelte 5 + TypeScript**. Todo es de **solo lectura** salvo tres comandos:
`import_apply`, que guarda una importación revisada y confirmada en la carpeta de Next elegida, y
`profile_create` / `profile_update`, que crean o editan un perfil en la carpeta abierta en Jugar. Sigue el diseño
aprobado en `next/docs/ui-design-proposal.md` (decisiones D1–D14) y las maquetas de `next/design/`.

- **Barra lateral:** Jugar y Ajustes activos. Complementos, ModPacks, KeroClient y Amigos se ven
  pero están deshabilitados y explicados. Por debajo de 1000 px solo muestra iconos.
- **Jugar:** elegir la carpeta de datos de Next (se recuerda entre aperturas, ver abajo), buscar y seleccionar perfiles (teclado: Ctrl+F,
  flechas, Inicio/Fin, Esc) y ver el detalle real del perfil (versión, loader, tiempo jugado,
  memoria, carpeta). El último jugado iría arriba y seleccionado, pero `state.json` (esquema 1) aún
  no guarda ese dato, así que se selecciona el primero. Cambiar la selección no reordena nada.
- **Ajustes:** pestañas «Launcher» y «Cuenta» que informan de lo que llegará. Desde «Datos y
  almacenamiento» → «Importar…» se abre el **asistente de importación** (ver abajo).
- **Asistente de importación** (maqueta `design/mockups/importar.html`): Origen (carpeta del WPF y
  carpeta de datos de Next, ambas elegidas a mano) → Perfiles (perfiles y ajustes compatibles) →
  Revisión (nuevos, ya importados, conflictos, omitidos y avisos) → Confirmar (qué se guardará y
  en qué ruta) → Resultado («Ver perfiles en Jugar» abre el destino y lo vuelve a leer). Se puede
  volver atrás y cancelar hasta pulsar «Importar». Cambiar origen, destino o selección anula el
  plan mostrado.
- **Carpeta recordada:** al iniciar, Jugar abre la última carpeta de datos elegida (con «Cambiar
  carpeta…» o con «Ver perfiles en Jugar» del asistente) sin volver a preguntar. Si ya no existe,
  no se puede leer, su `state.json` está dañado o las preferencias no se entienden, muestra un
  error claro y deja elegir otra; «Volver a leer» reintenta la misma. Una carpeta que falla al
  elegirla se muestra con su error pero no sustituye a la recordada.
- **Crear y editar perfiles** (Jugar → «Crear perfil», y «Editar» en el perfil seleccionado):
  nombre, versión de Minecraft, loader (Vanilla, Fabric, Forge, NeoForge, Quilt), versión del
  loader (opcional; vacía = la última), memoria («por defecto» o 1–16 GB) e icono (inicial o uno
  de los 10 incluidos). Rust valida todo antes de guardar y devuelve los errores por campo (nombre
  vacío, demasiado largo o con `\ / : * ? " < > |`, nombre ya usado sin distinguir mayúsculas,
  versión con caracteres no permitidos, Vanilla con versión de loader, memoria fuera de 0,5–64 GB,
  icono inexistente). Al guardar, Jugar se vuelve a leer y queda seleccionado el perfil creado o
  editado. **Cancelar (o Esc) no escribe nada.** Un doble clic en «Guardar» solo guarda una vez.
  La versión se comprueba con Mojang al pulsar JUGAR.
- **Jugar (Vanilla, cuenta offline):** solo perfiles Vanilla creados en Next. Nombre offline
  (3–16 caracteres; se propone el guardado en los ajustes, no se guarda), barra de avance,
  Cancelar mientras descarga, errores con pasos para resolverlos y últimas líneas si el juego se
  cierra con error. Importados y Fabric/Forge/NeoForge/Quilt muestran por qué no se pueden jugar.
  Comandos `play_start`, `play_cancel`, `play_status` (la interfaz consulta el estado; sin eventos).
  Detalles en `next/docs/play-vanilla.md`.
- **Perfiles importados del launcher anterior:** se pueden editar nombre, memoria e icono; la
  versión y el loader se muestran bloqueados (su carpeta de juego ya tiene mundos y mods de esa
  versión). Los cambios se guardan **solo en `state.json` de Next**: nunca se tocan
  `perfiles.json`, `config.json`, ni la carpeta del juego (mundos, mods…), que sigue siendo la
  misma. Renombrar no mueve ninguna carpeta. Volver a pasar el asistente marca esos perfiles como
  «ya importado» y conserva lo editado en Next.

Deshabilitado y explicado: JUGAR, eliminar perfiles, usar código, compartir, mods, abrir carpeta,
cuentas e instalaciones. «Usar código» y «Compartir» (códigos de instancia) están planificados en
`next/docs/instance-codes.md` y son una importación distinta de «Importar desde TecniLauncher». No hay datos ficticios ni noticias en la app.

Ventana: mínimo 800 × 520 (D14); si no cabe, el contenido se desplaza. Barra de título nativa por
ahora; la barra propia de Windows (D11) llega en otra entrega.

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

La lógica vive en los crates `next/crates/kero-view` (vistas de lectura) y `next/crates/kero-wizard`
(sesión del asistente sobre `kero-import` y `kero-storage`), probados con el resto del núcleo. Las
reglas de importación no se repiten en TypeScript: la interfaz solo muestra lo que devuelve Rust
(`src/lib/importFlow.ts` guarda el estado de los pasos). El plan maestro proponía
`apps/desktop` y `ui/` por separado; aquí la interfaz está dentro de `apps/desktop` (estructura
estándar de Tauri).

`src-tauri` tiene su propio workspace para que `cargo test --workspace` en `next/` no necesite el
webview del sistema (WebKitGTK en Linux).

## Seguridad

- **Doce comandos, tres escriben datos:** `startup_library`, `choose_library_folder`,
  `reload_library`, `profile_create`, `profile_update`, `import_reset`, `import_cancel`,
  `import_choose_source`, `import_choose_dest`, `import_prepare`, `import_apply` e
  `import_open_in_play`. `build.rs` los declara con `AppManifest::commands` y
  `capabilities/main.json` los concede solo a la ventana `main`. No se conceden permisos de `core`,
  ni del diálogo, ni de sistema de archivos ni de shell. Escrituras: `import_apply` (destino del
  asistente, a través de `kero-import::apply`) y `profile_create` / `profile_update` (a través de
  `kero-profiles`).
- **Crear y editar solo escriben `state.json` de la carpeta abierta en Jugar.** Los comandos no
  reciben rutas: la carpeta es la que Rust tiene abierta (si no hay, error `no_folder`). Reciben
  los campos del formulario y la revisión que la interfaz está viendo (`baseRevision`); si
  `state.json` cambió desde entonces, rechazan con `changed` y no guardan. Usan el mismo bloqueo,
  copia en `backups/`, guardado atómico y verificación que la importación, y rechazan una carpeta
  de datos que esté dentro de la carpeta de juego de algún perfil. No crean la carpeta del juego:
  un perfil nuevo apunta a `<carpeta de datos>/instances/<id>`, que se creará al instalar el juego
  (Jugar la muestra como «se creará al instalar el juego»). Si falla, la interfaz muestra el error
  y los pasos; el formulario sigue abierto con lo escrito.
- **La interfaz nunca envía rutas.** El diálogo de carpetas se abre desde Rust; las carpetas
  elegidas quedan en memoria.
- **Preferencias aparte (`kero-prefs`).** Solo se recuerda la carpeta de Jugar, en
  `preferences.json` dentro de la carpeta de configuración de la app (Windows:
  `%APPDATA%\online.tecnistudio.kerolauncher.next\`; Linux:
  `~/.config/online.tecnistudio.kerolauncher.next/`; macOS:
  `~/Library/Application Support/online.tecnistudio.kerolauncher.next/`). Contenido:
  `{"schema": 1, "libraryFolder": "<ruta absoluta>"}`. Nada de sesiones, credenciales ni perfiles;
  no está en la carpeta de datos ni dentro de `state.json`. Se guarda con temporal + renombrado; un
  enlace o un archivo de una versión más nueva no se sustituyen. Un archivo dañado se informa y se
  sustituye solo cuando el usuario elige otra carpeta. Las carpetas del asistente (origen y
  destino) no se recuerdan.
- **Misma validación de rutas:** la carpeta recordada o elegida pasa por las mismas comprobaciones
  que antes (ruta absoluta, carpeta real, `state.json` no enlazado) y además por
  `validate_destination` sin rutas protegidas (sin «..», sin rutas vacías). El asistente sigue
  validando su destino como antes; recordar una carpeta no lo salta.
- **El plan vive en Rust.** `import_prepare` calcula el plan con `kero-import::plan` y lo guarda en
  la sesión; la interfaz recibe una vista y un token de un solo uso. `import_apply` solo recibe ese
  token: vuelve a planificar con las mismas carpetas y selección y, si el resultado no coincide
  (origen o destino cambiados), rechaza con «plan caducado» y el motivo. Nunca aplica un plan
  distinto. Un segundo envío mientras se guarda recibe «ocupado»; después, «plan caducado».
- **Se mantienen las protecciones del motor:** destinos prohibidos (el propio WPF, carpetas de
  sistema, enlaces), bloqueo `kero-store.lock`, copia en `backups/`, guardado atómico y
  verificación. Tras un fallo se informa el estado comprobado (si `state.json` cambió y si queda
  bloqueo) y los pasos de recuperación. El éxito solo se muestra cuando se vuelve a leer el destino
  y contiene la nueva revisión.
- **No se puede cancelar mientras se guarda:** el motor no permite parar una escritura a medias de
  forma segura, así que durante «Importando…» los botones y Esc quedan bloqueados.
- **Al arrancar solo se lee la carpeta recordada** (su `state.json`), nunca otras ni el launcher
  antiguo. En el primer inicio no se lee ni se crea nada.
- **Lecturas limitadas:** en Next, solo `state.json` (y la lista de `backups/` si está dañado); en el
  WPF, solo `Data/perfiles.json`, `Data/perfiles.json.bak` y `Data/config.json`. Las instancias
  antiguas quedan como rutas externas: no se copian, mueven ni modifican. De las carpetas de
  juego solo se consulta si existen (nunca rutas de red). No se leen sesiones, tokens ni secretos.
- **Sin efectos al leer:** elegir carpetas, preparar y revisar no crean carpetas, bloqueos, copias
  ni temporales (pruebas en `crates/kero-view/tests/view.rs` y `crates/kero-wizard/tests/wizard.rs`).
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
npm test                   # pruebas de src/lib, del asistente, del formulario de perfiles, de Jugar y de permisos (node --test)
npm run build              # necesario antes de las pruebas de Rust (genera dist/)
cargo test --manifest-path src-tauri/Cargo.toml   # comandos Tauri con IPC simulado y permisos reales
npm run build              # solo la interfaz (dist/)
npm run tauri -- dev       # app con recarga en caliente
npm run tauri -- build --debug --no-bundle   # ejecutable sin instalador
```

El ejecutable queda en `src-tauri/target/debug/kero-desktop.exe` (Windows).

## Probar con datos ficticios

No uses tus datos reales. Crea carpetas temporales desde `next/`:

```powershell
$d = Join-Path $env:TEMP "kero-ui-demo"
Copy-Item -Recurse crates\kero-legacy\tests\fixtures\normal "$d\legacy-normal"
Copy-Item -Recurse crates\kero-legacy\tests\fixtures\messy  "$d\legacy-messy"
New-Item -ItemType Directory "$d\next-vacia" | Out-Null
# Datos de Next: importar el fixture con el comando (vista previa y luego --confirm <código>)
cargo run -q -p kero-import --bin kero-import -- --legacy-root "$d\legacy-normal" --dest "$d\next-datos" --all-profiles --settings
```

Luego, en la app, elige esas carpetas con «Elegir carpeta…».

Para el asistente: Ajustes → «Importar…», origen `$d\legacy-normal` y destino `$d\next-vacia`. Al
terminar, «Ver perfiles en Jugar». Repetir muestra los perfiles como «ya importado».

Para crear y editar: abre `$d\next-datos` en Jugar, crea un perfil, edita uno importado (versión y
loader bloqueados) y vuelve a pasar el asistente o `kero-import` sobre el mismo destino: los
perfiles salen «ya importado» y lo editado se conserva. Borra `$d` al terminar.

## Pendiente

- Detección de `.TecniLauncher` al arrancar (D12): sin hacer; el origen se elige siempre a mano.
- Eliminar perfiles, duplicarlos y cambiar la carpeta del juego: sin hacer.
- Lista de versiones de Minecraft y de loaders desde internet: sin hacer (la versión se escribe a
  mano y Rust solo comprueba su forma).
- «Usar código» y «Compartir»: planificados (`next/docs/instance-codes.md`), no activados.
- Olvidar la carpeta recordada sin elegir otra: sin hacer (se puede cambiar, no borrar).
- Cancelar durante el guardado: no se ofrece (ver Seguridad).
- Tipos TypeScript escritos a mano en `src/lib/types.ts`; generarlos desde Rust más adelante.
- Solo español.
- Linux y macOS: el CI comprueba que compila; no se ha probado la interfaz en esos sistemas.
