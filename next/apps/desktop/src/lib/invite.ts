// Texto de las invitaciones a mundos (sin Tauri: se prueba con node).

const FIELD = "[A-Za-z0-9._-]{1,32}";
// kero-world:1;id;secreto;versión;loader;direcciones[;cuenta[;relay]]
// 0.1.1: sin cuenta. 0.1.2: sin relay. Con relay, las direcciones pueden ir vacías.
const INVITE = new RegExp(`^kero-world:1;[^;]+;[^;]+;(${FIELD});(${FIELD});([^;]*)(?:;(${FIELD})(?:;(${FIELD})?)?)?$`);

/** ¿Es una invitación a un mundo? Devuelve versión, loader y cuenta del anfitrión. */
export function parseWorldInvite(text: string): { version: string; loader: string; account: string } | null {
  const m = INVITE.exec(text.trim());
  if (!m) return null;
  const [, version, loader, addrs, account = "", relay = ""] = m;
  if (!addrs && !relay) return null;
  return { version, loader, account };
}

/** ¿Está ya dentro ese amigo? El invitado se presenta con su nombre, recortado como en Rust. */
export function isInside(guests: { name: string }[], friend: string): boolean {
  const name = friend.replace(/[^A-Za-z0-9_]/g, "").slice(0, 16).toLowerCase();
  return name !== "" && guests.some((g) => g.name.toLowerCase() === name);
}

/**
 * ¿Puede entrar `guest` al mundo de `host`? Con anfitrión TecniStudio entran TecniStudio y
 * Microsoft; con Microsoft, solo Microsoft. Sin datos del anfitrión no se avisa.
 */
export function canJoinWorld(host: string, guest: string): boolean {
  if (!host || !guest || host === guest) return true;
  return host === "tecnistudio" && guest === "microsoft";
}
