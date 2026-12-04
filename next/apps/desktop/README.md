# KeroLauncher Next · app de escritorio (Fase 2B: estructura visual y Jugar)

Interfaz de Next: **Tauri 2 + Svelte 5 + TypeScript**, en **modo solo lectura**. Sigue el diseño
aprobado en `next/docs/ui-design-proposal.md` (decisiones D1–D14) y las maquetas de `next/design/`.

- **Barra lateral:** Jugar y Ajustes activos. Complementos, ModPacks, KeroClient y Amigos se ven
  pero están deshabilitados y explicados. Por debajo de 1000 px solo muestra iconos.
- **Jugar:** elegir la carpeta de datos de Next, buscar y seleccionar perfiles (teclado: Ctrl+F,
  flechas, Inicio/Fin, Esc) y ver el detalle real del perfil (versión, loader, tiempo jugado,
  memoria, carpeta). El último jugado iría arriba y seleccionado, pero `state.json` (esquema 1) aún
  no guarda ese dato, así que se selecciona el primero. Cambiar la selección no reordena nada.
- **Ajustes:** pestañas «Launcher» y «Cuenta» que informan de lo que llegará. Desde «Datos y
  almacenamiento» se abre la **vista previa de importación** del launcher anterior (solo lectura;
  la importación real sigue siendo el comando `kero-import`).

Deshabilitado y explicado: JUGAR, crear/editar perfiles, usar código, mods, abrir carpeta,
compartir, cuentas, instalaciones e importar. No hay datos ficticios ni noticias en la app.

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

La lógica vive en el crate `next/crates/kero-view` (probado con el resto del núcleo). La app solo
llama a sus dos funciones: `library_view` y `legacy_preview_view`. El plan maestro proponía
`apps/desktop` y `ui/` por separado; aquí la interfaz está dentro de `apps/desktop` (estructura
estándar de Tauri).

`src-tauri` tiene su propio workspace para que `cargo test --workspace` en `next/` no necesite el
webview del sistema (WebKitGTK en Linux).

## Seguridad

- **Cuatro comandos, todos de lectura:** `choose_library_folder`, `reload_library`,
  `choose_legacy_folder`, `reload_legacy_preview`. `build.rs` los declara con
  `AppManifest::commands` y `capabilities/main.json` concede solo esos cuatro. No se conceden
  permisos de `core`, ni del diálogo, ni de sistema de archivos ni de shell.
- **La interfaz nunca envía rutas.** El diálogo de carpetas se abre desde Rust; la carpeta elegida
  queda en memoria y los comandos de recarga solo leen esa. Nada se recuerda entre ejecuciones.
- **Al arrancar no se lee nada.** El usuario tiene que elegir cada carpeta.
- **Lecturas limitadas:** en Next, solo `state.json` (y la lista de `backups/` si está dañado); en el
  WPF, solo `Data/perfiles.json`, `Data/perfiles.json.bak` y `Data/config.json`. De las carpetas de
  juego solo se consulta si existen (nunca rutas de red). No se leen sesiones, tokens ni secretos.
- **Sin efectos:** leer no crea carpetas, bloqueos, copias ni temporales (pruebas en
  `crates/kero-view/tests/view.rs`).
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
npm test                   # pruebas de src/lib (node --test)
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

## Pendiente

- Tipos TypeScript escritos a mano en `src/lib/types.ts`; generarlos desde Rust más adelante.
- Solo español.
- Linux y macOS: el CI comprueba que compila; no se ha probado la interfaz en esos sistemas.
