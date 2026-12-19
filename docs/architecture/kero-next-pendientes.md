# KeroLauncher Next — lo que queda pendiente

Lista viva de lo que se dejó fuera a propósito o falta comprobar. Se actualiza en cada paso.

## Modpacks: ficha completa y cambiar de versión (2026-12-18, rama `kero-next/modpacks-mejoras`)

- **Ficha completa, como en la página** (lo pidió el usuario: en el WPF se veía la descripción
  entera y en Next solo el resumen): descripción larga con títulos, negritas, cursivas, código,
  listas, citas, imágenes y enlaces, y la galería (clic: en grande). Modrinth (Markdown) y
  CurseForge (HTML) se pasan en Rust a bloques con formato (`kero-modpacks/src/details.rs`); la
  ventana no dibuja HTML. Los scripts, estilos y marcos se quitan. Los enlaces van por número y los
  abre Rust en el navegador (solo `http`/`https`). La CSP de imágenes pasa a `'self' https:` para
  ver las imágenes de la descripción (están en imgur, GitHub…); las imágenes no ejecutan código.
- **Cambiar de versión un modpack instalado** («Tus modpacks» arriba de la búsqueda, o «Lo tienes en…»
  dentro de la ficha). El perfil guarda su origen en `.kero-modpack.json` (modpack, versión y archivos
  con sha1). Se baja todo antes de tocar nada; lo que ya está con el mismo sha1 se copia en vez de
  bajarse. Se conservan `saves/`, `options.txt`, `servers.dat`, los mods añadidos y los desactivados;
  un archivo del modpack que el usuario cambió no se borra. La configuración del modpack sí se
  reemplaza. Si algo falla, todo vuelve a como estaba. No se puede jugar, borrar ni renombrar el
  perfil mientras cambia. Pide dos clics. Código: `kero-modpacks/src/update.rs`.
- Probado con pruebas automáticas (Modrinth, ida y vuelta entre versiones, fallo a medias). **Falta**:
  probarlo en la app con un modpack real de cada sitio, y Linux y macOS.
- Los perfiles de modpack creados antes de esta versión no guardan su origen: no se pueden cambiar de
  versión (hay que instalarlos de nuevo).
- Sigue pendiente lo que no convence de la **descarga** de modpacks (falta que el usuario diga qué).

## Después de la 0.1.5 (2026-12-18)

- **Amigos gasta menos Supabase** (hoy ~225 llamadas al día a `social`). Con la ventana oculta o
  minimizada (por ejemplo jugando) no se leen ni el chat ni la lista; al volver se ponen al día.
  Lista cada 2 min (antes 1), latido cada 90 s con amigos en línea (antes 60), chat entre 5 y 30 s
  (antes 4 y 20). Los avisos de mensajes piden solo los nuevos y reutilizan los nombres de la lista
  en vez de volver a pedirla. Sin cambios en el servidor. Probado con pruebas automáticas; falta
  mirarlo en la app con dos cuentas.
- **Forge 1.13 a 1.20 probado de verdad** (instala y abre la ventana, carpeta temporal): 1.13.2,
  1.14.4, 1.15.2, 1.16.5, 1.17.1, 1.18.2, 1.19.2, 1.19.4, 1.20.1, 1.20.4 y 1.20.6. Dos arreglos:
  - 1.13.2 fallaba con «Processor failed, invalid outputs»: su instalador no funciona con el Java 8
    de Mojang. Ahora Next baja `java-runtime-alpha` (Java 16) solo para el instalador.
  - Un instalador que fallaba a medias dejaba la versión escrita y el juego no arrancaba nunca
    («Missing minecraft resource»). Ahora se borra al fallar, y un Forge 1.13+ sin su jar `-client`
    se vuelve a instalar.
  - Sin probar: NeoForge, y Forge en Linux y macOS.
