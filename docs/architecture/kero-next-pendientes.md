# KeroLauncher Next — lo que queda pendiente

Lista viva de lo que se dejó fuera a propósito o falta comprobar. Se actualiza en cada paso.

## Jugar

Next abre siempre la carpeta del launcher (`ApplicationData` de .NET, como el WPF): Windows
`%APPDATA%\.TecniLauncher`; Linux y macOS `$XDG_CONFIG_HOME/.TecniLauncher` o
`~/.config/.TecniLauncher`. Si no existe, se crea. Ya no hay botones para elegir otra carpeta
(una elegida antes se ignora). Sin probar en Linux ni macOS.

Hecho: versiones antiguas (natives en jar y `minecraftArguments`) y Forge antiguo (se lee
`install_profile.json` del instalador, sin ejecutarlo). Probado de verdad: Forge 1.8.9
(11.15.1.2318) se instala y abre la ventana.

- Versiones muy viejas (≤ 1.7.2) usan recursos «legacy/virtual»: no se preparan aún.
- Forge entre 1.13 y 1.20 no está probado de verdad (usa el instalador moderno).
- KeroPvP 1.8.9 desde la app: sin probar (usa el mismo camino).
- Forge y NeoForge bajan su instalador de sus propios servidores. No está probado fuera de
  Windows.
- No se probó jugar en Linux ni en macOS.

## Cuentas

- **Microsoft solo en Windows.** El código de dispositivo funcionaría en Linux y Mac, pero falta
  probarlo y activarlo (`MICROSOFT_AVAILABLE` en `src-tauri/src/accounts.rs`).
- TecniStudio necesita compilar con `KERO_SUPABASE_ANON_KEY`. Sin ella, la opción sale desactivada.
- No se probó el llavero del sistema (keyring) en Linux ni en macOS.

## KeroClient

- KeroPvP 1.8.9: ya debería funcionar (Forge antiguo hecho). Falta probarlo en la app.
- Las partidas de KeroClient no guardan tiempo de juego ni «último jugado» (igual que el WPF).
- La lista se cachea solo mientras la app está abierta. El WPF la refresca cada 10 min.

## Complementos

Hecho: Modrinth y CurseForge (buscar, instalar con dependencias y hash; Instalados reconoce por
sha1 en Modrinth y por huella murmur2 en CurseForge; activar, desactivar y borrar). Como el WPF:
busca en los dos a la vez y une el mismo mod en una tarjeta con sus logos; instala desde la fuente
preferida; «⋯» deja elegir sitio y versión. Probado por el usuario con la API real.

- CurseForge y TecniStudio necesitan compilar con sus claves: `apps/desktop/scripts/build.ps1`
  las pide y compila.
- Mods de CurseForge con descarga bloqueada: ahora se buscan en Modrinth por sha1 y se bajan de
  allí (como el WPF). Si no están, se avisa. Sin probar con un mod bloqueado real.
- Hechos sin probar en la app: «Buscar actualizaciones» en Instalados (Modrinth por sha1,
  CurseForge por huella, máx. 60; borra el archivo viejo si el nuevo bajó), filtro por categoría
  (con categoría solo busca en Modrinth: CurseForge usa otros ids) e insignia «Recomendado»
  (sodium, iris, lithium).
- Pestaña «TecniStudio» (solo mods, necesita CurseForge): lista fija en `src/lib/addons.ts`
  (`TECNISTUDIO_MODS`, hoy SenseLock 1850273). Sin probar en la app. Solo sale si el mod vale
  para la versión y el loader del perfil (SenseLock: 26.3 Fabric).

## Modpacks

Hecho: buscar en Modrinth y CurseForge, elegir versión, instalar en segundo plano (con hash de
cada archivo, cosa que el WPF no hace) y crear el perfil. Si falla o se cancela, no queda nada.

- **Sin probar con modpacks reales** (solo paquetes falsos en pruebas).
- Archivos de `.mrpack` alojados fuera de `cdn.modrinth.com` (GitHub, GitLab): Next no sigue
  redirecciones, así que salen en la lista «bájalo a mano».
- CurseForge con descarga bloqueada: solo se listan con su página. El WPF los busca en Modrinth
  por hash y abre una ventana de descargas manuales.
- No se muestra la descripción completa del modpack (Markdown/HTML) ni su galería.
- Actualizar un modpack ya instalado a otra versión.
- Modpacks con Forge antiguo o versiones viejas: mismos límites que Jugar.

## Ajustes

Hecho: resolución, pantalla completa, mostrar snapshots, fuente preferida y «última versión
aunque sea beta». Se guardan en `Data/config.json` con las claves del WPF. También: ocultar o
minimizar el launcher al jugar (en las preferencias de Next) y limpiar caché.

- **Idioma**: hecho es/en/pt en la interfaz (`src/lib/i18n.ts`, diccionarios en `src/lib/lang/`,
  clave `IdiomaActual`). Sin probar en la app real. Faltan: los mensajes de error que llegan de
  Rust siguen en español, y algunas frases partidas (texto + ruta en negrita) se traducen por trozos.
