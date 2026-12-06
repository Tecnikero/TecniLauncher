<script lang="ts">
  // Barra de Jugar: nombre offline, JUGAR, avance de la descarga, cancelar y errores.
  // El estado vive en Rust (`play_status`) y se consulta cada poco mientras hay algo en marcha:
  // la app no concede permisos de eventos.
  import { onDestroy, onMount } from "svelte";
  import { playCancel, playStart, playStatus } from "../lib/api";
  import {
    errorView,
    initialPlayerName,
    isBusy,
    playDisabledReason,
    playerNameError,
    progressFraction,
    statusProfile,
    statusView,
    toPlayError,
    type StatusView,
  } from "../lib/play";
  import type { LibraryProfile, PlayStatus } from "../lib/types";
  import Icon from "./Icon.svelte";

  let { profile, savedName }: { profile: LibraryProfile; savedName: string | null } = $props();

  let status = $state<PlayStatus>({ state: "idle" });
  let name = $state("");
  let startError = $state<StatusView | null>(null);
  let sending = $state(false);
  let nameTouched = $state(false);
  let timer: ReturnType<typeof setInterval> | null = null;

  const blocked = $derived(profile.playBlock);
  const mine = $derived(statusProfile(status) === profile.id);
  const preparing = $derived(status.state === "preparing" && mine);
  const running = $derived(status.state === "running" && mine);
  const reason = $derived(playDisabledReason(profile, status, name));
  const nameError = $derived(nameTouched ? playerNameError(name) : null);
  const shown = $derived(startError ?? statusView(status, profile.id));
  const fraction = $derived(
    status.state === "preparing" && mine ? progressFraction(status.progress) : null,
  );

  async function refresh() {
    try {
      status = await playStatus();
    } catch {
      // Se reintenta en el siguiente ciclo.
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
    await refresh();
    if (isBusy(status)) startPolling();
  });
  onDestroy(stopPolling);

  // Propone el nombre guardado en Next (al abrir otra carpeta, el de esa carpeta).
  $effect(() => {
    name = initialPlayerName(savedName);
  });

  // Al cambiar de perfil se olvida el error del intento anterior.
  $effect(() => {
    void profile.id;
    startError = null;
  });

  async function play() {
    nameTouched = true;
    if (reason || sending || preparing || running) return;
    sending = true;
    startError = null;
    try {
      status = await playStart(profile.id, name.trim());
      startPolling();
    } catch (e) {
      startError = errorView(toPlayError(e));
    } finally {
      sending = false;
    }
  }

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
      <div class="t">No se puede jugar este perfil desde Next todavía</div>
      <p class="s">{blocked.message}</p>
    {:else}
      <div class="account">
        <label for="offline-name">Nombre offline</label>
        <input
          id="offline-name"
          bind:value={name}
          oninput={() => (nameTouched = true)}
          maxlength="16"
          autocomplete="off"
          spellcheck="false"
          disabled={preparing || running}
          aria-invalid={nameError ? "true" : undefined}
          aria-describedby="offline-note{nameError ? ' offline-err' : ''}"
        />
        <span class="badge neutral">Sin cuenta · modo offline</span>
      </div>
      {#if nameError}<p id="offline-err" class="ferr">{nameError}</p>{/if}
      <p id="offline-note" class="s">
        No es una cuenta de Minecraft oficial: sirve para un solo jugador y servidores en modo offline.
        Los servidores que exigen cuenta oficial no te dejarán entrar. Tu identidad (UUID) es la
        misma que en el launcher anterior con este nombre. El nombre no se guarda.
      </p>
    {/if}

    {#if shown}
      <div class="status {shown.tone}" role={shown.tone === "error" ? "alert" : "status"}>
        <div class="st">{shown.title}</div>
        {#if shown.detail}<p class="sd">{shown.detail}</p>{/if}
        {#if preparing}
          {#if fraction === null}
            <progress aria-label="Preparando Minecraft"></progress>
          {:else}
            <progress aria-label="Preparando Minecraft" value={fraction} max="1"></progress>
          {/if}
        {/if}
        {#if shown.steps.length}
          <ol class="steps">
            {#each shown.steps as step}<li>{step}</li>{/each}
          </ol>
        {/if}
        {#if shown.lines.length}
          <details>
            <summary>Últimas líneas del juego</summary>
            <pre>{shown.lines.join("\n")}</pre>
          </details>
        {/if}
      </div>
    {/if}

    <p id="later-note" class="s">
      Por ahora solo se juega Vanilla con perfiles creados en Next. Los perfiles importados y los de
      Fabric, Forge, NeoForge o Quilt se siguen jugando desde el launcher actual. Abrir carpetas y
      eliminar llegarán en fases posteriores.
    </p>
    <p id="code-note" class="s">
      «Usar código» y «Compartir» (códigos de instancia) están planificados. Son distintos de
      «Importar desde TecniLauncher», que trae perfiles de este equipo.
    </p>
  </div>

  <div class="actions">
    {#if preparing}
      <button class="cancel" onclick={cancel} disabled={status.state === "preparing" && status.cancelling}>
        Cancelar
      </button>
    {/if}
    <button
      class="play-btn"
      onclick={play}
      aria-disabled={reason || sending || preparing || running ? "true" : undefined}
      aria-describedby={blocked ? "later-note" : "offline-note"}
      title={reason ?? (running ? "Minecraft ya está abierto" : "Descarga lo que falte y abre Minecraft")}
    >
      <Icon name="play" size={18} />
      {#if preparing}PREPARANDO…{:else if running}EN JUEGO{:else}JUGAR{/if}
    </button>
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

  label {
    font-weight: 600;
    font-size: 13px;
  }

  input {
    font: inherit;
    color: var(--text);
    height: 34px;
    width: 170px;
    padding: 0 10px;
    border-radius: 9px;
    border: 1px solid var(--border-strong);
    background: var(--bg-card);
  }

  input[aria-invalid="true"] {
    border-color: var(--danger);
  }

  input:disabled {
    opacity: 0.55;
  }

  .ferr {
    color: var(--danger);
    font-size: 12px;
    margin: 0;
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
