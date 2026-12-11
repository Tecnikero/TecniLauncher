<script lang="ts">
  import { loadSysmem, sysmem } from "../lib/sysmem.svelte";
  loadSysmem();
  import { t } from "../lib/i18n";
  // KeroClient: clientes oficiales con todo ya decidido (versión, loader y mods). Como el WPF:
  // pestañas PvP y Eventos, RAM por cliente y un botón que instala, actualiza o juega.
  // El estado de la partida es el mismo que el de Jugar (`play_status`).
  import { onDestroy } from "svelte";
  import { clientList, clientPlay, clientSetPvp, clientSetRam, playCancel, playStatus, playStop, windowGameStarted } from "../lib/api";
  import { errorView, gameOpened, isBusy, progressFraction, statusView, toPlayError, type StatusView } from "../lib/play";
  import type { ClientView, ClientsView, PlayStatus } from "../lib/types";
  import { accounts } from "../lib/accounts.svelte";
  import Icon from "../components/Icon.svelte";

  let { visible }: { visible: boolean } = $props();

  let view = $state<ClientsView | null>(null);
  let loadError = $state<string | null>(null);
  let loading = $state(false);
  let tab = $state<"pvp" | "events">("pvp");
  let selectedPvp = $state<string | null>(null);
  let status = $state<PlayStatus>({ state: "idle" });
  let startError = $state<{ id: string; v: StatusView } | null>(null);
  let timer: ReturnType<typeof setInterval> | null = null;

  const busy = $derived(isBusy(status));
  const pvp = $derived(view?.pvp.find((c) => c.id === selectedPvp) ?? view?.pvp[0] ?? null);
  const shown = $derived(tab === "pvp" ? (pvp ? [pvp] : []) : (view?.events ?? []));

  async function load(refresh: boolean) {
    loading = true;
    loadError = null;
    try {
      view = await clientList(refresh);
      if (selectedPvp === null) selectedPvp = view.selectedPvp;
    } catch (e) {
      loadError = toPlayError(e).message;
    } finally {
      loading = false;
    }
  }

  // Al entrar en la sección y al cambiar de cuenta (los eventos dependen de la cuenta).
  let lastAccount = "";
  $effect(() => {
    const acc = JSON.stringify(accounts.view?.active ?? null) + (accounts.view?.microsoft?.name ?? "") + (accounts.view?.tecnistudio?.name ?? "");
    if (!visible) return;
    if (!view || acc !== lastAccount) {
      lastAccount = acc;
      void load(false);
    }
  });

  async function refresh() {
    const before = status;
    try {
      status = await playStatus();
    } catch {
      // Siguiente ciclo.
    }
    if (isBusy(before) && !isBusy(status)) void load(false);
    if (gameOpened(before, status)) void windowGameStarted().catch(() => {});
    if (!isBusy(status)) stopPolling();
  }
  function startPolling() {
    if (!timer) timer = setInterval(refresh, 400);
  }
  function stopPolling() {
    if (timer) clearInterval(timer);
    timer = null;
  }
  onDestroy(stopPolling);

  $effect(() => {
    if (visible) void refresh().then(() => isBusy(status) && startPolling());
  });

  const key = (c: ClientView) => `keroclient:${c.id}`;

  function buttonText(c: ClientView): string {
    if (status.state !== "idle" && status.profileId === key(c)) {
      if (status.state === "preparing") return status.cancelling ? t("Cancelando…") : t("Preparando…");
      if (status.state === "running") return t("Jugando");
    }
    if (!c.installedVersion) return t("Instalar");
    return c.installedVersion !== c.version ? t("Actualizar") : t("Jugar");
  }

  // «Cerrar» Minecraft: un clic pide confirmar y el segundo cierra.
  let confirmStop = $state(false);
  async function stopGame() {
    if (!confirmStop) {
      confirmStop = true;
      setTimeout(() => (confirmStop = false), 4000);
      return;
    }
    confirmStop = false;
    status = await playStop().catch(() => status);
  }

  async function play(c: ClientView) {
    startError = null;
    try {
      status = await clientPlay(c.id);
      startPolling();
    } catch (e) {
      startError = { id: c.id, v: errorView(toPlayError(e)) };
    }
  }

  async function setRam(c: ClientView, gb: number) {
    c.ramGb = gb;
    try {
      await clientSetRam(c.id, gb);
    } catch (e) {
      startError = { id: c.id, v: errorView(toPlayError(e)) };
    }
  }

  function info(c: ClientView): StatusView | null {
    if (startError?.id === c.id) return startError.v;
    const s = statusView(status, key(c));
    // Otro cliente o perfil en marcha: solo lo dice el botón desactivado.
    return status.state !== "idle" && status.profileId !== key(c) ? null : s;
  }
</script>