- **Modpacks con archivos bloqueados en CurseForge** (como el WPF): lo que no se pudo bajar queda en
  `<perfil>/.kero-pendientes.json` con su sha1. En Modpacks al terminar y en Jugar (perfil
  seleccionado) sale la lista con «Abrir página» (solo `https://www.curseforge.com/…`), «Abrir todas
  las páginas», «Listo, ya los bajé» (busca en la carpeta Descargas del sistema; en Windows, Linux y
  macOS) y «Están en otra carpeta…». Solo se copia un archivo cuyo sha1 coincide, aunque el
  navegador lo haya renombrado. No se toca la carpeta de Descargas.
  Probado: RLCraft real (177 mods, 2 bloqueados: SRParasites y RTG) con su lista y sus páginas;
  copiar por hash con pruebas automáticas. **Falta**: bajar un archivo bloqueado de verdad con el
  navegador y pulsar «Listo» (lo tiene que hacer el usuario), y probarlo en Linux y macOS.

## Revisión general (2026-12-13, en la 0.1.5)

Meta: launcher listo antes de la segunda semana de enero de 2027.

Arreglado, con pruebas automáticas salvo donde se dice:

- **Cerrar Next mientras bajaba Minecraft o guardaba dejaba el bloqueo puesto y ya no se podía jugar**
  (o guardar perfiles) hasta borrar un archivo a mano. Ahora el bloqueo es del sistema y se suelta
  solo; también desbloquea a quien ya se quedó así con la 0.1.4. Probado de verdad: proceso muerto
  a media descarga y partida después. La parte de Linux y macOS (`flock`) solo la compila el CI.
- Borrar o renombrar un perfil con su Minecraft abierto o descargando: se rechaza.
- Borrar un perfil no borra la carpeta si otro perfil la usa, y avisa si no se pudo borrar.
- Un corte de red pasajero ya no tumba la instalación: 3 intentos por archivo.
- «Actualizar» Next no cierra el launcher a media partida o descarga. En Linux y macOS abría el
  `.exe` de Windows: ahora abre la página de la versión (sin probar en esos sistemas).
- Renovar el token no deshace un cambio de cuenta ni un cierre de sesión hechos mientras tanto.
- Actualizar mods: nunca deja el viejo y el nuevo a la vez, ni baja de una beta a una estable vieja.
- Snapshots y betas antiguas: Ajustes dejaba elegirlas, pero no se instalaban. Probado con Minecraft
  real: 26.4.1-rc-1, b1.7.3 y 1.21.11 con Fabric, en perfiles nuevos.
- **KeroPvP 1.8.9 no abría** («Forge 11.15.1.2318 no existe»): muchas versiones de Forge de 1.7 a 1.12
  se publican con un sufijo (`11.15.1.2318-1.8.9`) que la lista de KeroClient y los modpacks no ponen.
  Next lo busca en la lista oficial de Forge. Probado con el paquete real: 9 mods y menú principal.
- Mojang repite bibliotecas en algunas versiones (16 en 1.15.2) y dos descargas del mismo archivo
  chocaban: la primera instalación podía fallar al azar. Ahora cada archivo se baja una vez.
- Abiertos de verdad los 8 clientes de KeroClient y Forge 1.7.10, 1.12.2, 1.16.5 y 1.20.1 (solo hasta
  el arranque: sin entrar a un mundo ni a un servidor).
- Un fallo interno ya no deja el botón en «Preparando» para siempre.
- Amigos: pulsar la sección actualiza lista, mundo, avisos y chat (como mucho cada 8 s: el servidor
  admite 10 cargas por minuto). «Invitado» pasa a «Volver a invitar» a los 10 s, también dentro del
  chat. Quien ya está dentro sale como «En tu mundo», y quien no puede entrar por su cuenta, sin
  botón. Visto con datos falsos en un navegador; falta con un amigo de verdad.
- Expulsar de un mundo no servía: se podía volver a entrar con la misma invitación. Ahora cambia el
  secreto y las invitaciones ya enviadas caducan. Quien está dentro sigue, pero si sale necesita otra.
