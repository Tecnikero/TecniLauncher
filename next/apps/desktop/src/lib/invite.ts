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

/** Con qué se puede entrar al mundo de un amigo: un perfil o un cliente de KeroClient. */
export interface JoinChoice {
  /** Id para `worldPlay`: el del perfil, o `keroclient:<id>` para un cliente. */
  id: string;
  name: string;
  /** Loader en minúsculas (`vanilla` si no tiene). */
  loader: string;
  keroclient: boolean;
}

const lower = (l: string | null | undefined) => (l || "vanilla").trim().toLowerCase() || "vanilla";

/**
 * Perfiles y clientes de KeroClient de la misma versión que el mundo, primero los del mismo loader.
 * Con el mismo loader va antes KeroClient: si el anfitrión juega con un cliente, el tuyo trae los
 * mismos mods. Los perfiles que no se pueden jugar (`playBlock`) no salen.
 */
export function joinChoices(
  version: string,
  loader: string,
  profiles: { id: string; name: string; minecraftVersion: string; loader?: string | null; playBlock?: unknown }[],
  clients: { id: string; name: string; minecraftVersion: string; loader: string }[],
): JoinChoice[] {
  const want = lower(loader);
  const all: JoinChoice[] = [
    ...clients
      .filter((c) => c.minecraftVersion === version)
      .map((c) => ({ id: `keroclient:${c.id}`, name: c.name, loader: lower(c.loader), keroclient: true })),
    ...profiles
      .filter((p) => p.minecraftVersion === version && !p.playBlock)
      .map((p) => ({ id: p.id, name: p.name, loader: lower(p.loader), keroclient: false })),
  ];
  // sort es estable: dentro de cada grupo se respeta el orden de la lista.
  const rank = (c: JoinChoice) => (c.loader === want ? 0 : 2) + (c.keroclient ? 0 : 1);
  return all.sort((a, b) => rank(a) - rank(b));
}