<div class="page">
  <header class="page-header">
    <div class="page-icon client"><Icon name="bolt" size={20} /></div>
    <div class="page-title">
      <h1>{t("KeroClient")}</h1>
      <p class="sub">{t("Clientes oficiales listos para jugar: versión, loader y mods ya elegidos.")}</p>
    </div>
    <div class="actions">
      <button class="secondary" onclick={() => load(true)} disabled={loading} title={t("Volver a descargar la lista")}>
        <Icon name="refresh" size={16} /> {t("Actualizar lista")}
      </button>
    </div>
  </header>

  <div class="segmented tabs" role="tablist">
    <button class="dot" style="--c: var(--col-client)" role="tab" aria-selected={tab === "pvp"} onclick={() => (tab = "pvp")}>{t("PvP")}</button>
    <button class="dot" style="--c: var(--col-profiles)" role="tab" aria-selected={tab === "events"} onclick={() => (tab = "events")}>
      {t("Eventos")}{view ? ` (${view.events.length})` : ""}
    </button>
  </div>

  {#if loadError}
    <p class="err" role="alert">{loadError}</p>
  {:else if !view}
    <p class="d">{loading ? t("Cargando la lista…") : ""}</p>
  {:else}
    {#if tab === "pvp" && view.pvp.length > 1}
      <label class="pick">
        <span class="field-label">{t("Versión")}</span>
        <select bind:value={selectedPvp} onchange={() => selectedPvp && void clientSetPvp(selectedPvp).catch(() => {})}>
          {#each view.pvp as c (c.id)}
            <option value={c.id} selected={c.id === pvp?.id}>{c.name}</option>
          {/each}
        </select>
      </label>
    {/if}
    {#if shown.length === 0}
      <p class="d">
        {tab === "pvp" ? t("No hay clientes PvP ahora mismo.") : t("No hay eventos disponibles para tu cuenta.")}
      </p>
    {/if}
    {#each shown as c (c.id)}
      {@const st = info(c)}
      {@const mine = status.state !== "idle" && status.profileId === key(c)}
      <article class="card client">
        <div class="top">
          <span class="icon" aria-hidden="true">{c.icon}</span>
          <div class="title">
            <h2>{c.name}</h2>
            <div class="d">
              Minecraft {c.minecraftVersion} · {c.loader} · {c.version}
              {#if c.installedVersion && c.installedVersion !== c.version}
                · <b class="upd">{t("Actualización disponible")}</b>
              {:else if c.installedVersion}
                · {t("Instalado")}
              {/if}
            </div>
          </div>
          {#if mine && status.state === "running"}
            <button class="tinted play" style="--c: var(--danger)" onclick={stopGame}>
              {confirmStop ? t("¿CERRAR?") : t("Cerrar")}
            </button>
          {:else}
            <button
              class="tinted play"
              style="--c: var(--col-client)"
              onclick={() => play(c)}
              disabled={busy}
            >
              {buttonText(c)}
            </button>
          {/if}
        </div>
        {#if c.description}<p class="desc">{c.description}</p>{/if}
        {#if c.mods.length}
          <div class="tags">{#each c.mods as m}<span>{m}</span>{/each}</div>
        {/if}
        <label class="ram">
          {t("RAM:")} <b>{c.ramGb} GB</b>
          <input
            type="range"
            min="1"
            max={Math.min(16, Math.max(1, Math.floor((sysmem.totalMb ?? 16384) / 512) / 2))}
            step="0.5"
            value={c.ramGb}
            disabled={busy && mine}
            onchange={(e) => setRam(c, Number((e.target as HTMLInputElement).value))}
          />
        </label>
        {#if st}
          <div class="status {st.tone}" role="status">
            <b>{st.title}</b>
            {#if st.detail}<div>{st.detail}</div>{/if}
            {#if mine && status.state === "preparing"}
              {@const f = progressFraction(status.progress)}
              <progress max="1" value={f ?? undefined}></progress>
              <button class="secondary" onclick={() => playCancel().then((s) => (status = s))} disabled={status.cancelling}>
                {t("Cancelar")}
              </button>
            {/if}
            {#each st.steps as s}<div>· {s}</div>{/each}
            {#if st.lines.length}<pre>{st.lines.join("\n")}</pre>{/if}
          </div>
        {/if}
      </article>
    {/each}
  {/if}
</div>

<style>
  .page {
    max-width: 920px;
  }
  .d {
    color: var(--text-dim);
    font-size: 13px;
    margin: 0;
  }
  .tabs {
    align-self: flex-start;
  }
  .pick {
    display: flex;
    flex-direction: column;
    max-width: 320px;
  }
  .client {
    padding: 18px;
    display: grid;
    gap: 12px;
    border-radius: 14px;
    transition: border-color 0.12s;
  }
  .client:hover {
    border-color: color-mix(in srgb, var(--col-client) 45%, transparent);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .icon {
    font-size: 26px;
    width: 52px;
    height: 52px;
    display: grid;
    place-items: center;
    border-radius: 12px;
    background: color-mix(in srgb, var(--col-client) 14%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--col-client) 30%, transparent);
    flex: none;
  }
  .title {
    flex: 1;
    min-width: 0;
  }
  h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 700;
  }
  .play {
    min-height: 40px;
    min-width: 130px;
    font-weight: 700;
  }
  .upd {
    color: var(--warning);
  }
  .desc {
    margin: 0;
    color: var(--text-dim);
    font-size: 13px;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .tags span {
    font-size: 11px;
    font-weight: 700;
    padding: 2px 8px;
    border-radius: 5px;
    background: color-mix(in srgb, var(--col-mods) 15%, transparent);
    color: #b79bff;
  }
  .ram {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 13px;
    color: var(--text-dim);
  }
  .ram b {
    color: var(--text);
  }
  .ram input {
    flex: 1;
    max-width: 320px;
    accent-color: var(--col-client);
  }
  .status {
    display: grid;
    gap: 6px;
    font-size: 13px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--bg-card-alt);
  }
  .status.error {
    color: var(--danger);
  }
  .status progress {
    width: 100%;
    accent-color: var(--col-client);
  }
  .status button {
    justify-self: start;
  }
  pre {
    font-size: 11px;
    white-space: pre-wrap;
    margin: 0;
  }
  .err {
    color: var(--danger);
  }
</style>