- Mundo LAN: se detecta en 1.12 y anteriores con el juego en cualquier idioma («Started on»), con
  clientes de KeroClient, y una partida nueva ya no hereda el mundo de la anterior.
- La X avisa antes de cerrar si Minecraft está abierto o hay una descarga en marcha
  (`src-tauri/src/close.rs`).

Falta para enero:

- Invitar desde un cliente de KeroClient: ya se detecta el mundo, falta probarlo en el juego. El
  invitado todavía no puede elegir su KeroClient al unirse, solo un perfil de la misma versión.
- Mundos con un amigo en otra red. Actualización real con `next.json` y firma. Linux y macOS.
- Mejoras de Modpacks (pendiente de lo que diga el usuario).

## Opciones predeterminadas de Minecraft (2026-12-13, en la 0.1.5)

Hecho: pestaña **«Minecraft»** en Ajustes. Vídeo, sonido, idioma, ratón y teclas con los que empieza
cada perfil nuevo de la 1.21 en adelante: creado a mano, con código o de un modpack sin opciones
propias. «Traer de un perfil» las copia de uno ya configurado (solo lee).

- Se guardan en las preferencias de Next (`gameOptions`), solo las que se cambian. Al crear el perfil
  se escribe un `options.txt` corto en formato 1.21 (`version:3953`) y Minecraft lo completa y lo
  convierte. Nunca se pisa uno que ya existe. Código: `kero-play/src/game_options.rs`.
- Probado con Minecraft real en Windows: 1.21.11 y 26.4 respetan las 21 opciones de la prueba. La 1.21
  abre sin errores, pero no reescribe el archivo, así que falta verlo dentro del juego.
- Sin probar: la pestaña en la app de verdad (solo con datos falsos en un navegador), y Linux y macOS.
- En Linux y macOS las teclas se muestran con las letras del teclado americano (se guardan bien).
- No entra: pantalla completa (ya está en Launcher), paquetes de recursos, último servidor, gráficos,
  KeroClient y opciones de mods (Sodium, shaders).
- Después: botón **«Aplicar mis opciones»** para perfiles que ya existen o modpacks, con copia previa.
- Teclas traídas de un perfil anterior a la 1.13: se ignoran (usaba números).

## Arreglos después de la 0.1.4 (2026-12-13, en la 0.1.5)

- **Launcher oculto**: icono junto al reloj mientras está oculto, e instancia única (abrir Next otra
  vez muestra la ventana). Probado por el usuario en Windows, icono incluido. Falta Linux y macOS.
  En Linux sin libappindicator no hay icono.
- **Modpacks**: los archivos bloqueados de CurseForge se buscan en Modrinth por sha1, y se baja de
  GitHub y GitLab (redirecciones solo hacia servidores permitidos). **La descarga de modpacks sigue
  pendiente**: al usuario aún no le convence. Ver «Modpacks».
- **Código de perfil**: progreso por archivo y cancelar. Al cancelar se borra el perfil recién
  creado. Probado por el usuario, también cancelar.
- **Minecraft ≤ 1.7.2**: recursos por nombre. Probado por el usuario en Windows.
- **Errores de Rust** en inglés y portugués (`src/lib/lang/core.ts`, `tCore`). Una prueba falla si se
  añade un mensaje sin traducir. Los textos del propio sistema («Acceso denegado») salen en el idioma
  del sistema. Falta verlo en la app y que un nativo revise las traducciones.
- La prueba `last_played_and_time_follow_only_confirmed_starts` (kero-play) falló 1 vez de 6 con el
  equipo cargado: mide segundos reales.

## 0.1.4 (2026-12-12)

- Si falla el pase de juego, Next no avisa: se nota al no poder entrar a un mundo TecniStudio.
- Falta probar: Microsoft en Linux y Mac, y entrar a un mundo más de 1 hora después de abrir el juego.

## Jugar

