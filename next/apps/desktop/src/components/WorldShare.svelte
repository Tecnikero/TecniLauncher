<script lang="ts">
  import { toast } from "../lib/toast.svelte";
  // Mundos de amigos P2P. Invitar se hace con el botón de cada amigo (lib/worlds.svelte.ts);
  // esta tarjeta solo sale si hay algo en marcha: compartiendo, conectado o dentro de un mundo.
  // Ver docs/architecture/kero-next-mundos-p2p.md.
  import { onDestroy } from "svelte";
  import { t, tCore } from "../lib/i18n";
  import { clientList, reloadLibrary, worldJoin, worldJoinStop, worldJoinView, worldPlay } from "../lib/api";
  import { canJoinWorld, joinChoices, parseWorldInvite, type JoinChoice } from "../lib/invite";
  import { toPlayError } from "../lib/play";
  import type { WorldJoin } from "../lib/types";
  import { worlds, kickGuest, refreshWorlds, stopSharing } from "../lib/worlds.svelte";
  import Icon from "./Icon.svelte";

  let {
    visible,
    opened,
    joinRequest = $bindable(null),
  }: {
    visible: boolean;
    /** Sube cada vez que se pulsa Amigos. */
    opened: number;
    /** Invitación y nombre del amigo que la mandó. */
    joinRequest?: { invite: string; name: string } | null;
  } = $props();

  let joined = $state<WorldJoin | null>(null);
  /** Perfiles y clientes de KeroClient con los que se puede entrar (misma versión). */
  let profiles = $state<JoinChoice[]>([]);
  let pick = $state("");
  let busy = $state(false);
  /** Qué se está haciendo (sale mientras `busy`). */
  let working = $state<string | null>(null);
  let timer: ReturnType<typeof setInterval> | null = null;

  const loaderName = (l: string) => (l ? l[0].toUpperCase() + l.slice(1) : "Vanilla");
  const accountName = (a: string) =>
    a === "microsoft" ? "Microsoft" : a === "tecnistudio" ? "TecniStudio" : t("sin cuenta (offline)");
  /** Aviso si tu cuenta no puede entrar a la del anfitrión (Minecraft te rechazaría). */
  function accountWarning(j: WorldJoin | null): string | null {
    if (!j || canJoinWorld(j.hostAccount, j.myAccount)) return null;
    return t("Tu amigo juega con cuenta {a} y tú con {b}. Minecraft no te dejará entrar: cambia a una cuenta {a} en Ajustes › Cuenta.", {
      a: accountName(j.hostAccount),
      b: accountName(j.myAccount),
    });
  }
  const warning = $derived(accountWarning(joined));

  async function tick() {
    await refreshWorlds();
    try {
      const j = await worldJoinView();
      joined = j.active;
      if (j.closed) toast.info(tCore(j.closed));
    } catch {
      // Siguiente ciclo.
    }
  }

  $effect(() => {
    void opened;
    if (visible) {
      void tick();
      timer ??= setInterval(() => void tick(), 4000);
    } else if (timer) {
      clearInterval(timer);
      timer = null;
    }
  });
  onDestroy(() => timer && clearInterval(timer));

  async function run(f: () => Promise<void>, doing: string | null = null) {
    busy = true;
    working = doing;
    try {
      await f();
    } catch (e) {
      toast.error(t(e instanceof Error ? e.message : toPlayError(e).message));
    } finally {
      busy = false;
      working = null;
    }
  }

  async function loadProfiles(version: string, loader: string) {
    // La lista de KeroClient se baja una vez por sesión (GitHub, no Supabase); sin ella, solo perfiles.
    const [lib, cl] = await Promise.all([reloadLibrary().catch(() => null), clientList(false).catch(() => null)]);
    const clients = cl ? [...cl.pvp, ...cl.events] : [];
    profiles = joinChoices(version, loader, lib?.profiles ?? [], clients);
    pick = profiles[0]?.id ?? "";
  }
  const own = $derived(profiles.filter((p) => !p.keroclient));
  const kero = $derived(profiles.filter((p) => p.keroclient));

  const join = (r: { invite: string; name: string }) =>
    run(async () => {
      joined = await worldJoin(r.invite, r.name);
      await loadProfiles(joined.version, joined.loader);
      const w = accountWarning(joined);
      if (w) toast.error(w);
    }, t("Conectando con tu amigo… (hasta 20 s)"));

  $effect(() => {
    const r = joinRequest;
    if (r) {
      joinRequest = null;
      void join(r);
    }
  });

  const play = () =>
    run(async () => {
      if (!pick) return;
      await worldPlay(pick);
      toast.ok(t("Abriendo Minecraft… entrarás directo al mundo de tu amigo."));
    });

  const leave = () =>
    run(async () => {
      await worldJoinStop();
      joined = null;
    });

  const host = $derived(worlds.host);
  const lan = $derived(worlds.lan);
  const whoCanJoin = $derived.by(() => {
    const a = host ? parseWorldInvite(host.invite)?.account : null;
    if (a === "tecnistudio") return t("Pueden entrar amigos con cuenta TecniStudio o Microsoft.");
    if (a === "microsoft") return t("Solo pueden entrar amigos con cuenta Microsoft.");
    return null;
  });
