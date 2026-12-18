# KeroLauncher Next — Mundos de amigos P2P v1 (MVP)

Estado: **MVP implementado en local, sin publicar.** Solo está probado en un mismo equipo (ver §9).
Fecha: 2026-12-11.

## 1. Objetivo

Jugar en el mundo de un amigo como si estuviera en tu LAN, sin mods externos, sin servidores de
alojamiento y sin gastos. El tráfico de Minecraft va directo entre los dos PCs por un túnel cifrado.

## 2. Investigación y elección

| Opción | Pros | Contras | Decisión |
|---|---|---|---|
| **iroh 1.7** (n0) | QUIC + TLS 1.3 con clave pública como identidad; hole punching; UPnP/PCP/NAT-PMP incluido; relay opcional y autoalojable (`iroh-relay`); API pequeña; Windows/Linux/macOS. | MSRV 1.91; sin relay no hay hole punching coordinado ni descubrimiento de la IP pública; los relays públicos son de n0 (condiciones sin revisar). | **Elegida.** |
| libp2p 0.57 | Muy completa (DCUtR, AutoNAT, relay v2, Kademlia). | Mucha más superficie y dependencias; configuración compleja; para un túnel 1 a 1 sobra. | Descartada para v1. |
| WebRTC (`webrtc` 0.21 / `str0m`) | Estándar, ICE maduro. | Pensado para navegador/medios; ICE necesita STUN (servicio externo) y TURN para NAT difíciles (servidor propio o de pago); data channels SCTP con más latencia para un flujo TCP. | Descartada para v1. |

Motivo: iroh da un túnel cifrado y autenticado por clave con el menor código, y deja la puerta
abierta a un relay propio en el futuro cambiando solo `RelayMode`.

### Decisiones sobre servicios externos