Next abre siempre la carpeta del launcher (`ApplicationData` de .NET, como el WPF): Windows
`%APPDATA%\.TecniLauncher`; Linux y macOS `$XDG_CONFIG_HOME/.TecniLauncher` o
`~/.config/.TecniLauncher`. Si no existe, se crea. Ya no hay botones para elegir otra carpeta
(una elegida antes se ignora). Sin probar en Linux ni macOS.

Hecho: versiones antiguas (natives en jar y `minecraftArguments`) y Forge antiguo (se lee
`install_profile.json` del instalador, sin ejecutarlo). Probado de verdad: Forge 1.8.9
(11.15.1.2318) se instala y abre la ventana.

- Forge entre 1.13 y 1.20: probado de verdad el 2026-12-18 en Windows (ver arriba).
- KeroPvP 1.8.9 desde la app: sin probar (usa el mismo camino).
- Forge y NeoForge bajan su instalador de sus propios servidores. No está probado fuera de
  Windows.
- No se probó jugar en Linux ni en macOS.

## Cuentas

- **Microsoft en los tres sistemas** (2026-12-12, cambia la decisión D2). Es el mismo código de
  dispositivo por navegador. Falta probarlo de verdad en Linux y macOS.
- En Linux la sesión va en Secret Service (GNOME Keyring, KWallet). Sin él, en keyutils: dura hasta
  reiniciar.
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

- **Pendiente: mejorar la descarga de modpacks.** El usuario la probó el 2026-12-13 y no le convence
  todavía. Falta que diga qué cambiar.
- Instalados de verdad (sin abrir el juego): Fabulously Optimized (Modrinth, 38 mods) y dos de
  CurseForge: 396246 (38 mods) y 542763 (135 mods, 1 a mano). Falta jugar con ellos.
- Lo que tampoco está en Modrinth se completa como en el WPF: abrir páginas y «Listo» (ver arriba).
- Descripción completa, galería y cambiar de versión: hechos (ver arriba, 2026-12-18).
- Modpacks con Forge antiguo o versiones viejas: mismos límites que Jugar.

## Ajustes

Hecho: resolución, pantalla completa, mostrar snapshots, fuente preferida y «última versión
aunque sea beta». Se guardan en `Data/config.json` con las claves del WPF. También: ocultar o
minimizar el launcher al jugar (en las preferencias de Next) y limpiar caché.

- **Idioma**: hecho es/en/pt en la interfaz (`src/lib/i18n.ts`, diccionarios en `src/lib/lang/`,
  clave `IdiomaActual`). Sin probar en la app real. Falta: algunas frases
  partidas (texto + ruta en negrita) se traducen por trozos.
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

**Desde la 0.2: plugin oficial de Tauri, canales Stable y Beta.** Ver
[kero-next-actualizaciones.md](kero-next-actualizaciones.md). Lo de abajo es el sistema de la 0.1
(`next.json`), que siguen usando las versiones viejas.

Hecho en la 0.1: al abrir, Next lee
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
  Supabase de TecniStudio, mismo formato que el WPF) y «Usar código» (probado por
  el usuario el 2026-12-13). Necesitan compilar con `KERO_SUPABASE_ANON_KEY`.

## Documentación

- Revisar `play-vanilla.md` y los README: faltan loaders, cuentas y KeroClient.

## Limpieza que debe hacer el usuario

- La ruta de prueba guardada en
  `%APPDATA%\online.tecnistudio.kerolauncher.next\preferences.json`.
- Entradas del llavero del sistema (servicio `online.tecnistudio.kerolauncher.next`) y
  `accounts.json` en la carpeta de configuración de la app. Se borran al cerrar sesión.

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
- Sin verificar: chat real entre dos cuentas en la app. La política de la web ya incluye el chat y los reportes (2026-12-12).

## Mundos con amigos P2P y avisos (2026-12-11)

Detalle en `kero-next-mundos-p2p.md`. Publicado en la 0.1.2 y la 0.1.3.

- **Pendiente: probar con 2 PCs** (misma red, casas distintas, CGNAT, Minecraft real en varias
  versiones y loaders, Mac/Linux). Hasta entonces es «Beta».
