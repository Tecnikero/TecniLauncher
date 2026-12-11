<script lang="ts">
  import { toast } from "../lib/toast.svelte";
  import { t } from "../lib/i18n";
  // Barra de Jugar: nombre offline guardado, JUGAR, avance de la descarga, cancelar y errores.
  // El estado vive en Rust (`play_status`) y se consulta cada poco mientras hay algo en marcha:
  // la app no concede permisos de eventos. Al abrirse la ventana del juego y al cerrarse,
  // Jugar vuelve a leer la carpeta (último jugado y tiempo de juego).
  import { onDestroy, onMount } from "svelte";
  import { playCancel, playStart, playStatus, playStop, windowGameStarted } from "../lib/api";
  import {
    errorView,
    gameOpened,
    isBusy,
    needsReload,
    playDisabledReason,
    progressFraction,
    statusProfile,
    statusView,
    toPlayError,
    usableName,
    type StatusView,
  } from "../lib/play";
  import type { LibraryProfile, LibraryView, PlayStatus } from "../lib/types";
  import { accounts, activeAccount, loadAccounts } from "../lib/accounts.svelte";
  import Icon from "./Icon.svelte";
  import OfflineName from "./OfflineName.svelte";

  let {
    profile,
    library,
    onLibrary,
    onReload,
  }: {
    profile: LibraryProfile;
    library: LibraryView;
    /** La carpeta releída tras guardar el nombre. */
    onLibrary: (view: LibraryView) => void;
    /** Volver a leer la carpeta (último jugado y tiempo cambiaron). */
    onReload: () => void;
  } = $props();

  let status = $state<PlayStatus>({ state: "idle" });
  let startError = $state<StatusView | null>(null);
  let sending = $state(false);
  let timer: ReturnType<typeof setInterval> | null = null;

  const name = $derived(usableName(library.offlineName));
  const blocked = $derived(profile.playBlock);
  const mine = $derived(statusProfile(status) === profile.id);
  const preparing = $derived(status.state === "preparing" && mine);
  const running = $derived(status.state === "running" && mine);
  const account = $derived(activeAccount(accounts.view));
  const reason = $derived(playDisabledReason(profile, status, library.offlineName, !!account));
  const shown = $derived(startError ?? statusView(status, profile.id));
  const fraction = $derived(
    status.state === "preparing" && mine ? progressFraction(status.progress) : null,
  );

  async function refresh() {
    const before = status;
    try {
      status = await playStatus();
    } catch {
      // Se reintenta en el siguiente ciclo.
    }
    if (needsReload(before, status)) onReload();
    if (gameOpened(before, status)) void windowGameStarted().catch(() => {});
    // Si el juego falla, también una alerta (por si se está en otra sección).
    if (before.state !== status.state && (status.state === "exited" || status.state === "failed")) {
      const v = statusView(status, status.profileId);
      if (v?.tone === "error") toast.error(v.title);
    }
    if (!isBusy(status)) stopPolling();
  }

  function startPolling() {
    if (!timer) timer = setInterval(refresh, 400);
  }

  function stopPolling() {
    if (timer) clearInterval(timer);
    timer = null;
  }

  onMount(async () => {
    if (!accounts.view) void loadAccounts();
    await refresh();
    if (isBusy(status)) startPolling();
  });
  onDestroy(stopPolling);

  // Al cambiar de perfil se olvida el error del intento anterior.
  $effect(() => {
    void profile.id;
    startError = null;
  });

  async function play() {
    if (reason || sending || preparing || running) return;
    sending = true;
    startError = null;
    try {
      status = await playStart(profile.id);
      startPolling();
    } catch (e) {
      startError = errorView(toPlayError(e));
    } finally {
      sending = false;
    }
  }

  // «Cerrar»: el primer clic pide confirmar (se pierde lo no guardado), el segundo cierra.
  let confirmStop = $state(false);
  let stopTimer: ReturnType<typeof setTimeout> | null = null;
  async function stop() {
    if (!confirmStop) {
      confirmStop = true;
      stopTimer = setTimeout(() => (confirmStop = false), 4000);
      return;
    }
    if (stopTimer) clearTimeout(stopTimer);
    confirmStop = false;
    try {
      status = await playStop();
    } catch {
      // El siguiente `play_status` lo dirá.
    }
  }
  $effect(() => {
    if (!running) confirmStop = false;
  });

  async function cancel() {
    try {
      status = await playCancel();
    } catch {
      // El siguiente `play_status` lo dirá.
    }
  }
</script>