- Hechos sin probar en la app real: Discord RPC (`kero-discord`), consola de depuración,
  estadísticas voluntarias (`kero-analytics`, con su propia identidad, distinta de la del WPF) y
  Personalización (visor 3D de TecniStudio).
- «Ocultar el launcher» del WPF no se guardaba. En Next sí se guarda, pero en las preferencias
  de Next, no en `config.json`.
- «Última versión aunque sea beta» solo se aplica al mod elegido. Sus dependencias siguen
  usando la última versión estable.
- Limpiar caché no borra `Update.zip` ni la carpeta temporal del WPF. No se muestra una
  ventana de confirmación con el detalle: se pide un segundo clic.
- RAM predeterminada (preferencias de Next, 4 GB si no se elige): se usa al crear perfiles,
  importar con código e instalar modpacks. Sin probar en la app.
- Sin probar en la app real: ocultar o minimizar al jugar, y la resolución en versiones viejas.

## Diseño

Hecho: estilo del WPF en la barra lateral (orden y color por sección), Ajustes, Complementos,
Modpacks y KeroClient (interruptores, etiquetas con punto, segmentados, tarjetas). Jugar mantiene
su estructura a propósito.

- La ventana usa la barra de título de Windows; el WPF tiene una propia (sin marco).
- Enlaces de Discord y GitHub en el pie de la barra lateral: hechos, sin probar.

## Actualizaciones de Next

Hecho, sin probar de verdad: al abrir, Next lee
`TecniLauncher-Data/LauncherUpdate/next.json` (archivo nuevo, solo de Next; el WPF sigue con
`versionV2.json`). Si hay versión mayor que la de `src-tauri/Cargo.toml`, sale un botón verde
junto a Discord y GitHub; abre una ventana con las notas. «Actualizar ahora» baja el instalador
(solo hosts de GitHub), comprueba sha256 y firma ECDSA P-256 con la clave del WPF, lo abre y
cierra Next. Si `EsCritica` es true, la ventana se abre sola. Ejemplo:
`apps/desktop/scripts/next.json.example`.

- Para publicar: subir la versión en `src-tauri/Cargo.toml`, `tauri.conf.json` y `package.json`,
  compilar con `build.ps1 -Release`, firmar el `-setup.exe` como se firma el zip del WPF y subir
  `next.json`.
- El instalador se abre normal (con su ventana), no en silencio.

## Bienvenida y estadísticas

Hecho, sin probar en la app: al abrir sale la bienvenida (una vez por `WELCOME_VERSION` en
`stats.rs`) y después, si las estadísticas están apagadas y nunca se preguntó, la ventana de
consentimiento. Se recuerda en `onboarding.json` de la carpeta de configuración de Next.

## Interfaz quitada por ahora

- Jugar ya tiene, como Perfiles del WPF: Borrar (doble clic; borra la carpeta solo si está en
  `Instances`), Mods (abre Complementos con ese perfil), Compartir (código de 6 dígitos en el
  Supabase de TecniStudio, mismo formato que el WPF) y «Usar código». **Sin probar en la app ni
  con el servidor real.** Necesitan compilar con `KERO_SUPABASE_ANON_KEY`. Importar no muestra
  progreso por archivo (solo «bajando…») y no se puede cancelar.
- Secciones sin hacer: Amigos y el resto de páginas del WPF.

## Documentación

- `play-vanilla.md` y los README aún dicen «solo Vanilla» y «sin cuentas». Falta actualizarlos
  con loaders, cuentas y KeroClient.

## Limpieza que debe hacer el usuario

- Crates viejos sin uso: `next/crates/kero-import` y `next/crates/kero-wizard`.
- Carpetas de prueba: `Z:\kero-real-test` (grande, con loaders), `Z:\kero-legacy-test` (Forge
  1.8.9) y `Z:\kero-next-cuenta-test`
  (si existe).
- La ruta de prueba guardada en
  `%APPDATA%\online.tecnistudio.kerolauncher.next\preferences.json`.
- Entradas del llavero del sistema (servicio `online.tecnistudio.kerolauncher.next`) y
  `accounts.json` en la carpeta de configuración de la app. Se borran al cerrar sesión.

## Git

- Nada en commit ni en push. Se hará solo con permiso explícito.

## Fuera por ahora

- Noticias del WPF: el usuario aún no sabe dónde ponerlas.

## Amigos v1 (2026-12-09)

