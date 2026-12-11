// Estado de «Mundos con amigos» compartido entre la tarjeta y el botón «Invitar al mundo» de
// cada amigo. Se refresca cada 4 s con Amigos abierto (ver WorldShare.svelte).
import { chatSend, worldHostStart, worldHostStop, worldHostView, worldLan } from "./api";
import { t } from "./i18n";
import { toast } from "./toast.svelte";
import type { SocialFriend, WorldHost, WorldLan } from "./types";

export const worlds = $state({
  /** Tu partida: `null` fuera de un mundo; `port: null` dentro pero sin LAN. */
  lan: null as WorldLan | null,
  host: null as WorldHost | null,
  /** Amigos ya invitados en esta sesión de compartir. */
  invited: {} as Record<string, boolean>,
  /** Id del amigo al que se está invitando. */
  inviting: null as string | null,
});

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

/** Comparte el mundo (si aún no) y manda la invitación por el chat. */
export async function inviteToWorld(f: SocialFriend) {
  const lan = worlds.lan;
  if (!lan?.port || worlds.inviting) return;
  worlds.inviting = f.id;
  try {
    if (!worlds.host || worlds.host.port !== lan.port) {
      worlds.host = await worldHostStart(lan.port, lan.version, lan.loader);
    }
    await chatSend(f.id, worlds.host.invite);
    worlds.invited = { ...worlds.invited, [f.id]: true };
    toast.ok(t("Invitación enviada a {n}.", { n: f.name }));
  } catch (e) {
    toast.error(t(e instanceof Error ? e.message : String((e as { message?: string })?.message ?? e)));
  } finally {
    worlds.inviting = null;
  }
}

export { stopSharing };