<div class="card launch" aria-busy={preparing}>
  <div class="state">
    {#if blocked}
      <div class="t">{t("Este perfil no se puede jugar")}</div>
      <p class="s">{blocked.message}</p>
    {:else if account}
      <div class="account">
        <span class="who">{t("Jugarás como")} <b>{account.name}</b></span>
        <span class="badge accent">{account.label}</span>
        <span class="s">{t("Cámbiala en Ajustes › Cuenta.")}</span>
      </div>
    {:else if name}
      <div class="account">
        <span class="who">{t("Jugarás como")} <b>{name}</b></span>
        <span class="badge neutral">{t("Sin cuenta · modo offline")}</span>
        <span class="s">{t("Cámbialo en Ajustes › Cuenta.")}</span>
      </div>
      <p id="offline-note" class="s">
        {t("Modo offline: solo servidores sin cuenta oficial.")}
      </p>
    {:else}
      <OfflineName {library} onSaved={onLibrary} idPrefix="bar" compact />
      <p id="offline-note" class="s">
        {t("Modo offline: con el mismo nombre conservas tu identidad.")}
      </p>
    {/if}

    {#if shown}
      <div class="status {shown.tone}" role={shown.tone === "error" ? "alert" : "status"}>
        <div class="st">{shown.title}</div>
        {#if shown.detail}<p class="sd">{shown.detail}</p>{/if}
        {#if preparing}
          {#if fraction === null}
            <progress aria-label={t("Preparando Minecraft")}></progress>
          {:else}
            <progress aria-label={t("Preparando Minecraft")} value={fraction} max="1"></progress>
          {/if}
        {/if}
        {#if shown.steps.length}
          <ol class="steps">
            {#each shown.steps as step}<li>{step}</li>{/each}
          </ol>
        {/if}
        {#if shown.lines.length}
          <details>
            <summary>{t("Últimas líneas del juego")}</summary>
            <pre>{shown.lines.join("\n")}</pre>
          </details>
        {/if}
      </div>
    {/if}

  </div>

  <div class="actions">
    {#if preparing}
      <button class="cancel" onclick={cancel} disabled={status.state === "preparing" && status.cancelling}>
        {t("Cancelar")}
      </button>
    {/if}
    {#if running}
      <button class="play-btn stop" class:confirm={confirmStop} onclick={stop} title={t("Cierra Minecraft")}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="5" y="5" width="14" height="14" rx="2" /></svg>
        {confirmStop ? t("¿CERRAR?") : t("CERRAR")}
      </button>
    {:else}
      <button
        class="play-btn"
        onclick={play}
        aria-disabled={reason || sending || preparing ? "true" : undefined}
        aria-describedby={blocked ? undefined : "offline-note"}
        title={reason ?? t("Descarga lo que falte y abre Minecraft")}
      >
        <Icon name="play" size={18} />
        {#if preparing}{t("PREPARANDO…")}{:else}{t("JUGAR")}{/if}
      </button>
    {/if}
  </div>
</div>

<style>
  .launch {
    display: flex;
    align-items: flex-start;
    gap: 18px;
    padding: 14px 16px;
    margin-top: auto;
  }

  .state {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .t {
    font-weight: 600;
  }

  .s {
    color: var(--text-dim);
    font-size: 12px;
    margin: 0;
  }

  .account {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .who {
    font-size: 13px;
  }

  .status {
    border-radius: 10px;
    padding: 10px 12px;
    border: 1px solid var(--border-strong);
    background: var(--bg-card-alt);
  }

  .status.ok {
    border-color: rgba(34, 197, 94, 0.4);
    background: var(--success-dim);
  }

  .status.warn {
    border-color: rgba(245, 165, 36, 0.4);
    background: var(--warning-dim);
  }

  .status.error {
    border-color: rgba(240, 82, 82, 0.4);
    background: var(--danger-dim);
  }

  .st {
    font-weight: 600;
  }

  .sd {
    margin: 4px 0 0;
    color: var(--text-dim);
    font-size: 12px;
    overflow-wrap: anywhere;
  }

  progress {
    width: 100%;
    height: 8px;
    margin-top: 8px;
    accent-color: var(--accent);
  }

  .steps {
    margin: 6px 0 0;
    padding-left: 20px;
    font-size: 12px;
  }

  pre {
    margin: 6px 0 0;
    max-height: 160px;
    overflow: auto;
    font-size: 11px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    flex-direction: column;
    gap: 8px;
    align-items: stretch;
  }

  .play-btn {
    height: 52px;
    min-width: 180px;
    padding: 0 26px;
    border-radius: 12px;
    background: var(--accent);
    color: #fff;
    font-size: 18px;
    font-weight: 700;
    letter-spacing: 0.02em;
  }

  .play-btn.stop {
    background: color-mix(in srgb, var(--danger) 18%, transparent);
    color: var(--danger);
    border: 1px solid color-mix(in srgb, var(--danger) 45%, transparent);
  }
  .play-btn.stop.confirm {
    background: var(--danger);
    color: #fff;
  }

  .play-btn[aria-disabled="true"] {
    opacity: 0.45;
  }

  @media (max-width: 999px) {
    .play-btn {
      min-width: 0;
      padding: 0 20px;
    }
  }

  @media (max-height: 600px) {
    .launch {
      padding: 10px 14px;
    }

    .play-btn {
      height: 44px;
    }
  }
</style>