- Hecho en Next: sección **Amigos** (buscar por nombre exacto, solicitudes, lista con en línea / última vez, eliminar, bloquear, privacidad) y latido cada 60 s con la cuenta activa.
- Identidad: cuenta TecniStudio (token de Supabase) o cuenta **Microsoft** (token de Minecraft; la función `social` le pregunta a Mojang el UUID real; nunca se confía en un UUID del cliente).
- Servidor **aplicado en Supabase (2026-12-09)** y probado con jugadores falsos en una transacción revertida:
  - `next/supabase/migrations/20261209000000_amigos_v1.sql`: solo tablas `social_*` y funciones `amigos_*` nuevas; RLS sin políticas y funciones solo para `service_role`.
  - `next/supabase/functions/social/index.ts`: Edge Function `social`, desplegar con `verify_jwt = false` (hace su propia autenticación).
- Sin verificar: la app real con dos cuentas reales (Microsoft y TecniStudio).

## Chat v1 (2026-12-09)

- Solo texto, solo entre amigos, máx. 500 caracteres, 20 mensajes por minuto. Se borran a los 30 días (limpieza en cada envío).
- Bloquear corta el chat. Reportar guarda una copia de los últimos 30 mensajes del reportado (`social_reports`); hay que revisarlos a mano en Supabase.
- Next muestra los mensajes como texto plano (sin `{@html}`), refresca cada 4 s con el chat abierto y avisa de no leídos.
- Aplicado en Supabase (`next/supabase/migrations/20261209010000_chat_v1.sql`, función `social` v2) y probado con jugadores falsos en una transacción revertida.
- Sin verificar: chat real entre dos cuentas en la app. Pendiente: actualizar la política de la web con el chat y los reportes.

## Mundos con amigos P2P y avisos (2026-12-11)

Detalle en `kero-next-mundos-p2p.md`. Hecho en local, sin publicar.

- **Pendiente: probar con 2 PCs** (misma red, casas distintas, CGNAT, Minecraft real en varias
  versiones y loaders, Mac/Linux). Hasta entonces es «Beta».
- **Pendiente: mod «Kero Companion»** (Fabric/NeoForge, primero en KeroClient): avisos dentro de
  Minecraft y una pantalla «Invitar amigos» en el menú de pausa que abre el LAN y manda la
  invitación por Next (127.0.0.1). Vanilla puro no carga mods: en perfiles Vanilla se sigue
  usando el botón 🌍 de Amigos. El overlay tipo Discord queda descartado.
- Hecho: botón **🌍 Invitar al mundo** junto a cada amigo, solo con un mundo abierto (Next lee
  «Starting integrated minecraft server» del registro). Sin LAN, el botón explica cómo abrirlo.
- Pendiente: ver un aviso de invitación/mensaje real (requiere que un amigo escriba).
- Pendiente: menos llamadas al servidor (que `heartbeat` devuelva los no leídos, o Realtime).
  Requiere desplegar en Supabase.
- Pendiente: política de la web: las invitaciones llevan las IP del anfitrión.

## Limpieza y botón Cerrar (2026-12-11)

- Botón **CERRAR** en Jugar y KeroClient con Minecraft abierto (2 clics: «¿CERRAR?»). Cierra el
  proceso a la fuerza: se pierde lo no guardado. Probado con un juego falso; **sin probar con
  Minecraft real**. Si «Ocultar al jugar» está activo, hay que abrir Next desde la bandeja.
- Alertas cortas abajo a la derecha (guardado, perfil creado, invitación enviada, errores).
- Mensajes largos acortados. Los textos de privacidad y estadísticas se dejan completos.
- Release: `lto`, `codegen-units = 1` y `strip` (instalador más pequeño; el CI tarda más).
- Prueba real (2026-12-11, Minecraft 26.3 Fabric): el túnel conecta y el invitado llega al
  servidor LAN del anfitrión (`Connecting to 127.0.0.1, 58189`). Falla el login: anfitrión con
  cuenta Microsoft e invitado con cuenta TecniStudio → «Invalid session». El LAN de Minecraft
  siempre comprueba la cuenta con Mojang. Hace falta la misma clase de cuenta en los dos.
- 0.1.2: la invitación lleva la cuenta del anfitrión (6.º campo: `microsoft`/`tecnistudio`/
  `offline`). Al unirse, si tu cuenta es de otra clase, Next avisa antes de abrir Minecraft.
  Next 0.1.2 acepta invitaciones de 0.1.1; Next 0.1.1 **no** acepta las de 0.1.2 (los dos deben
  actualizar). Sin probar: dos cuentas TecniStudio juntas, y anfitrión offline.

## Relay de respaldo (0.1.3, 2026-12-11)

- Mundos con amigos usa los **relays públicos de n0** si no hay conexión directa: ya no hace falta
  UPnP ni tocar el router. Probado: túnel completo solo por el relay real (`use1-1`) con la prueba
  `por_el_relay_de_n0` (`cargo test -- --ignored por_el_relay`).
- Arreglado: el chat no reconocía las invitaciones de 0.1.2 (con cuenta) y las mostraba como texto.
- Pendiente: probar con un amigo en otra red (CGNAT/datos móviles); actualizar la política de
  privacidad de la web (n0 ve las IP cuando se usa el relay); relay propio para producción.