</script>

{#if joined || host || lan || busy}
<section class="card world">
  <div class="head">
    <span class="globe"><Icon name="play" size={16} /></span>
    <div class="txt">
      <span class="t">{t("Mundos con amigos")}</span>
      {#if joined}
        <span class="d">{t("Conectado al mundo de tu amigo")} · <b>{joined.version}</b> · {loaderName(joined.loader)}</span>
      {:else if host}
        <span class="d">{t("Compartiendo")} · {lan?.profile} · {lan?.version}</span>
      {:else if lan?.port}
        <span class="d">{t("Tu mundo está abierto en LAN. Invita a tus amigos con 🌍.")}</span>
      {:else if lan}
        <span class="d">{t("Para invitar, abre tu mundo en LAN: Esc → «Abrir en LAN».")}</span>
      {:else if working}
        <span class="d">{working}</span>
      {/if}
    </div>
    <span class="badge warning">{t("Beta")}</span>
  </div>

  {#if joined}
    <div class="block">
      {#if warning}<p class="warn" role="alert">⚠ {warning}</p>{/if}
      {#if profiles.length}
        <div class="line">
          <select bind:value={pick} aria-label={t("Perfil")}>
            {#if kero.length}
              <optgroup label="KeroClient">
                {#each kero as p (p.id)}
                  <option value={p.id}>{p.name} · {loaderName(p.loader)}</option>
                {/each}
              </optgroup>
              {#if own.length}
                <optgroup label={t("Perfiles")}>
                  {#each own as p (p.id)}
                    <option value={p.id}>{p.name} · {loaderName(p.loader)}</option>
                  {/each}
                </optgroup>
              {/if}
            {:else}
              {#each own as p (p.id)}
                <option value={p.id}>{p.name} · {loaderName(p.loader)}</option>
              {/each}
            {/if}
          </select>
          <button class="primary" disabled={busy || !pick} onclick={play}>{t("Jugar y entrar")}</button>
          <button class="ghost" disabled={busy} onclick={leave}>{t("Salir")}</button>
        </div>
        <p class="d small">
          {kero.some((p) => p.id === pick)
            ? t("Si tu amigo juega con KeroClient, elige el mismo cliente.")
            : t("Usa los mismos mods que tu amigo.")}
          <code>{joined.shownAddress}</code>
        </p>
      {:else}
        <p class="d">{t("No tienes un perfil ni un cliente de KeroClient de Minecraft {v}. Crea el perfil en Jugar.").replace("{v}", joined.version)}</p>
        <button class="ghost" disabled={busy} onclick={leave}>{t("Salir")}</button>
      {/if}
    </div>
  {:else if host}
    <div class="block">
      {#each host.guests as g (g.id)}
        <div class="line">
          <span class="name">{g.name}</span>
          <span class="sp"></span>
          <button class="danger" disabled={busy} onclick={() => run(() => kickGuest(g.id))}>{t("Expulsar")}</button>
        </div>
      {:else}
        <p class="d">{t("Nadie ha entrado todavía.")}</p>
      {/each}
      {#if whoCanJoin}<p class="d small">{whoCanJoin}</p>{/if}
      <button class="ghost" disabled={busy} onclick={() => run(stopSharing)}>{t("Dejar de compartir")}</button>
    </div>
  {/if}
</section>
{/if}

<style>
  .world {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-bottom: 14px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .globe {
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    border-radius: 8px;
    color: #22c55e;
    background: color-mix(in srgb, #22c55e 16%, transparent);
  }
  .txt {
    display: flex;
    flex-direction: column;
    flex: 1;
  }
  .t {
    font-weight: 600;
  }
  .d {
    color: var(--text-dim);
    font-size: 13px;
    margin: 0;
  }
  .small {
    font-size: 12px;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: 8px;
    align-items: flex-start;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
  }
  .line select {
    flex: 1;
  }
  .warn {
    margin: 0;
    padding: 8px 10px;
    border-radius: 8px;
    font-size: 13px;
    color: var(--warning);
    background: color-mix(in srgb, var(--warning) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--warning) 35%, transparent);
  }
  .sp {
    flex: 1;
  }
  .name {
    font-weight: 600;
  }
  code {
    user-select: text;
  }
</style>
