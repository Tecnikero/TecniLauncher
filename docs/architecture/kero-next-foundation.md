# KeroLauncher Next — Fundamentos técnicos (Fase 0)

> **Estado:** aprobado (D1–D3 aprobadas el 2026-12-04; **D3 revisada el 2026-12-06**: Next usa en el sitio los datos del WPF, que se retira al lanzar) · **Fecha:** 2026-12-04, revisión 2026-12-06 · **Base analizada:** `master` @ `8245d15` (KeroLauncher 1.6.3)
>
> Este documento es el plan maestro de la migración de KeroLauncher (WPF/.NET) a KeroLauncher Next (núcleo Rust, multiplataforma). Es solo diseño: no cambia código, datos, cuentas ni infraestructura.
>
> Convención: lo marcado como **[Verificado]** se comprobó leyendo el repositorio. Lo marcado como **[Por verificar]** es una suposición razonable que debe confirmarse con una prueba antes de depender de ella.

---

## Índice

1. [Resumen ejecutivo](#1-resumen-ejecutivo)
2. [Arquitectura actual](#2-arquitectura-actual)
3. [Arquitectura objetivo](#3-arquitectura-objetivo)
4. [Decisión de interfaz: Tauri y frontend](#4-decisión-de-interfaz-tauri-y-frontend)
5. [Migración de datos existentes](#5-migración-de-datos-existentes)
6. [Almacenamiento seguro por sistema](#6-almacenamiento-seguro-por-sistema)
7. [Matriz de soporte inicial](#7-matriz-de-soporte-inicial)
8. [Plan de pruebas](#8-plan-de-pruebas)
9. [Amigos v1](#9-amigos-v1)
10. [Modelo de datos en Supabase y RLS conceptual](#10-modelo-de-datos-en-supabase-y-rls-conceptual)
11. [Datos que no se guardan ni se exponen](#11-datos-que-no-se-guardan-ni-se-exponen)
12. [Fases de migración](#12-fases-de-migración)
13. [No hacer todavía](#13-no-hacer-todavía)
14. [Decisiones aprobadas](#14-decisiones-aprobadas)
15. [Primer cambio de código recomendado](#15-primer-cambio-de-código-recomendado)

---

## 1. Resumen ejecutivo

- KeroLauncher es hoy **una sola aplicación WPF** (`net10.0-windows`) con casi toda la lógica dentro de `MainWindow.xaml.cs` (~4.000 líneas). La lógica de Minecraft la aporta la librería **CmlLib** (.NET).
- KeroLauncher Next será un **núcleo Rust** dividido en crates (paquetes) independientes de la interfaz, con una **interfaz Tauri 2 + frontend web**.
- El launcher WPF **sigue siendo el producto en producción** hasta que Next alcance paridad. **Al lanzar Next, el WPF se retira:** no hay convivencia ni dos programas escribiendo los mismos datos.
- **Next usa los datos del WPF en el sitio** (D3 revisada): lee y escribe `%APPDATA%\.TecniLauncher\Data\perfiles.json` y `config.json` con el mismo formato, usa `Global\` como carpeta compartida de Minecraft y las instancias siguen en `Instances\<Nombre>\`. No hay importación ni copia.
- **No se migran sesiones.** Cada cuenta inicia sesión de nuevo en Next (motivos en la §5.4).
- Secretos: una **clave maestra en el almacén seguro del sistema** (Credential Manager, Keychain o Secret Service) que cifra un archivo local de sesiones. Así funciona igual en los tres sistemas.
- Primera función social: **Amigos v1** (solicitudes, lista, en línea/desconectado, “última vez”, privacidad y bloqueo), solo con cuenta TecniStudio, implementada con **funciones RPC de Supabase y RLS estricta**.

---

## 2. Arquitectura actual

### 2.1 Proyectos  [Verificado]

Solución: `TecniLauncher.slnx` (desde diciembre de 2026, solo en la rama `legacy/wpf`)

| Proyecto | Destino | Rol |
|---|---|---|
| `TecniLauncher/TecniLauncher.csproj` | `net10.0-windows`, `WinExe`, `UseWPF` | La aplicación completa: interfaz, lógica y servicios. |
| `TecniLauncher.Analytics/` | `net10.0` (multiplataforma) | Estadísticas voluntarias (consentimiento, cola de eventos, almacenamiento atómico). Sin dependencias de Windows. |
| `TecniLauncher.Analytics.Tests/` | — | Pruebas de la analítica (privacidad y formato). |

No hay pruebas para la aplicación principal. La única capa ya separada y portable es la analítica.

### 2.2 Dependencias principales  [Verificado]

| Paquete | Versión | Uso |
|---|---|---|
| `CmlLib.Core` | 4.0.6 | Manifiesto de versiones, librerías, assets, runtime Java, construcción del proceso del juego. |
| `CmlLib.Core.Auth.Microsoft` | 3.3.1 | Inicio de sesión Microsoft → Xbox → Minecraft (usa `XboxAuthNet`, `XboxAuthNet.Game`). |
| `CmlLib.Core.Installer.Forge` | 1.1.1 | Instalación de Forge (envuelta en `ForgeInstallerSinAnuncio.cs`). |
| `CmlLib.Core.Installer.NeoForge` | 4.0.1 | Instalación de NeoForge. |
| `DiscordRichPresence` | 1.6.1.70 | Presencia en Discord. |
| `Microsoft.Web.WebView2` | 1.0.4258.31 | Visor de skins 3D y descripciones de mods. |
| `Markdig`, `MdXaml` | — | Markdown (novedades/descripciones). |
| `Newtonsoft.Json` | 13.0.4 | JSON (convive con `System.Text.Json`). |

Fabric y Quilt se instalan con código propio contra `meta.fabricmc.net` y `meta.quiltmc.org`.

### 2.3 Puntos de entrada  [Verificado]

- `App.xaml.cs → OnStartup`:
  1. Captura de excepciones globales.
  2. `Core.Inicializar()` → crea rutas, `MinecraftLauncher` global, carga `perfiles.json`, siembra secretos desde `seed.key` / `curseforge.key` si existen junto al `.exe`.
  3. `LogService.Iniciar()` y `Core.CargarConfiguracion()`.
  4. Argumento `--init-secrets`: solo siembra secretos y sale.
  5. **Instancia única** con `Mutex` y `EventWaitHandle` con nombre (`Local\TecniLauncher.*`).
  6. Inicializa la analítica y abre `MainWindow`.
- Ventanas auxiliares: `VentanaBienvenida` (novedades), `VentanaConsentimiento` (analítica), `VentanaMensaje`.

### 2.4 Estructura en disco  [Verificado]

Raíz: `%APPDATA%\.TecniLauncher\`

```
.TecniLauncher/
├─ Data/
│  ├─ config.json            ← configuración general (JSON plano)
│  ├─ perfiles.json          ← lista de perfiles/instancias (JSON plano)
│  ├─ *.bak / *.tmp          ← restos de la escritura atómica
│  ├─ tcl_session.json       ← caché de sesión Microsoft (escrita por CmlLib; el launcher no la cifra)
│  ├─ tecni_session.bin      ← sesión TecniStudio cifrada con DPAPI (+ refresh token)
│  ├─ secrets.bin            ← diccionario de secretos cifrado con DPAPI
│  ├─ analytics.json         ← estado de la analítica (sin token)
│  └─ analytics-queue.json   ← cola de eventos pendientes
├─ Global/                   ← compartido por todas las instancias
│  ├─ assets/  libraries/  versions/  runtime/
│  └─ authlib-injector.jar   ← verificado por SHA-256
├─ Instances/<Nombre>/       ← carpeta de juego de cada perfil (mods, saves, config…)
└─ Logs/                     ← launcher-AAAAMMDD.log (7 días) y consola-<perfil>-<fecha>.log
```

Cada instancia usa una `MinecraftPath` “híbrida”: su propia carpeta de juego, pero `assets`, `libraries`, `versions` y `runtime` de `Global/`.

**Uso por Next (D3 revisada):** esta misma estructura es la de Next. Qué hace Next con cada parte:

| Ruta | Next | Nota |
|---|---|---|
| `Data/perfiles.json`, `Data/config.json` | **Lee y escribe**, mismo formato, misma clave `Nombre`. Escritura atómica `.tmp` + reemplazo con `.bak`, como `Core.EscribirAtomico`. | Campos que Next no conoce se conservan tal cual. Sin cambios, el archivo no se reescribe. [Verificado con prototipo: ida y vuelta byte a byte, §5.6] |
| `Data/*.bak`, `*.tmp` | Los genera la escritura atómica. | Nunca se borran datos del usuario. |
| `Data/tcl_session.json`, `tecni_session.bin`, `secrets.bin` | **No los lee ni los toca.** | Sesiones nuevas en el almacén seguro de Next (§5.4, §6). |
| `Data/analytics*.json` | No los lee ni los toca. | El consentimiento se vuelve a pedir. |
| `Global/` | **Raíz de Minecraft compartida** (`versions`, `libraries`, `assets`, `runtime`). Lo que ya está y pasa la verificación SHA-1/tamaño no se vuelve a descargar. | [Verificado para `versions`, `libraries` y `assets`. Java se descarga otra vez: otra ruta y otra versión, §5.6] |
| `Global/authlib-injector.jar` | Se reutiliza si su SHA-256 coincide. | |
| `Instances/<Nombre>/` | Carpeta de juego del perfil (`RutaCarpeta`). No se mueve ni se copia. | |
| `Logs/` | Next escribe sus propios registros con otro prefijo. | [Por decidir: carpeta y prefijo] |

En Linux y macOS no existe `.TecniLauncher` del WPF. Next crea la misma estructura en la carpeta de datos del sistema (§5.2) para que el código sea uno solo.

### 2.5 Gestión de perfiles  [Verificado]

`Perfil.cs` — se serializa tal cual en `perfiles.json`:

| Campo | Tipo | Notas para la migración |
|---|---|---|
| `Nombre` | string | **Es la clave del perfil.** No hay ID. También se usa como nombre de carpeta y en `config.json → UltimoPerfil`. |
| `Version` | string | Versión de Minecraft. |
| `TipoLoader` | string | `Vanilla`, `Fabric`, `Forge`, `NeoForge`, `Quilt`. |
| `VersionLoaderExacta` | string | Puede estar vacía (= última). |
| `RutaCarpeta` | string | **Ruta absoluta de Windows.** |
| `MemoriaRam` | int (MB) | |
| `ModoRendimientoActivado` | bool | Añade los flags de Aikar a la JVM. |
| `SegundosJugados` | long | |
| `IconoPath` | string | URI de recurso WPF (`/Resources/Icons/iconN.png`). Hay que traducirlo. |

`config.json` contiene: `UltimoNombreOffline`, `MostrarSnapshots`, `JuegoAncho`, `JuegoAlto`, `PantallaCompleta`, `EsTecniStudio`, `IdiomaActual`, `DiscordRpcActivado`, `FuentePreferida` (`Modrinth`/`CurseForge`), `ConsolaDepuracionActiva`, `UltimasNovedadesVistas`, `UltimoPerfil`, `PreferirUltimaVersion`.

Escritura: `Core.EscribirAtomico` (archivo `.tmp` + `File.Replace` con `.bak`). Es una buena práctica que Next debe conservar.

### 2.6 Descargas e instalación  [Verificado]

- **HTTP:** `AppHttpClient` con dos clientes: APIs (compresión, 30 s) y descargas (sin límite global; límite por llamada). Descargas a `.part` y luego renombrado.
- **Juego base:** `CmlLib` descarga y verifica versiones, librerías, assets y el runtime Java de Mojang en `Global/`.
- **Loaders:** Fabric y Quilt con instalador propio; Forge y NeoForge con los instaladores de CmlLib.
- **Contenido:** `ModrinthAPI.cs`, `CurseForgeAPI.cs` (requiere clave de API), `ModpacksApi.cs`. Modpacks `.mrpack` y CurseForge (`manifest.json`, convertido a la misma “receta” que `.mrpack`).
- **Mods bloqueados de CurseForge:** los que no permiten descarga por terceros se abren en el navegador y se recogen de la carpeta Descargas (`MainWindow.ModsBloqueados.cs`, verificación SHA-1).
- **Actualizar mods:** `MainWindow.ActualizarMods.cs`.
- **Códigos para compartir:** `ShareService` crea y lee un manifiesto de instancia (mods/shaders/texturas de Modrinth o CurseForge) con un código de 6 dígitos mediante las RPC de Supabase `crear_perfil_compartido` y `obtener_perfil_compartido`.
- **KeroClient (antes TecniClient):** catálogo de clientes en `tecniclients.json` (GitHub raw), con lista opcional de nicknames permitidos y SHA-256 del modpack.

### 2.7 Autenticación  [Verificado]

| Modo | Cómo funciona hoy | Persistencia |
|---|---|---|
| **Microsoft premium** | `JELoginHandlerBuilder` de CmlLib: interactivo y silencioso. | `Data/tcl_session.json`, formato y protección decididos por la librería. **El código del launcher no lo cifra.** |
| **TecniStudio** | `POST /auth/v1/token?grant_type=password` a Supabase con email y contraseña. Lee `username` de la tabla `perfiles`. El UUID de juego es el `id` del usuario de Supabase sin guiones. Al jugar se inyecta **authlib-injector 1.2.8** (SHA-256 fijado) apuntando a la Edge Function `yggdrasil` de Supabase. | `tecni_session.bin` cifrado con DPAPI (usuario actual + entropía fija), con refresh token y caducidad. Renovación con margen de 5 min; Supabase **rota** el refresh token en cada uso. |
| **Offline** | UUID v3 derivado de `MD5("OfflinePlayer:" + nombre)`; token ficticio. | Solo `UltimoNombreOffline` en `config.json`. |

Skins: la Edge Function `yggdrasil` (TecniStudio) o `minotar.net` (premium/offline). La subida de skins se hace en la web de TecniStudio, no en el launcher.

La URL del proyecto Supabase está escrita en el código en varios sitios (`AuthService`, `ShareService`, `SkinUtils`, `MainWindow`). La clave `anon` se siembra en `secrets.bin`.

### 2.8 Actualizaciones  [Verificado]

- Manifiesto: `TecniLauncher-Data/LauncherUpdate/versionV2.json` (GitHub raw) → versión, crítica, enlace, SHA-256 y firma.
- Verificación: SHA-256 en tiempo constante **y** firma **ECDSA P-256** con clave pública incrustada.
- Validación del ZIP: número de entradas, tamaño total (2 GB) y protección contra rutas que salen de la carpeta (*zip-slip*).
- Aplicación: genera `update_script.bat` (`taskkill`, `xcopy`, reinicio) y lo ejecuta con `cmd.exe`. **Solo funciona en Windows.**
- Noticias: `Web/noticias.json` en el mismo repositorio de datos.

### 2.9 Otros servicios  [Verificado]

- `LogService`: registro diario rotado (2 MB, 7 días) con **ocultación de JWT, bearer y campos sensibles**. Hay que conservar esta ocultación.
- `ConsolaJuegoService`: captura stdout/stderr del juego a un archivo.
- `CacheService`: limpieza de instaladores, temporales y logs; no sigue enlaces simbólicos.
- `DiscordRpcService`, `NewsService`.
- Idiomas: `lang/es-ES.xaml`, `en-US.xaml`, `pt-BR.xaml` (diccionarios de recursos XAML).

### 2.10 Partes dependientes de Windows  [Verificado]

| Área | Dónde | Sustituto en Next |
|---|---|---|
| Interfaz WPF/XAML, `BitmapImage`, `ResourceDictionary` | Todo `*.xaml`, `MainWindow*.cs`, `NewsService`, `TecniClientModel` | Frontend web en Tauri |
| Idiomas en XAML | `lang/*.xaml`, `Core.T`, `Core.CambiarIdioma` | Archivos JSON de traducción (convertir los XAML una vez) |
| DPAPI (`ProtectedData`) | `SecretsManager`, `AuthService` (sesión TecniStudio), token de analítica | Almacén seguro del sistema + archivo cifrado (§6) |
| Instancia única con `Mutex`/`EventWaitHandle` con nombre | `App.xaml.cs` | Plugin de instancia única de Tauri |
| `user32` `MonitorFromWindow`/`GetMonitorInfo` | `WindowHelper`, ajuste de ventana en `MainWindow` | API de ventanas/monitores de Tauri |
| `kernel32` `GlobalMemoryStatusEx` | RAM física en `MainWindow` | Crate `sysinfo` [Por verificar] |
| `shell32` `SHGetKnownFolderPath` | Carpeta Descargas en `ModsBloqueados` | Crate `directories` / `dirs` |
| `explorer.exe` | Abrir carpetas y logs | Plugin *opener* de Tauri |
| `update_script.bat`, `cmd`, `taskkill`, `xcopy` | `UpdateService` | Actualizador de Tauri (§3.5) |
| WebView2 | Visor de skins, descripción de mods | El propio webview de Tauri |
| `%APPDATA%` fijo | `Core.Inicializar`, constructor de `Perfil`, `LogService` | Rutas por sistema (§5.2) |
| `OsFamily = "windows"` fijo | `AnalyticsHost` | Valor según el sistema |
| Inicio de sesión Microsoft interactivo | `CmlLib.Core.Auth.Microsoft` | Flujo OAuth propio con navegador del sistema (§3.6) |

---

## 3. Arquitectura objetivo

### 3.1 Principios

1. **El núcleo no conoce la interfaz.** Toda la lógica vive en crates Rust que se pueden probar sin ventana.
2. **Una sola fuente de verdad por dato.** Perfiles y ajustes en `perfiles.json`/`config.json` (formato del WPF); cuenta y amigos en Supabase.
3. **Las capacidades por sistema se declaran, no se adivinan.** Si una función no está disponible en un sistema, la interfaz lo sabe por una consulta al núcleo (`capabilities()`), no por comprobaciones repartidas por el código.
4. **Nada sensible sale del núcleo hacia la interfaz.** El frontend nunca recibe tokens; solo estados (“sesión activa como X”).
5. **Seguridad igual o mejor que la actual:** hashes, firmas, protección *zip-slip*, escritura atómica y ocultación de secretos en logs se conservan.

### 3.2 Capas

```
┌───────────────────────────────────────────────────────────────┐
│ Interfaz (frontend web: Svelte + TypeScript)                  │
│  pantallas, estado de vista, i18n. Sin tokens ni rutas reales. │
└──────────────▲───────────────────────────────┬────────────────┘
               │ eventos (progreso, estado)    │ comandos tipados
┌──────────────┴───────────────────────────────▼────────────────┐
│ Shell Tauri (apps/desktop)                                     │
│  comandos, ventana, bandeja, instancia única, permisos         │
└──────────────▲────────────────────────────────────────────────┘
               │ llamadas a crates
┌──────────────┴────────────────────────────────────────────────┐
│ Núcleo Rust                                                    │
│  kero-core · kero-storage · kero-secrets · kero-minecraft      │
│  kero-content · kero-accounts · kero-auth-msa                  │
│  kero-tecnistudio · kero-updater · kero-legacy                 │
└──────────────▲─────────────────────────────▲──────────────────┘
               │ disco / almacén seguro      │ HTTPS
        Sistema operativo           Mojang · Microsoft · Modrinth
                                    CurseForge · Supabase (TecniStudio)
```

### 3.3 Crates y responsabilidades

| Crate | Responsabilidad | No hace |
|---|---|---|
| `kero-core` | Tipos de dominio: `Profile` (clave = `Nombre`, como en el WPF; el ID interno se deriva del nombre), `Instance`, `Settings`, `Loader`, `AccountKind`, errores comunes, `capabilities()`. | Nada de E/S. |
| `kero-storage` | Rutas por sistema, escritura atómica (`.tmp` + reemplazo con `.bak`), bloqueo entre procesos de Next. | Secretos. Formato propio de perfiles (ya no hay `state.json`; ver §3.4). |
| `kero-secrets` | Trait `SecretStore`; implementación con clave maestra en el almacén del sistema + archivo cifrado (§6). | Lógica de cuentas. |
| `kero-legacy` | **Lectura y escritura** de `perfiles.json` y `config.json` en el formato del WPF (D3 revisada), conservando campos desconocidos y sin reescribir si nada cambió. Conversión al modelo de Next. | Cambiar el formato del WPF o “arreglar” datos en silencio. Tocar sesiones o secretos. |
| ~~`kero-import`~~, ~~`kero-wizard`~~ | **Se eliminan** (D3 revisada): no hay importación ni copia a `state.json`. | — |
| `kero-minecraft` | Manifiesto de Mojang, librerías, assets, runtime Java, *natives*, argumentos de lanzamiento, loaders (Fabric, Quilt, Forge, NeoForge), proceso del juego y consola. | Cuentas (recibe una “identidad de juego” ya resuelta). |
| `kero-content` | Modrinth, CurseForge, modpacks (`.mrpack` y CurseForge), actualización de mods, mods bloqueados, códigos para compartir. | Lanzar el juego. |
| `kero-accounts` | Lista de cuentas, cuenta activa, tipo (premium / TecniStudio / offline), UUID offline. Orquesta los proveedores. | Hablar HTTP directamente. |
| `kero-auth-msa` | Microsoft → Xbox Live → XSTS → Minecraft Services. **Compilado y activo solo en Windows** al principio (`cfg` + *feature*). | Guardar contraseñas (nunca las ve). |
| `kero-tecnistudio` | Cliente de Supabase: auth (login, refresh con rotación, logout), perfil, skins, compartir, **Amigos**, presencia. | Usar la `service_role` (jamás en el cliente). |
| `kero-updater` | Comprobación y aplicación de actualizaciones de Next. | Actualizar el launcher WPF. |
| `kero-play` / `kero-profiles` | Crear, editar y jugar perfiles **sobre `perfiles.json`** e `Instances\<Nombre>\`. | — |
| `apps/desktop` | Shell Tauri: expone comandos y eventos, aplica permisos de Tauri. | Lógica de negocio. |
| `ui/` | Frontend web. | Acceso a disco o red de terceros. |

### 3.4 Almacenamiento

- **Perfiles y ajustes:** `Data/perfiles.json` y `Data/config.json` del WPF, en su formato (D3 revisada). Escritura atómica `.tmp` + reemplazo con `.bak`. No hay `schema_version`: el formato lo define el WPF y Next no lo cambia. Campos desconocidos se conservan.
- **Lo que el WPF no guarda** (p. ej. cuentas sin secretos, datos de Amigos en caché): en archivos propios de Next dentro de `Data/` con nombres que el WPF no usa. [Por decidir: nombres]
- **Clave del perfil:** `Nombre`, igual que el WPF. Renombrar un perfil cambia la clave y, si la carpeta sigue el patrón `Instances\<Nombre>`, hay que decidir si se renombra la carpeta. [Por verificar: qué hace hoy el WPF al renombrar]
- Las instancias siguen siendo carpetas normales de Minecraft.
- Sin convivencia con el WPF (se retira al lanzar): `instance.lock` solo protege de dos ventanas de Next a la vez.
- El `state.json` de las fases 2 y 3A de `next/` queda obsoleto. [Por decidir: qué hacer con las carpetas de datos de prueba que lo usan; nunca se borran solas]

### 3.5 Actualizador

- Recomendación: **plugin oficial de actualización de Tauri**, con firma propia de Next (par de claves nuevo, distinto del ECDSA actual) y manifiesto en el mismo repositorio de datos (`TecniLauncher-Data`), en una ruta nueva para no romper `versionV2.json`.
- Conservar las garantías actuales: firma obligatoria, no instalar sin verificar y no seguir enlaces ni rutas fuera de la carpeta.
- El launcher WPF sigue con su actualizador. El paso de WPF a Next será una **descarga voluntaria** del instalador de Next, no una actualización automática que sustituya la app.

### 3.6 Autenticación Minecraft (premium)

- Flujo OAuth 2.0 de Microsoft con **navegador del sistema** (código de autorización + PKCE con redirección a *loopback*, o *device code*), luego Xbox Live → XSTS → `login_with_xbox` de Minecraft Services y comprobación de licencia.
- Requiere una **aplicación registrada en Azure** propiedad de TecniStudio y la **aprobación de Microsoft/Mojang** para usar la API de Minecraft con ese ID. Sin esa aprobación no se activa: no se reutilizan IDs de cliente ajenos ni se esquiva el requisito. Decisión D2 (§14), aprobada.
- Contraseñas de Microsoft: **nunca** pasan por el launcher. El usuario las escribe solo en la página de Microsoft.
- Tokens: refresh token de Microsoft guardado cifrado (§6); el token de Minecraft se usa en memoria y se renueva.
- Mismo diseño en Linux y macOS, pero **desactivado** hasta superar su prueba técnica separada.

### 3.7 Backend TecniStudio

- El mismo proyecto Supabase actual. Next usa: Auth, tabla `perfiles` (solo `username`, como hoy), RPC de compartir, Edge Function `yggdrasil` y, más adelante, las RPC de Amigos.
- La URL del proyecto y la clave `anon` son **configuración pública** (la seguridad está en la RLS, no en ocultarlas). Se compilan en el binario en un solo módulo de configuración, en lugar de repetirse por el código.
- Cualquier cambio de esquema se hace en una fase propia, con migraciones revisadas. **Esta fase no toca Supabase.**

---

## 4. Decisión de interfaz: Tauri y frontend

### 4.1 Opciones evaluadas

| Opción | A favor | En contra |
|---|---|---|
| **Tauri 2 + web** | Núcleo Rust nativo; binario pequeño; en Windows usa **WebView2, que el launcher ya necesita hoy**; el diseño actual (tarjetas, degradados, visor 3D de skins) se traduce bien a HTML/CSS; sistema de permisos por comando; plugins oficiales de actualizador, instancia única, *deep links* y *opener*. | Tres motores web distintos (WebView2, WKWebView, WebKitGTK): hay que probar en los tres; WebKitGTK en Linux es el más irregular. |
| Electron | Un solo motor (Chromium), ecosistema enorme. | El núcleo sería Node, no Rust (o Rust por FFI); ~100 MB extra y más memoria. Va contra el objetivo. |
| Rust nativo (Slint, egui, iced) | Sin webview; todo Rust. | Hay que rehacer de cero la parte visual, que hoy es muy rica; menos componentes listos; el visor de skins 3D y el Markdown cuestan más. |
| Avalonia (.NET) | Reutiliza C# y CmlLib; menos reescritura. | No cumple el objetivo de núcleo Rust. Es la alternativa si el objetivo cambiara a “solo multiplataforma”. |

**Recomendación: Tauri 2.** Es la única opción que cumple a la vez núcleo Rust, interfaz rica y tamaño razonable, y su riesgo principal (diferencias entre webviews) es medible con el plan de pruebas de la §8.

### 4.2 Frontend recomendado

**Svelte 5 + TypeScript + Vite**, compilado como sitio estático (sin servidor).

- Poco código de plantilla y salida pequeña: encaja con una app de escritorio con muchas pantallas sencillas y estado local.
- TypeScript con **tipos generados desde Rust** (p. ej. `specta`/`tauri-specta` o `ts-rs` [Por verificar]) para que comandos y eventos no se desincronicen.
- i18n con archivos JSON (`es-ES`, `en-US`, `pt-BR`) generados a partir de los `lang/*.xaml` actuales.

Alternativa aceptable: **React + TypeScript**, si se prioriza un ecosistema más grande o la experiencia previa del equipo. Decisión D1 (§14): **aprobado Svelte**.

### 4.3 Reglas del frontend

- Sin acceso directo a disco ni a internet de terceros: todo pasa por comandos del núcleo (salvo imágenes públicas de Modrinth/CurseForge, con CSP limitada a esos dominios).
- CSP estricta y sin `eval`. Las descripciones de mods (HTML de terceros) se sanean antes de mostrarse.
- Nunca recibe tokens, claves ni rutas de secretos.

---

## 5. Datos existentes: uso en el sitio

> **D3 revisada (2026-12-06):** ya no hay migración ni importación. Next abre los datos del WPF donde están y los sigue usando. El WPF se retira al lanzar Next.

### 5.1 Reglas

1. Next **lee y escribe** `Data/perfiles.json` y `Data/config.json` en el **mismo formato** que el WPF. Nunca cambia el formato ni “arregla” valores en silencio: si algo no se entiende, se muestra y se conserva.
2. **Nunca se borran datos del usuario.** Escritura atómica `.tmp` + reemplazo con `.bak`.
3. **Las instancias no se copian ni se mueven.** `RutaCarpeta` se usa tal cual.
4. Si Next no cambia nada, **no reescribe** el archivo (ida y vuelta byte a byte, §5.6).
5. Sesiones, secretos y analítica del WPF **no se leen** (§5.4).
6. El WPF y Next no se usan a la vez: el WPF se retira al lanzar Next.

### 5.2 Rutas de Next

| Sistema | Datos de Next | Instancias nuevas |
|---|---|---|
| Windows | `%APPDATA%\.TecniLauncher\` (la del WPF) | `%APPDATA%\.TecniLauncher\Instances\<Nombre>\` |
| Linux | `$XDG_DATA_HOME/.TecniLauncher/` (por defecto `~/.local/share/.TecniLauncher/`) [Por decidir: nombre de carpeta] | `…/Instances/<Nombre>/` |
| macOS | `~/Library/Application Support/.TecniLauncher/` [Por decidir: nombre de carpeta] | `…/Instances/<Nombre>/` |

Las rutas se obtienen con la crate `directories` (o equivalente), no se escriben a mano. El usuario podrá elegir otra carpeta de instancias más adelante.

`Global/` (assets, librerías, versiones, runtime) es la **raíz de Minecraft de Next** (configurable). Lo que ya está y pasa la verificación SHA-1/tamaño no se descarga otra vez. Ver el resultado de la comprobación en §5.6.

### 5.3 Correspondencia de datos (lectura y escritura en el sitio)

| Campo del WPF | Uso en Next | Regla |
|---|---|---|
| `Perfil.Nombre` | Clave y nombre del perfil | Sigue siendo la clave. El ID interno de Next se deriva del nombre y no se guarda en el archivo. |
| `Perfil.RutaCarpeta` | Carpeta de juego | Si no existe, se muestra “carpeta no encontrada”; no se crea ni se cambia sola. |
| `Version`, `TipoLoader`, `VersionLoaderExacta`, `MemoriaRam`, `ModoRendimientoActivado` | Campos equivalentes | Valores fuera de rango se muestran y se conservan, no se corrigen. |
| `SegundosJugados` | Tiempo de juego | Next suma aquí el tiempo de sus partidas. |
| `IconoPath` | Icono | Se lee y se escribe en el formato del WPF. Desconocido → icono por defecto en pantalla, valor original conservado. |
| `UltimoPerfil` | Último perfil jugado | Next lo escribe solo cuando Minecraft abre su ventana (regla de `next/docs/play-vanilla.md`). |
| `UltimoNombreOffline` | Nombre offline | **Mismo algoritmo de UUID** (`MD5("OfflinePlayer:" + nombre)`, versión 3) [Verificado: probado en `kero-core`]. |
| Resto de `config.json` | Ajustes | Se leen y escriben con su nombre. Los que Next no usa se conservan. `EsTecniStudio` no se usa como prueba de sesión. |
| `analytics.json` | — | No se lee. Next vuelve a pedir consentimiento. |
| `secrets.bin`, `tecni_session.bin`, `tcl_session.json` | — | No se leen ni se tocan (§5.4). |

### 5.4 Por qué no se reutilizan las sesiones

- **TecniStudio:** la sesión del WPF está cifrada con DPAPI y su refresh token rota en cada uso. Aunque el WPF se retire, Next no lee secretos de otra app: crea su propia sesión con un nuevo inicio de sesión (un minuto).
- **Microsoft:** los tokens de la caché de CmlLib están ligados al ID de cliente que usa esa librería. Next usará el ID de su propia aplicación de Azure, así que esos tokens no sirven y no deben reutilizarse.
- **Secretos varios** (`supabase_anon_key`, clave de CurseForge, token de analítica): en Next la clave `anon` es configuración pública; el token de analítica se genera de nuevo con nuevo consentimiento; la clave de CurseForge es una decisión aparte (§12, riesgos).

### 5.5 Identidad de juego

Para no perder datos de jugador en mundos y servidores:

- **Offline:** UUID idéntico al actual (ver §5.3). Se cubrirá con pruebas usando valores calculados por el launcher WPF.
- **TecniStudio:** UUID = `id` del usuario de Supabase sin guiones (igual que hoy).
- **Premium:** UUID que devuelve Minecraft Services (no depende del launcher).

### 5.6 Comprobaciones previas al código (D3 revisada)

| Comprobación | Estado |
|---|---|
| Un `Global/` generado por el WPF (CmlLib) lo acepta Next sin descargar nada | **[Verificado, con una diferencia]** (2026-12-06, Windows, versión 1.21.1, copia de solo lo que usa esa versión: 985 MB). `versions/`, `libraries/` y `assets/` (índice 17, 3.913 objetos): **0 descargas**, todo pasa la verificación SHA-1/tamaño. **Java no:** CmlLib lo guarda en `runtime/<sistema>/<componente>/` sin manifiesto y Next en `runtime/<componente>/<sistema>/` + `<sistema>.manifest.json`, así que Next descargó Java entero (392 archivos, ~95 MB) al lado del de CmlLib, sin tocarlo. Además el Java de CmlLib era más antiguo (21.0.7) que el que publica hoy Mojang (21.0.13.1): 150 de 402 archivos no coinciden, así que **aunque Next leyera la ruta de CmlLib habría descarga parcial igualmente**. Segunda instalación: 0 descargas. Coste: ~95 MB por componente de Java la primera vez (`java-runtime-delta`; también `gamma` o `epsilon` si una versión los pide). |
| `perfiles.json` y `config.json` se leen y, sin cambios, se escriben byte a byte igual | **[Verificado con un prototipo]** (2026-12-06). Con una copia anonimizada de los archivos reales (5 perfiles; solo se cambiaron nombres, rutas y nombre offline) y con el fixture `normal` de `kero-legacy`: el `kero-legacy` actual los lee sin avisos, y un escritor que imita a `System.Text.Json` (`WriteIndented`; `JavaScriptEncoder.Default`, que escribe comillas, `&'+<>` y lo no ASCII como `\uXXXX`; CRLF; sin BOM ni salto final) produce **los mismos bytes** en los cuatro archivos. El prototipo está fuera del repositorio; el escritor real se hará en la tarea de código. Los fixtures dañados a propósito no se pueden leer y **no deben reescribirse nunca**. |

Hallazgos que afectan al diseño:

- `perfiles.json` del WPF guarda también dos campos **calculados**: `TiempoJugadoFormateado` (p. ej. `"5h 17m"`) y `DetallesVisuales` (p. ej. `"Fabric 0.20.1  •  8 GB RAM"`). Son propiedades de solo lectura en `Perfil.cs`: `System.Text.Json` las escribe pero **las ignora al leer** [Verificado leyendo `Perfil.cs`]. Para que el archivo siga igual que si lo escribiera el WPF, Next debe recalcularlas con las mismas fórmulas cuando cambie `SegundosJugados`, `MemoriaRam`, `TipoLoader` o `VersionLoaderExacta`. Ojo: `{gb:0.#}` usa la cultura del sistema (`4,5` en `es-ES`, `4.5` en `en-US`) y `"Xm "` lleva un espacio final por debajo de una hora.
- `IconoPath` también puede ser una **URL de Modrinth**, no solo `/Resources/Icons/iconN.png`.
- `RutaCarpeta` es la fuente de verdad de la carpeta; el patrón `Instances/<Nombre>` es solo lo habitual.
- Linux y macOS: no hay `Global/` de CmlLib que reutilizar; no se probó nada allí.

---

## 6. Almacenamiento seguro por sistema

### 6.1 Diseño común (cifrado por sobre)

1. Al primer uso, Next genera una **clave maestra aleatoria de 256 bits**.
2. La clave maestra se guarda en el **almacén seguro del sistema**.
3. Las sesiones (refresh tokens, caducidades) se guardan en `secrets.enc`, cifrado con **AEAD** (XChaCha20-Poly1305 o AES-256-GCM) usando la clave maestra.
4. Los secretos solo existen descifrados en memoria del núcleo, que los borra al terminar (`zeroize`).

Motivos: un formato igual en los tres sistemas; el Credential Manager de Windows limita el tamaño de cada secreto (unos 2,5 KB) y los tokens de Microsoft pueden superarlo; y cambiar de backend solo afecta a una clave.

### 6.2 Por sistema

| Sistema | Almacén de la clave maestra | Notas |
|---|---|---|
| **Windows** | **Credential Manager** (credencial genérica del usuario), vía crate `keyring`. | Protegido por la sesión de Windows del usuario, como DPAPI hoy. |
| **macOS** | **Keychain** del usuario (`keyring` → Security Framework). | El acceso queda ligado a la firma del binario: las builds sin firmar o con otra firma pedirán permiso. Hay que **firmar y notarizar** las versiones públicas. |
| **Linux** | **Secret Service** por D-Bus (GNOME Keyring, KWallet), vía `keyring`. | Puede no existir (gestores de ventanas mínimos, algunas instalaciones). Si no está: **no se guarda la sesión** y se avisa (“tendrás que iniciar sesión cada vez”). **Nunca** se guarda en claro sin decirlo. Un modo “archivo cifrado con contraseña local” queda como opción futura. |

Las capacidades concretas de la crate `keyring` en cada backend se confirmarán en la prueba técnica (Fase 1) [Por verificar].

### 6.3 Reglas de secretos

- Se guardan: refresh token de TecniStudio, refresh token de Microsoft (solo Windows), caducidades.
- No se guardan: contraseñas (ni de Microsoft ni de TecniStudio), tokens de acceso de larga vida en disco sin cifrar, la `service_role` de Supabase (nunca está en el cliente).
- Cerrar sesión borra la entrada local **y** revoca la sesión en el servidor cuando es posible (como hace hoy `logout?scope=local`).
- Los logs heredan las reglas de ocultación de `LogService` (JWT, bearer, `access_token`, `refresh_token`, `password`, `apikey`, `secret`).

---

## 7. Matriz de soporte inicial

| Función | Windows | Linux | macOS |
|---|:-:|:-:|:-:|
| Cuenta **Microsoft premium** | ✅ (tras aprobación de Azure, D2) | ⏸ prueba técnica separada | ⏸ prueba técnica separada |
| Cuenta **TecniStudio** | ✅ | ✅ | ✅ |
| Perfil **offline** | ✅ | ✅ | ✅ |
| Vanilla / Fabric / Quilt | ✅ | ✅ | ✅ |
| Forge / NeoForge | ✅ | ✅ | ✅ (versiones antiguas en Apple Silicon: ver riesgos) |
| Modrinth / CurseForge / modpacks | ✅ | ✅ | ✅ |
| Códigos para compartir | ✅ | ✅ | ✅ |
| KeroClient | ✅ | ✅ | ✅ |
| Skins TecniStudio (authlib-injector) | ✅ | ✅ | ✅ |
| **Amigos v1** | ✅ (con cuenta TecniStudio) | ✅ | ✅ |
| Discord Rich Presence | ✅ | ✅ [Por verificar] | ✅ [Por verificar] |
| Actualización automática | ✅ | ✅ (AppImage) / gestor de paquetes (`.deb`) | ✅ (requiere firma) |
| ~~Importar datos del launcher WPF~~ (ya no existe, D3 revisada) | — | — | — |
| Abrir perfiles y `Global/` del WPF sin cambios | ✅ | — | — |

Amigos requiere cuenta TecniStudio en todos los sistemas. Una cuenta premium u offline no tiene identidad social en v1.

Arquitecturas: Windows x64; Linux x64; macOS **Apple Silicon e Intel**. Windows ARM64 y Linux ARM64 quedan fuera del primer corte.

---

## 8. Plan de pruebas

### 8.1 Entornos

| Sistema | Versiones | Notas |
|---|---|---|
| Windows | 10 22H2 y 11 (x64) | Con y sin WebView2 preinstalado; con el launcher WPF instalado y con datos reales (copia). |
| Ubuntu | 22.04 LTS y 24.04 LTS | Sesión X11 **y** Wayland; GNOME (con keyring) y una sesión sin Secret Service. |
| macOS | 13 o posterior, Apple Silicon e Intel | Build firmada y sin firmar (para ver los avisos del Keychain). |

### 8.2 Automáticas (CI en los tres sistemas)

- **Unitarias:** UUID offline (comparado con valores del WPF), lectura y escritura de `perfiles.json`/`config.json` con *fixtures* reales anonimizados, ida y vuelta byte a byte sin cambios y conservación de campos desconocidos (incluidos archivos corruptos, vacíos o a medias), escritura atómica, rutas por sistema, protección *zip-slip*, verificación de hash y firma, ocultación de logs.
- **Integración sin red:** resolución de argumentos de lanzamiento con manifiestos grabados; instalación de loaders contra respuestas grabadas.
- **Contrato:** tipos Rust ↔ TypeScript generados y comprobados en CI.

### 8.3 Manuales por fase (lista de comprobación)

| Caso | Win | Ubuntu | macOS |
|---|:-:|:-:|:-:|
| Instalar, abrir, cerrar, abrir de nuevo (instancia única) | ☐ | ☐ | ☐ |
| Crear perfil vanilla y jugar en offline | ☐ | ☐ | ☐ |
| Fabric, Quilt, Forge y NeoForge en una versión moderna y en una antigua (p. ej. 1.12.2 / 1.16.5) | ☐ | ☐ | ☐ |
| Instalar modpack `.mrpack` y de CurseForge | ☐ | ☐ | ☐ |
| Mod bloqueado de CurseForge (descarga manual) | ☐ | ☐ | ☐ |
| Login TecniStudio, reinicio con sesión recordada, renovación de token, cierre de sesión | ☐ | ☐ | ☐ |
| Skin TecniStudio visible en el juego | ☐ | ☐ | ☐ |
| Login premium, silencioso tras reinicio, cierre de sesión | ☐ | — | — |
| Sin almacén seguro disponible (Linux sin Secret Service) | — | ☐ | — |
| ~~Importar datos del WPF~~ — ya no existe (D3 revisada) | — | — | — |
| Next abre perfiles y `Global/` del WPF sin cambios (sin descargas, archivos idénticos si no se edita nada) | ☐ | — | — |
| Jugar una instancia del WPF desde Next y comprobar que mundos y UUID offline se conservan | ☐ | — | — |
| Editar un perfil en Next: `perfiles.json` sigue siendo legible por el WPF (por si hay que volver atrás) | ☐ | — | — |
| Actualización firmada; actualización con firma mala rechazada | ☐ | ☐ | ☐ |
| Amigos: enviar, aceptar, rechazar, cancelar, eliminar, bloquear, privacidad | ☐ | ☐ | ☐ |
| Sin conexión: el launcher abre y deja jugar offline | ☐ | ☐ | ☐ |

### 8.4 Criterio general

Una fase no se cierra hasta que su lista está completa en los sistemas que la afectan y no hay pérdida de datos en `.TecniLauncher` en ningún caso.

---

## 9. Amigos v1

### 9.1 Alcance

Incluido:

- **Perfil social:** nombre de usuario TecniStudio (el `username` actual de `perfiles`) y avatar derivado de la skin (cabeza). Nada más.
- **Buscar** a una persona por **nombre de usuario exacto** (sin listados ni búsqueda parcial, para evitar recopilar usuarios).
- **Solicitudes:** enviar, cancelar (quien envía), aceptar o rechazar (quien recibe).
- **Amistades:** lista y eliminar amigo.
- **Presencia:** *En línea* / *Desconectado*.
- **Última conexión:** “Última vez hace X”, con precisión reducida.
- **Privacidad:** quién puede enviarme solicitudes; si muestro mi estado; si muestro mi última conexión.
- **Bloqueo básico:** bloquear y desbloquear.

Excluido en v1: chat, estado “jugando a…”, invitaciones, notificaciones push fuera del launcher, búsqueda por correo, sugerencias de amigos.

### 9.2 Reglas de comportamiento

| Situación | Resultado |
|---|---|
| A envía a B y ya existe una solicitud pendiente de B a A | Se acepta automáticamente (amistad). |
| A envía a B estando ya amigos o con solicitud pendiente A→B | Error “ya existe”. |
| B tiene “Nadie puede enviarme solicitudes” | Error genérico “no se puede enviar”, **el mismo** que si B no existe o te bloqueó (no revelar el motivo). |
| A bloquea a B | Se borra la amistad y las solicitudes entre ambos; B no puede enviar solicitudes a A; ninguno ve la presencia del otro. B **no** recibe aviso. |
| A desbloquea a B | No se recupera la amistad; hay que volver a enviar solicitud. |
| Límite de solicitudes | Máximo, p. ej., 20 solicitudes enviadas por día y 100 pendientes por usuario (ajustable). |

### 9.3 Presencia y última conexión

- Mientras el launcher está abierto con sesión TecniStudio, el núcleo llama a la RPC `heartbeat()` cada **60 s** (y al volver de suspensión).
- **En línea** = último latido hace menos de **2 min**. Al cerrar el launcher se llama a `go_offline()` (si falla, la ventana de 2 min lo resuelve).
- La **última conexión** se guarda y se devuelve **redondeada a 5 minutos**, y la interfaz la muestra en tramos (“hace unos minutos”, “hace 3 h”, “hace 2 días”, “hace más de un mes”). Así no sirve para vigilar horarios exactos.
- Respeta la privacidad: si el usuario oculta su estado, sus amigos lo ven siempre *Desconectado* y sin última conexión.
- v1 usa **sondeo** (refrescar la lista cada 60 s mientras la pestaña de amigos está abierta). Supabase Realtime queda como mejora posterior.

### 9.4 Privacidad (valores por defecto)

| Ajuste | Opciones | Por defecto |
|---|---|---|
| Quién puede enviarme solicitudes | Todos / Nadie | Todos |
| Mostrar si estoy en línea | Amigos / Nadie | Amigos |
| Mostrar mi última conexión | Amigos / Nadie | Amigos |

“Amigos de amigos” queda para más adelante.

---

## 10. Modelo de datos en Supabase y RLS conceptual

> **Conceptual. No aplicar.** Esta fase no modifica Supabase. Antes de crear nada hay que auditar el esquema real, en especial la tabla `perfiles` y sus políticas, que este documento solo conoce por el uso del launcher (`id`, `username`).

### 10.1 Tablas

```sql
-- Ajustes sociales (1 fila por usuario, se crea al usarse Amigos por primera vez)
social_settings (
  user_id            uuid primary key references auth.users(id) on delete cascade,
  allow_requests     text not null default 'everyone' check (allow_requests in ('everyone','nobody')),
  presence_visible   text not null default 'friends'  check (presence_visible in ('friends','nobody')),
  last_seen_visible  text not null default 'friends'  check (last_seen_visible in ('friends','nobody')),
  updated_at         timestamptz not null default now()
)

-- Solicitudes
friend_requests (
  id           uuid primary key default gen_random_uuid(),
  sender_id    uuid not null references auth.users(id) on delete cascade,
  receiver_id  uuid not null references auth.users(id) on delete cascade,
  status       text not null default 'pending'
               check (status in ('pending','accepted','declined','cancelled')),
  created_at   timestamptz not null default now(),
  responded_at timestamptz,
  check (sender_id <> receiver_id)
)
-- índice único parcial: una sola solicitud pendiente por pareja y sentido
-- unique (sender_id, receiver_id) where status = 'pending'

-- Amistades (una fila por pareja, ordenada)
friendships (
  user_a     uuid not null references auth.users(id) on delete cascade,
  user_b     uuid not null references auth.users(id) on delete cascade,
  created_at timestamptz not null default now(),
  primary key (user_a, user_b),
  check (user_a < user_b)
)

-- Bloqueos
blocks (
  blocker_id uuid not null references auth.users(id) on delete cascade,
  blocked_id uuid not null references auth.users(id) on delete cascade,
  created_at timestamptz not null default now(),
  primary key (blocker_id, blocked_id),
  check (blocker_id <> blocked_id)
)

-- Presencia (1 fila por usuario)
presence (
  user_id      uuid primary key references auth.users(id) on delete cascade,
  last_seen_at timestamptz not null,
  online       boolean not null default false
)
```

Las solicitudes respondidas o canceladas se pueden purgar tras 30 días.

### 10.2 Acceso: solo por funciones RPC

El cliente **no lee ni escribe estas tablas directamente**. Todo pasa por funciones `SECURITY DEFINER` con `search_path` fijo, que usan `auth.uid()` y validan cada regla de la §9.2:

| RPC | Qué hace |
|---|---|
| `find_user(username)` | Coincidencia exacta. Devuelve `id` + `username` o nada. No revela bloqueo ni privacidad. Con límite de frecuencia. |
| `send_friend_request(target_id)` | Comprueba bloqueos en ambos sentidos, `allow_requests`, duplicados, límites; aceptación cruzada automática. Respuesta de error genérica. |
| `respond_friend_request(request_id, accept)` | Solo el receptor; crea la amistad si acepta. |
| `cancel_friend_request(request_id)` | Solo el emisor. |
| `remove_friend(friend_id)` | Borra la fila de la pareja. |
| `block_user(target_id)` / `unblock_user(target_id)` | Bloqueo con limpieza de amistad y solicitudes. |
| `list_friends()` | Amigos con `username`, `online` y `last_seen` **ya filtrados** por la privacidad de cada amigo y redondeados. |
| `list_requests()` | Pendientes entrantes y salientes. |
| `list_blocked()` | Solo los que yo bloqueé. |
| `heartbeat()` / `go_offline()` | Actualiza solo la fila del propio usuario. |
| `get_social_settings()` / `update_social_settings(...)` | Solo los propios. |

### 10.3 RLS conceptual

- **RLS activada en todas las tablas nuevas.**
- `social_settings`, `presence`: `SELECT`/`UPDATE` solo de la fila propia (`user_id = auth.uid()`); sin `INSERT`/`DELETE` directos (los hacen las RPC).
- `friend_requests`: `SELECT` si `auth.uid()` es emisor o receptor; sin escritura directa.
- `friendships`: `SELECT` si `auth.uid()` es `user_a` o `user_b`; sin escritura directa.
- `blocks`: `SELECT` solo si `auth.uid() = blocker_id` (**el bloqueado nunca puede saber que lo está**); sin escritura directa.
- Ninguna política para el rol `anon`: todo exige sesión.
- `presence` de otros usuarios **solo** a través de `list_friends()`, que aplica la privacidad.
- Pruebas de RLS obligatorias antes de activar la función (usuario A no ve nada de B si no son amigos; bloqueado no ve nada; etc.).

---

## 11. Datos que no se guardan ni se exponen

**Nunca se guardan (ni en local ni en servidor):**

- Contraseñas de Microsoft (ni siquiera pasan por el launcher).
- Contraseñas de TecniStudio (se envían una vez a Supabase Auth por HTTPS y se descartan).
- Tokens de Microsoft/Xbox/Minecraft en servidores de TecniStudio.
- La `service_role` de Supabase o cualquier credencial de administración en el cliente o en el repositorio.

**Nunca se exponen a otros usuarios:**

- Correo electrónico, IP, sistema operativo, hardware, ruta de carpetas o nombre de usuario del equipo.
- Servidor o mundo en el que se juega, instancias, mods o tiempo de juego.
- Nombre offline o cuenta premium vinculada (Amigos solo conoce la identidad TecniStudio).
- Hora exacta de conexión (solo valor redondeado y en tramos).
- Quién te ha bloqueado, o si alguien tiene desactivadas las solicitudes.
- Listados de usuarios o búsquedas parciales.

**No se envían al backend:** logs del juego o del launcher, lista de mods, capturas, archivos de mundos. La analítica sigue siendo un sistema aparte, voluntario y con consentimiento propio.

---

## 12. Fases de migración

Cada fase termina en algo probado y no rompe el launcher WPF, que sigue en producción hasta el lanzamiento de Next (entonces se retira).

| Fase | Contenido | Criterios de aceptación | Riesgos principales |
|---|---|---|---|
| **0. Diseño** (esta) | Este documento. | D1–D3 aprobadas (§14) ✅ | — |
| **1. Pruebas técnicas** | Esqueleto Tauri 2 + Svelte en los tres sistemas; `keyring` en los tres; lectura de datos WPF reales (copia); lanzar Minecraft vanilla offline desde Rust en los tres. | Binario arranca en Win/Ubuntu/macOS; secreto guardado y leído en cada sistema; vanilla offline jugable; informe de lo que falla en WebKitGTK. | WebKitGTK; firma en macOS; *natives* en Apple Silicon. |
| **2. Núcleo y datos del WPF** | `kero-core`, `kero-storage`, `kero-legacy` (lectura y escritura), `kero-secrets`. | Ida y vuelta byte a byte de `perfiles.json`/`config.json` con *fixtures*; campos desconocidos conservados; UUID offline idéntico al WPF. ~~Importación~~ eliminada (D3 revisada). | Archivos de usuarios corruptos o con formatos antiguos. |
| **3. Lanzamiento y loaders** | `kero-minecraft`: vanilla, Fabric, Quilt, Forge, NeoForge; runtime Java; consola. | Matriz de §8.3 (filas de loaders) verde en tres sistemas, versiones moderna y antigua. | **Forge/NeoForge:** hay que ejecutar sus *processors* del instalador; es lo más costoso de portar. Versiones antiguas sin *natives* ARM64 en macOS. |
| **4. Contenido** | `kero-content`: Modrinth, CurseForge, modpacks, mods bloqueados, actualizar mods, compartir, KeroClient. | Instalar los mismos modpacks que el WPF y obtener las mismas carpetas; códigos compatibles en ambos sentidos con el WPF. | Clave de CurseForge en el cliente (ver abajo). Cambios de API de terceros. |
| **5. Cuenta TecniStudio** | Login, refresh con rotación, logout, skins, authlib-injector. | Sesión propia de Next sin afectar a la del WPF; skin visible en el juego en los tres sistemas. | Rotación de tokens; disponibilidad de Secret Service en Linux. |
| **6. Interfaz con paridad** | Pantallas equivalentes al WPF, idiomas, accesibilidad básica, ajustes. | Lista de funciones del README cubierta; tres idiomas completos. | Alcance de la interfaz (es la parte más grande). |
| **7. Distribución y actualizador** | Instaladores (Windows NSIS/MSI, Linux AppImage + `.deb`, macOS `.dmg` firmado y notarizado); actualizador firmado. | Actualización firmada aplicada en los tres; firma mala rechazada. | Certificados de firma (coste y custodia). SmartScreen en Windows. |
| **8. Microsoft premium (Windows)** | `kero-auth-msa` con la aplicación Azure aprobada. | Login, login silencioso, cierre de sesión; licencia comprobada; sin contraseñas en el launcher. | **Aprobación de Microsoft** (plazo fuera de nuestro control). |
| **9. Amigos v1** | Migraciones de Supabase (en fase propia y revisada), RPC, RLS, pantalla de amigos. | Pruebas de RLS verdes; matriz de §8.3 (fila Amigos) verde; revisión de privacidad. | Abuso (spam de solicitudes); enumeración de usuarios. |
| **10. Lanzamiento y retirada del WPF** | Next sustituye al WPF sobre los mismos datos; el WPF deja de usarse (sin convivencia ni asistente de importación). | Sin pérdida de datos en las pruebas sobre copias; paridad confirmada; copia de seguridad de `Data/` antes del primer arranque [Por decidir]. | Usuarios que vuelvan a abrir un WPF antiguo sobre los mismos datos. |

Las fases 3, 4 y 5 pueden avanzar en paralelo cuando la 2 esté cerrada. Amigos (9) solo depende de la 5 y de la 6.

**Riesgos transversales:**

- **No hay equivalente maduro de CmlLib en Rust** [Por verificar en Fase 1]: lo previsible es implementar el lanzamiento con el formato oficial de Mojang. Es trabajo conocido, pero largo.
- **Clave de API de CurseForge:** hoy se siembra en un archivo cifrado, pero cualquier clave distribuida en un cliente se puede extraer. Opciones futuras: mantenerla así (riesgo aceptado), o un proxy propio. **No se decide ni se despliega nada en esta fase.**
- **Sin convivencia (D3 revisada):** el WPF se retira al lanzar. Riesgo restante: alguien abre un WPF antiguo sobre los datos ya usados por Next. Como el formato no cambia, el WPF los sigue leyendo; no se protege más allá de eso.
- **Premium al retirar el WPF (D2 revisada, 2026-12-07):** el inicio premium lo hace **Next, solo en Windows**; en Linux y macOS no hay premium por ahora. Como el WPF se retira al lanzar, el lanzamiento depende de tener la aplicación de Azure aprobada (fase 8 antes de la 10). [Por verificar: plazo de Microsoft]
- **`MainWindow.xaml.cs` mezcla interfaz y lógica:** portar exige leer bien cada flujo; no hay pruebas que sirvan de red.

---

## 13. No hacer todavía

Fuera de alcance hasta nueva decisión explícita:

- **Chat** entre amigos (ni texto, ni voz).
- **Invitaciones a mundos** o a partidas.
- **Relay propio**, NAT traversal, **apertura de puertos** o túneles.
- **Servidores persistentes**, alojamiento o venta de servidores de Minecraft.
- **Pagos**, suscripciones, tienda o monedas.
- El **mod especializado** para partidas dentro de Minecraft: solo se documenta como fase futura; ningún diseño ni código ahora.
- Inicio premium en **Linux y macOS** (pendiente de su propia prueba técnica).
- Cualquier cambio en **Supabase, Vercel, secretos, cuentas o producción** dentro de esta fase.
- Reescribir o “limpiar” el launcher WPF.

**Fase futura (solo registro):** partidas entre amigos mediante un mod propio dentro de Minecraft. Requerirá su propio documento de diseño (red, seguridad, moderación, costes) antes de empezar.

---

## 14. Decisiones aprobadas

Las tres decisiones se aprobaron el 2026-12-04 tal como se recomendaban. D3 se revisó el 2026-12-06 y D2 el 2026-12-07.

| # | Decisión | Aprobado | Alternativa descartada |
|---|---|---|---|
| **D1** | **Framework de interfaz** | Tauri 2 + **Svelte 5 + TypeScript**. | Tauri 2 + React + TypeScript. |
| **D2** (revisada 2026-12-07) | **Inicio premium en Next** | Registrar una **aplicación Azure propia de TecniStudio** y solicitar acceso a la API de Minecraft. **Premium solo en Windows** y hecho por Next; **Linux y macOS sin premium** por ahora. Como el WPF se retira al lanzar (D3), Next no se lanza hasta tener premium en Windows. | ~~El premium sigue en el WPF mientras tanto (convivencia)~~: sustituida al retirar el WPF. |
| **D3** (revisada 2026-12-06) | **Datos del WPF** | **Uso en el sitio de los datos del WPF**: `perfiles.json` y `config.json` (mismo formato y clave `Nombre`), `Global/` como raíz de Minecraft, instancias en `Instances\<Nombre>\`. **WPF retirado al lanzar**; sin convivencia. **Sin reutilizar sesiones** (nuevo inicio de sesión). | ~~Nueva carpeta `KeroLauncher` e importación~~ (aprobada el 2026-12-04 y sustituida: suponía copiar datos y mantener dos fuentes). |

Decisión menor, sin bloquear: ubicar el código de Next en una carpeta `next/` de este repositorio (recomendado, para compartir historial y documentos) o en un repositorio nuevo.

---

## 15. Primer cambio de código recomendado

**Crear el crate `kero-legacy` (con un `kero-core` mínimo) en un workspace Cargo nuevo, sin interfaz.**

Contenido:

1. `next/Cargo.toml` (workspace) con `crates/kero-core` y `crates/kero-legacy`.
2. `kero-core`: tipos `Profile`, `Settings`, `Loader`, `OfflineIdentity` (con la función de UUID offline).
3. `kero-legacy`: lee `Data/perfiles.json` y `Data/config.json`. ~~Vista previa de importación~~: tras la revisión de D3 pasa a leer **y escribir** el formato del WPF (§5).
4. Pruebas con *fixtures* anonimizados: archivo normal, vacío, corrupto, con campos ausentes, con `RutaCarpeta` inexistente, con iconos desconocidos, y vectores de UUID offline calculados con el launcher WPF actual.
5. Una prueba que verifique que la carpeta de origen no cambia (huella de archivos antes y después).

Por qué este primero:

- Ataca el **riesgo más grave** (perder perfiles o identidades) antes que nada visual.
- Es **puro y fácil de probar** en Windows, Linux y macOS sin dependencias del sistema.
- **No toca** el launcher actual, Supabase ni ningún secreto.
- Deja fijado el modelo `Profile` con ID estable, que todo lo demás necesita.

Criterio de aceptación: `cargo test` verde en los tres sistemas y cero escrituras sobre la carpeta de origen.