- Desde **0.1.3** (2026-12-11, decisión del dueño): `RelayMode::Default`, los **relays públicos de
  n0** (`use1-1`, `usw1-1`, `euc1-1`, `aps1-1` `.relay.n0.iroh.link`) como respaldo, para que no
  haga falta tocar el router. Revisado: n0 dice que son gratis, con límite de velocidad, sin
  garantías y pensados para desarrollo y pruebas, no para producción
  (https://docs.iroh.computer/concepts/relays). Sirven para la beta; el paso siguiente es un
  `iroh-relay` propio (§7). Hasta 0.1.2: `RelayMode::Disabled`.
- Preset `Minimal`: **no** se usa el servicio de direcciones DNS/pkarr de n0 (`iroh.link`).
- Portmapper **activado** (UPnP/PCP/NAT-PMP del router de casa): no es un servicio externo.
- La invitación se entrega por el **chat de Amigos** (Supabase, ya en producción). No hace falta
  ningún cambio nuevo en Supabase para el MVP.

## 3. Arquitectura

```
Anfitrión                                                   Invitado
Minecraft (LAN 127.0.0.1:P) ◄── TCP ── Next (iroh) ══ QUIC/TLS ══ Next (iroh) ── TCP ──► Minecraft
                                       acepta ALPN                  127.0.0.1:L (proxy local)
                                       kerolauncher/world/1
```

1. El anfitrión juega desde Next y pulsa Esc → «Abrir en LAN».
2. Next lee el registro del juego (`Published LAN server on port P` en 26.x, `Started serving on P` / `Local game hosted on port P` en versiones viejas) y
   muestra «Compartir con amigos».
3. Al compartir se crea un endpoint iroh (clave nueva por sesión) y un **secreto de 16 bytes**.
4. El anfitrión pulsa «🌍 Invitar al mundo» junto al amigo (solo sale con un mundo abierto; el
   primer clic empieza a compartir): se envía por el chat la invitación
   `kero-world:1;<clave pública>;<secreto>;<versión>;<loader>;<direcciones>;<cuenta>;<relay>`.
   `cuenta` (desde 0.1.2): `microsoft`/`tecnistudio`/`offline`. `relay` (desde 0.1.3): código del
   relay de n0 del anfitrión (`euc1-1`); solo se aceptan los 4 de n0. Con relay, las direcciones
   pueden ir vacías. Next acepta invitaciones de versiones anteriores.
5. El invitado pulsa «Unirse» en el mensaje. Next conecta por QUIC a las direcciones directas.
6. Next abre `127.0.0.1:L` y ofrece «Jugar y entrar» con un perfil de la misma versión: abre
   Minecraft con `--quickPlayMultiplayer 127.0.0.1:L` (1.20+) y `--server/--port` (anteriores).
7. Si el anfitrión cierra el mundo o el juego, Next deja de compartir (lo comprueba cada 4 s con
   Amigos abierto; si no, el túnel sigue pero ya no hay mundo al que llegar) y los invitados lo ven.

Código: `next/apps/desktop/src-tauri/src/p2p.rs`, `src/components/WorldShare.svelte`,
`kero_play::join_args` y `PlayConfig.join`.

## 4. Protocolo `kerolauncher/world/1`

- Transporte: QUIC de iroh (TLS 1.3, identidad = clave pública Ed25519 de cada endpoint).
- Primer stream bidireccional del invitado = saludo:
  `[16 bytes secreto][1 byte largo][nombre ≤16 ASCII]` → respuesta `1` (entra) o `0` (no).
  Tiempo máximo 10 s.
- Cada stream bidireccional siguiente = **una conexión TCP** al puerto LAN del anfitrión.
  Los bytes se copian sin tocar (Minecraft cifra y autentica su propio protocolo encima).
- Códigos de cierre: `3` denegado, `4` expulsado, `0` cierre normal.
- Límite: 8 invitados por sesión.

## 5. Seguridad

| Requisito | Cómo se cumple |
|---|---|
| Autenticar ambos extremos | TLS de iroh con clave cruda: el invitado comprueba que la clave remota es la de la invitación; el anfitrión conoce la clave de cada invitado. |
| Solo amigos elegidos | La invitación solo se manda por chat a los amigos que el anfitrión marca (el chat solo existe entre amigos). Sin el secreto no se entra. El secreto cambia en cada sesión. |
| Cifrado | QUIC/TLS 1.3 de extremo a extremo. Si pasa por el relay de n0, el relay solo ve paquetes cifrados (y las IP de los dos). |
| Expulsar | «Expulsar» cierra la conexión y cambia el secreto: las invitaciones ya enviadas dejan de valer. Los demás siguen dentro. |
| No exponer otros puertos | El anfitrión solo conecta a `127.0.0.1:<puerto LAN detectado>`. El invitado no elige destino. El proxy del invitado solo escucha en `127.0.0.1`. |
| Autenticación de Minecraft | Intacta: el túnel no toca el protocolo. El servidor LAN valida al jugador con Mojang como siempre. |
| Cuentas separadas | El túnel no usa tokens. Microsoft y TecniStudio siguen independientes. |
| Argumentos del juego | `join_args` solo acepta `host:puerto` con caracteres seguros y sin `-` inicial. |

Riesgos conocidos:
- La invitación queda en el chat 30 días; contiene las **IP del anfitrión** (privadas y, con UPnP,
  la pública). El secreto deja de servir al cerrar la sesión, pero las IP siguen visibles para ese
  amigo. Es inherente a una conexión directa. Debe constar en la política.
- Quien tenga la invitación (p. ej. si un amigo la reenvía) puede entrar mientras la sesión siga
  abierta. Mitigación: lista «Jugando contigo» + Expulsar. Mejora futura: invitación por amigo.

## 6. Limitaciones del MVP

- Hasta 0.1.2 no había relay y fallaba con CGNAT/NAT simétrico. Desde 0.1.3 iroh intenta directo
  (LAN, IP pública, UPnP, hole punching coordinado por el relay) y, si no puede, pasa por el relay
  de n0. Con relay la latencia sube (el relay más cercano a Chile suele ser `use1-1`, EE. UU.).
- Relays de n0 sin garantías: si están caídos o limitados, solo funciona lo directo.
- El anfitrión tiene que volver a Next para pulsar Compartir (si «Ocultar al jugar» está activo,
  abrir Next desde la bandeja/barra).
- Solo partidas lanzadas desde Next (se lee su registro). KeroClient no comparte (perfiles fijos).
- El invitado necesita un perfil con la **misma versión** (y los mismos mods); se prefieren los de
  igual loader. No se crean perfiles automáticamente.
- **Cuentas**: un mundo LAN de un anfitrión con cuenta Microsoft exige invitados con cuenta
  Microsoft (online-mode). Mezclas con TecniStudio u offline pueden fallar. Sin probar.
- Windows puede pedir permiso del firewall la primera vez que se comparte.
- La autoactualización de 0.1.x no afecta: esto requiere la versión nueva en ambos.

## 6b. Avisos de invitaciones y mensajes

- `src/lib/social.svelte.ts` mira los no leídos cada **45 s** (acción `chat_unread`, ya existente).
  Si suben, pide los mensajes de ese amigo (`chat_list`, que los marca leídos) y muestra un aviso
  abajo a la derecha: invitación → «Unirse» (abre Amigos y conecta); mensaje → «Responder».
  Los mensajes leídos así se guardan en `extraUnread` para que el globo de Amigos siga contándolos.
- Si la ventana está oculta, minimizada o sin foco, además sale un **aviso del sistema**
  (`notify_os`, plugin `tauri-plugin-notification`).
- Al abrir el launcher no se avisa de lo antiguo (solo cuenta en el globo).
- Coste: 1 llamada a la Edge Function cada 45 s por launcher abierto (+ el latido de 60 s).
  En el plan gratis (500 000 llamadas/mes) eso da para unos 5 launchers abiertos 24/7, o muchos
  más con uso normal. Mejora futura (necesita desplegar en Supabase): que `heartbeat` devuelva los
  no leídos (la mitad de llamadas) o pasar a Supabase Realtime.

### Avisos dentro de Minecraft (estudiado, no hecho)
- Aviso del sistema: ya sale encima del juego en ventana o sin bordes; en pantalla completa
  exclusiva Windows lo oculta (Asistente de concentración).
- **Mod propio «Kero Companion»** (Fabric/NeoForge) que escucha a Next en `127.0.0.1` y pinta un
  toast en el juego: la vía limpia. Hay que mantener una versión por loader/versión de Minecraft.
  Primero en los perfiles de KeroClient.
- Overlay tipo Discord (inyectar en OpenGL): **descartado**. Lo marcan los antivirus y
  anticheats, es frágil y caro de mantener.

## 6c. Dirección con el nombre del anfitrión (2026-12-12)

El invitado ve `<anfitrión>.mundo.tecnistudio.online` en vez de `127.0.0.1:51234`. Es otro nombre para
su propio túnel local: no es una IP pública y solo sirve con Next abierto y la invitación aceptada.

- DNS (Cloudflare, un solo registro): tipo `A`, nombre `*.mundo`, valor `127.0.0.1`, **sin proxy**.
- Next usa el puerto 25565 si está libre; si no, otro, y entonces se ve el número.
- Next comprueba que el nombre lleve a `127.0.0.1`. Si no (sin registro, sin DNS o router que lo
  bloquea), usa la dirección numérica de siempre.
- `_` pasa a `-` y todo va en minúsculas.

## 6d. Amigos en otra red (2026-12-18, rama `kero-next/mundos-otra-red`)

Lo que fallaba o no se veía cuando el amigo está en otra casa o con datos móviles:

- **La invitación era una foto** tomada 1,5 s después de compartir. Si el relay tardaba más de 6 s
  (o el router tardaba en abrir el puerto por UPnP), salía solo con IP de la red de casa y desde
  otra red no entraba nadie, ni con invitaciones posteriores. Si el relay de casa cambiaba, las
  invitaciones seguían con el viejo. Ahora **cada invitación se calcula al pedirla** (`live_invite`):
  secreto vigente, relay de casa de ese momento y direcciones actuales (con la IP pública y el
  puerto del router si ya los hay).
- El anfitrión ve un aviso si su invitación **solo sirve en su red** (`reach = "lan"`: sin relay ni
  IP pública), con la explicación de qué hacer.
- **El invitado espera a su propio relay** (como mucho 6 s) antes de conectar: así iroh sabe su IP
  pública y el anfitrión puede contestar al hole punching; antes el primer intento solía quedarse en
  el relay.
- **Ruta real**: `JoinView.path` decía siempre `direct`. Ahora el invitado ve «Conexión directa» o
  «Por el servidor de respaldo (puede ir más lento)», con el ping, y el anfitrión lo ve por cada
  invitado (`Connection::paths()` de iroh, la ruta elegida). Se actualiza cada 4 s con Amigos
  abierto; iroh sigue intentando pasar a directo mientras juegan.
- **Mensajes de error según la causa**: invitación que solo sirve en casa (pedir otra), relay que
  este Next no conoce (actualizar) o el de siempre.
- **Relay propio opcional** al compilar (`KERO_RELAY_URL`, código `kero` en la invitación). Sin la
  variable todo sigue igual (solo n0). Diseño y configuración en `next/infra/iroh-relay/`, sin
  desplegar. Un relay desconocido en la invitación nunca se usa: solo se aceptan los de n0 y el de
  la propia compilación. Next 0.1.7 y anteriores rechazan invitaciones con `kero`; las versiones
  nuevas las leen y prueban las direcciones directas.

Sin cambios en el formato de la invitación ni en Supabase, sin llamadas nuevas al servidor.

## 7. Futuro: relay de respaldo

Hecho en 0.1.3: relays públicos de n0. Preparado (2026-12-18, §6d): `iroh-relay` propio con
`KERO_RELAY_URL` al compilar; servidor, DNS y pasos en `next/infra/iroh-relay/README.md`. Falta
la aprobación para crear el servidor (VPS de ~5 USD/mes o Oracle Cloud Always Free en Santiago) y
activarlo una versión después, cuando casi todos tengan un Next que entienda el código `kero`.

## 8. Dependencias nuevas (app de escritorio)

- `iroh = "1.7"` (MIT/Apache-2.0), con sus features por defecto (`tls-ring`, `portmapper`,
  `metrics`, `fast-apple-datapath`). MSRV 1.91: no afecta al núcleo (MSRV 1.75), solo a la app.
- `tokio` (ya presente por Tauri) con `net`, `io-util`, `macros`, `rt`, `sync`, `time`.

Costes: **0 €** hoy. Potenciales: VPS para relay (~5 USD/mes) si se aprueba.

## 9. Pruebas

Hechas (automáticas, `cargo test p2p`, mismo equipo, direcciones de LAN reales):
- Invitación: ida y vuelta, rechazo de textos malos, cabe en un mensaje de chat (≤480).
- Detección del puerto LAN en el registro (abrir, cerrar, chat).
- Túnel completo contra un servidor TCP falso: 2 invitados, varias conexiones TCP, 300 KB sin
  pérdidas; secreto equivocado rechazado; expulsión (el expulsado lo sabe y el otro sigue);
  cierre del anfitrión detectado.
- `join_args`: formatos de 1.20+ y anteriores, rechazo de direcciones peligrosas.
- (§6d) Ruta directa detectada en el túnel local, para el invitado y el anfitrión; alcance de la
  invitación (`lan`/`internet`), redes de casa (privadas, CGNAT, enlace local, IPv6 ULA) frente a
  públicas; relay propio solo si la compilación lo trae; relays desconocidos nunca se usan;
  mensajes de error según la causa.

**Pendientes (no se puede afirmar que funcionen hasta hacerlas):**
- Minecraft real: anfitrión y invitado, 1.20+ y una versión antigua (p. ej. 1.16.5), Vanilla,
  Fabric, Forge y NeoForge.
- Redes diferentes: misma casa, dos casas con UPnP, una con IP pública, CGNAT/datos móviles
  (se espera fallo con mensaje claro), NAT simétrico.
- Desconexiones (cortar wifi del invitado y del anfitrión), varios invitados reales, latencia.
- Windows ↔ macOS ↔ Linux.
- Cuentas: Microsoft ↔ Microsoft; TecniStudio ↔ TecniStudio; mezclas.

Cómo probar a mano: compilar con `scripts/build.ps1` en dos equipos, iniciar sesión con dos
cuentas que sean amigas, anfitrión: Jugar → mundo → Esc → Abrir en LAN → Amigos → Compartir →
Invitar. Invitado: chat → Unirse → Jugar y entrar.

## 10. Cambios previos (e4mc)

El borrador de e4mc (migración `mundos_v1` y acciones `world_*` en la función `social`) estaba
solo en local; se descartó entero: dependía de direcciones `*.e4mc.link`. No se aplicó nada en
Supabase. Se reutiliza la idea de detectar el mundo en el registro y la de entrar con
`--quickPlayMultiplayer`.