- **Pendiente: mod «Kero Companion»** (Fabric/NeoForge, primero en KeroClient): avisos dentro de
  Minecraft y una pantalla «Invitar amigos» en el menú de pausa que abre el LAN y manda la
  invitación por Next (127.0.0.1). Vanilla puro no carga mods: en perfiles Vanilla se sigue
  usando el botón 🌍 de Amigos. El overlay tipo Discord queda descartado.
- Hecho: botón **🌍 Invitar al mundo** junto a cada amigo, solo con un mundo abierto (Next lee
  «Starting integrated minecraft server» del registro). Sin LAN, el botón explica cómo abrirlo.
- Pendiente: ver un aviso de invitación/mensaje real (requiere que un amigo escriba).

## Limpieza y botón Cerrar (2026-12-11)

- Botón **CERRAR** en Jugar y KeroClient con Minecraft abierto (2 clics: «¿CERRAR?»). Cierra el
  proceso a la fuerza: se pierde lo no guardado. Probado con un juego falso; **sin probar con
  Minecraft real**.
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
- Pendiente: probar con un amigo en otra red (CGNAT/datos móviles); relay propio para producción.

## Menos llamadas al servidor (2026-12-12)

- **Bucle corregido**: en 0.1.1 a 0.1.3, con Amigos abierto, `load()` leía y cambiaba `data`
  dentro del `$effect` y pedía `overview` sin parar (unas 893.000 escrituras en 3 días con 3
  usuarios). Ahora va con `untrack`; `tests/pace.test.ts` lo vigila.
- Servidor (aplicado en producción: migración `amigos_menos_llamadas` y función `social` v3):
  máximo 10 `overview` por minuto y usuario, lo que también frena las versiones viejas; el latido
  devuelve los no leídos; la identidad TecniStudio solo escribe si cambia; «en línea» = 5 minutos.
- Next: un latido cada 60 s con amigos en línea y cada 150 s sin ellos; chat de 4 s a 20 s.
- CI: el test de `Global` contaba como descarga los enlaces de Java en Linux y Mac.

## Skins y capas de TecniStudio en el juego (2026-12-12)

- Next no cargaba authlib-injector: la skin y la capa se veían en Ajustes, no en Minecraft.
- Ahora sí, solo con cuenta TecniStudio (`kero-minecraft/src/authlib.rs`). Mismo
  `Global/authlib-injector.jar` y mismo SHA-256 que el WPF, desde el sitio oficial del proyecto.
- Next pide los datos del servidor y se los pasa al juego. Si falla, se juega sin skins y se avisa.
- Quién entra a un mundo: función nueva `sesiones` (`join` y `hasJoined`). Anfitrión TecniStudio:
  entran TecniStudio y Microsoft (se pregunta a Mojang). Anfitrión Microsoft: solo Microsoft. Next usa
  `sesiones`, que reutiliza los perfiles firmados de `yggdrasil`; el WPF no cambia.
  Desplegada el 2026-12-12 con su migración.
- Un invitado Microsoft no ve las skins de TecniStudio: su juego solo acepta las firmadas por Mojang.

### Firma nueva y pase de 24 h (activado en Supabase el 2026-12-12)

- Firma: `yggdrasil` crea su clave la primera vez y la guarda cifrada en Vault (`skins_firma`). Ya no
  hay clave en el código. El WPF no cambia: cada juego pide la clave pública al abrirse. Quien esté
  jugando durante el cambio no ve las skins que se carguen después hasta reabrir.
- Pase: Next cambia el token de la cuenta por un pase (`sesiones/pase`) que dura 24 h y solo sirve
  para entrar a mundos. Minecraft y los mods ya no reciben el token. Si el pase falla, se puede jugar,
  pero no entrar a mundos.
- Se activó en este orden: migración `20261212020000_firma_y_pases.sql`, funciones `yggdrasil` y
  `sesiones` (las dos con `verify_jwt = false`) y después compilar Next. Un Next compilado antes no
  puede entrar a mundos TecniStudio con la función nueva.
