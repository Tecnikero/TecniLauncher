// Estado de «Mundos con amigos» compartido entre la tarjeta y el botón «Invitar al mundo» de
// cada amigo. Se refresca cada 4 s con Amigos abierto (ver WorldShare.svelte).
import { chatSend, worldHostKick, worldHostStart, worldHostStop, worldHostView, worldLan } from "./api";
import { t } from "./i18n";
import { toast } from "./toast.svelte";
import type { SocialFriend, WorldHost, WorldLan } from "./types";

export const worlds = $state({
  /** Tu partida: `null` fuera de un mundo; `port: null` dentro pero sin LAN. */
  lan: null as WorldLan | null,
  host: null as WorldHost | null,
  /** Amigos invitados en esta sesión: `sent` recién enviada; `again` ya se puede repetir. */
  invited: {} as Record<string, "sent" | "again">,
  /** Id del amigo al que se está invitando. */
  inviting: null as string | null,
});

/** Lo que tarda en poder repetirse una invitación. */
const AGAIN_MS = 10_000;

async function stopSharing() {
  await worldHostStop().catch(() => {});
  worlds.host = null;
  worlds.invited = {};
}

export async function refreshWorlds() {
  try {
    worlds.lan = await worldLan();
    worlds.host = await worldHostView();
    // Si el mundo LAN se cerró (o el juego), se deja de compartir.
    if (worlds.host && worlds.lan?.port !== worlds.host.port) {
      await stopSharing();
      toast.info(t("Tu mundo se cerró: ya no se comparte."));
    }
  } catch {
    // Siguiente ciclo.
  }
}

/** Expulsa a un invitado. Las invitaciones ya enviadas dejan de valer: hay que mandar otra. */
export async function kickGuest(id: string) {
  await worldHostKick(id);
  worlds.host = await worldHostView();
  worlds.invited = Object.fromEntries(Object.keys(worlds.invited).map((f) => [f, "again"]));
  toast.info(t("Expulsado. Las invitaciones que enviaste antes ya no sirven: vuelve a invitar a quien falte."));
}

/** Comparte el mundo (si aún no) y manda la invitación por el chat. */
export async function inviteToWorld(f: SocialFriend) {
  if (worlds.inviting) return;
  worlds.inviting = f.id;
  try {
    // El mundo pudo cerrarse o abrirse otra vez desde la última mirada.
    const lan = await worldLan();
    worlds.lan = lan;
    if (!lan?.port) {
      toast.info(t("Primero abre tu mundo en LAN: Esc → «Abrir en LAN»."));
      return;
    }
    // Se pide otra vez: al expulsar cambia la invitación.
    worlds.host = await worldHostView();
    if (!worlds.host || worlds.host.port !== lan.port) {
      worlds.invited = {};
      worlds.host = await worldHostStart(lan.port, lan.version, lan.loader);
    }
    await chatSend(f.id, worlds.host.invite);
    worlds.invited = { ...worlds.invited, [f.id]: "sent" };
    setTimeout(() => {
      if (worlds.invited[f.id] === "sent") worlds.invited = { ...worlds.invited, [f.id]: "again" };
    }, AGAIN_MS);
    toast.ok(t("Invitación enviada a {n}.", { n: f.name }));
  } catch (e) {
    toast.error(t(e instanceof Error ? e.message : String((e as { message?: string })?.message ?? e)));
  } finally {
    worlds.inviting = null;
  }
}

export { stopSharing };
