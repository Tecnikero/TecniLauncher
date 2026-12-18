// Avisos de Amigos en todo el launcher: mensajes nuevos e invitaciones a mundos.
// Los no leídos llegan con el latido (una sola llamada; ritmo en pace.ts). Solo si el número sube pide los mensajes
// de ese amigo para saber qué dicen; eso los marca leídos en el servidor, así que se guardan en
// `extraUnread` para que el globo de Amigos siga contándolos hasta abrir el chat.
import { invoke } from "@tauri-apps/api/core";
import { chatList, friendsHeartbeat, friendsOverview, parseWorldInvite } from "./api";
import { nextBeat, REFRESH_MIN } from "./pace";
import { t } from "./i18n";

export interface SocialNotice {
  key: string;
  friendId: string;
  name: string;
  kind: "invite" | "message";
  body: string;
  version?: string;
  loader?: string;
}

export const social = $state({
  notices: [] as SocialNotice[],
  /** No leídos según el servidor. */
  unread: {} as Record<string, number>,
  /** Leídos solo por el aviso, aún sin ver en el chat. */
  extraUnread: {} as Record<string, number>,
  /** Invitación a abrir en Amigos (botón «Unirse» de un aviso). */
  join: null as { invite: string; name: string } | null,
  /** Chat a abrir en Amigos (botón «Responder»). */
  openChat: null as string | null,
  /** Chat abierto ahora en Amigos: sus mensajes no generan aviso. */
  chatOpen: null as string | null,
});

export const unreadOf = (id: string) => (social.unread[id] ?? 0) + (social.extraUnread[id] ?? 0);
export const unreadTotal = () =>
  [...new Set([...Object.keys(social.unread), ...Object.keys(social.extraUnread)])].reduce((a, id) => a + unreadOf(id), 0);

/** Al abrir el chat de un amigo: ya se vio todo. */
export function markSeen(id: string) {
  if (social.extraUnread[id]) social.extraUnread = { ...social.extraUnread, [id]: 0 };
  if (social.unread[id]) social.unread = { ...social.unread, [id]: 0 };
}

export function dismiss(key: string) {
  social.notices = social.notices.filter((n) => n.key !== key);
}

let names: Record<string, string> = {};
let baseline: Record<string, number> | null = null;
/** Último mensaje ya leído para avisos, por amigo: así se piden solo los nuevos. */
let seenUpTo: Record<string, number> = {};

/** Nombres que ya trajo la lista de Amigos: el aviso no vuelve a pedirla. */
export function rememberNames(friends: { id: string; name: string }[]) {
  for (const f of friends) names[f.id] = f.name;
}

async function nameOf(id: string): Promise<string> {
  if (!names[id]) {
    const o = await friendsOverview().catch(() => null);
    if (o) names = Object.fromEntries(o.friends.map((f) => [f.id, f.name]));
  }
  return names[id] ?? t("Un amigo");
}

function push(n: SocialNotice) {
  // Como mucho 4 a la vista; una invitación nueva del mismo amigo sustituye a la anterior.
  const rest = social.notices.filter((x) => !(x.kind === "invite" && n.kind === "invite" && x.friendId === n.friendId));
  social.notices = [...rest, n].slice(-4);
  if (n.kind === "message") setTimeout(() => dismiss(n.key), 10_000);
  const title = n.kind === "invite" ? t("{n} te invita a su mundo", { n: n.name }) : t("Mensaje de {n}", { n: n.name });
  const body =
    n.kind === "invite" ? t("Minecraft {v} · {l}. Abre KeroLauncher para unirte.", { v: n.version ?? "", l: n.loader ?? "" }) : n.body;
  void invoke("notify_os", { title, body }).catch(() => {});
}

async function check(alive: () => boolean): Promise<number> {
  const beat = await friendsHeartbeat().catch(() => null);
  if (beat?.unread && alive()) await notice(beat.unread);
  return beat?.friendsOnline ?? 0;
}

async function notice(now: Record<string, number>) {
  const before = baseline;
  baseline = now;
  social.unread = now;
  // La primera vez solo se toma nota: no se avisa de lo que ya estaba antes de abrir.
  if (!before) return;
  for (const [id, n] of Object.entries(now)) {
    const grew = n - (before[id] ?? 0);
    if (grew <= 0 || id === social.chatOpen) continue;
    const got = await chatList(id, seenUpTo[id] ?? 0).catch(() => null);
    if (!got) continue;
    seenUpTo = { ...seenUpTo, [id]: got.reduce((m, x) => Math.max(m, x.id), seenUpTo[id] ?? 0) };
    const fresh = got.filter((m) => !m.mine).slice(-grew);
    social.extraUnread = { ...social.extraUnread, [id]: (social.extraUnread[id] ?? 0) + n };
    social.unread = { ...social.unread, [id]: 0 };
    baseline = { ...baseline, [id]: 0 };
    const name = await nameOf(id);
    for (const m of fresh) {
      const w = parseWorldInvite(m.body);
      push({
        key: `${id}:${m.id}`,
        friendId: id,
        name,
        kind: w ? "invite" : "message",
        body: m.body,
        version: w?.version,
        loader: w?.loader,
      });
    }
  }
}

let beatNow: (() => void) | null = null;
/** Al pulsar Amigos: mira ya si hay mensajes o invitaciones, sin esperar al próximo latido. */
export const pokeSocial = () => beatNow?.();

/** Empieza a vigilar con la cuenta activa; devuelve cómo pararlo. */
export function watchSocial(): () => void {
  names = {};
  baseline = null;
  seenUpTo = {};
  social.notices = [];
  social.unread = {};
  social.extraUnread = {};
  let timer: ReturnType<typeof setTimeout> | null = null;
  let alive = true;
  let running = false;
  let last = 0;
  const loop = async () => {
    if (running || !alive) return;
    running = true;
    if (timer) clearTimeout(timer);
    last = Date.now();
    const friendsOnline = await check(() => alive).catch(() => 0);
    running = false;
    if (alive) timer = setTimeout(() => void loop(), nextBeat(friendsOnline));
  };
  void loop();
  const poke = () => {
    if (Date.now() - last >= REFRESH_MIN) void loop();
  };
  beatNow = poke;
  return () => {
    alive = false;
    if (beatNow === poke) beatNow = null;
    if (timer) clearTimeout(timer);
  };
}
