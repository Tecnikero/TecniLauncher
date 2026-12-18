# Relay propio para «Mundos con amigos» (sin desplegar)

Estado: **diseño y configuración listos, nada desplegado ni contratado.** Hace falta la aprobación
del dueño antes de crear el servidor, porque puede costar dinero.

## Para qué sirve

Next conecta a los amigos directo (misma red, UPnP/PCP/NAT-PMP del router o hole punching). Cuando
no se puede (CGNAT, datos móviles, NAT simétrico), el tráfico pasa por un **relay**. Hoy se usan los
relays públicos de n0, que n0 describe como gratis, con límite de velocidad, sin garantías y para
pruebas, no para producción. Además el más cercano a Chile está en EE. UU. (más ping).

Un `iroh-relay` propio (MIT/Apache-2.0, del mismo proyecto que iroh) quita esa dependencia. El relay
solo ve paquetes cifrados de extremo a extremo y las IP de los dos lados.

## Qué hace falta

| Pieza | Valor propuesto |
|---|---|
| Servidor | VPS Linux pequeño (1 vCPU, 1 GB) cerca de Chile: Santiago o São Paulo. Opción gratis: Oracle Cloud Always Free (región Santiago). Opción de pago: un VPS de ~5 USD/mes. |
| Nombre | `relay.tecnistudio.online`, registro `A` (y `AAAA` si hay IPv6) en Cloudflare **sin proxy** (nube gris): el proxy de Cloudflare no deja pasar el QUIC por UDP. |
| Puertos | TCP 80 (certificado de Let's Encrypt), TCP 443 (relay), UDP 7842 (descubrimiento de la IP pública por QUIC). |
| Programa | `cargo install iroh-relay --version 1.7.0 --features server --locked` (la misma versión que usa Next). |
| Configuración | `relay.toml` de esta carpeta. |
| Servicio | `iroh-relay.service` de esta carpeta (systemd). |

Tráfico esperado: el de Minecraft de las partidas que no consiguen ruta directa (unos pocos KB/s
por jugador). `relay.toml` limita cada cliente a 1 MB/s para que nadie lo acapare.

## Pasos (cuando se apruebe)

1. Crear el VPS, abrir los puertos de arriba en su cortafuegos y en el del proveedor.
2. En Cloudflare, `relay` → `A` → IP del VPS, sin proxy.
3. En el VPS:
   ```sh
   sudo useradd --system --home /var/lib/iroh-relay --create-home iroh-relay
   cargo install iroh-relay --version 1.7.0 --features server --locked
   sudo install -m 755 ~/.cargo/bin/iroh-relay /usr/local/bin/iroh-relay
   sudo install -d -o iroh-relay /etc/iroh-relay
   sudo install -m 644 relay.toml /etc/iroh-relay/relay.toml   # cambiar el correo de contacto
   sudo install -m 644 iroh-relay.service /etc/systemd/system/
   sudo systemctl daemon-reload && sudo systemctl enable --now iroh-relay
   ```
4. Comprobar: `curl -I https://relay.tecnistudio.online/` responde y `journalctl -u iroh-relay`
   no muestra errores de certificado.
5. Compilar Next con el relay: `KERO_RELAY_URL=https://relay.tecnistudio.online` en el entorno al
   compilar (por ejemplo en el workflow de release). Sin esa variable, Next usa solo los de n0, como
   hasta ahora.

## Compatibilidad

- En la invitación el relay propio va con el código `kero`. Next 0.1.7 y anteriores no lo conocen y
  dirían «La invitación no es válida». Desde esta rama, un Next que no lo conoce lee la invitación
  igual, prueba las direcciones directas y, si no puede, dice que hay que actualizar.
- Por eso conviene activar `KERO_RELAY_URL` **una versión después** de publicar esta rama, cuando
  casi todos hayan actualizado.
- Con el relay propio, Next sigue teniendo los de n0: iroh elige como relay de casa el que responde
  más rápido. Si el propio se cae, los anfitriones vuelven a uno de n0.
