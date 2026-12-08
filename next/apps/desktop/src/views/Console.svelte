<script lang="ts">
  import { t } from "../lib/i18n";
  // Consola de depuración (como Jugar › Consola del WPF): el registro del juego en vivo.
  import { onDestroy } from "svelte";
  import Icon from "../components/Icon.svelte";
  import { consoleRead } from "../lib/api";
  import { toPlayError } from "../lib/play";

  let { visible, compact = false }: { visible: boolean; compact?: boolean } = $props();

  /** Máximo de texto que se guarda en pantalla (lo más viejo se descarta). */
  const KEEP = 400_000;
  let file = $state("");
  let text = $state("");
  let offset = 0;
  let running = $state(false);
  let error = $state<string | null>(null);
  let follow = $state(true);
  let box = $state<HTMLPreElement | null>(null);
  let timer: ReturnType<typeof setInterval> | null = null;

  async function tick() {
    try {
      const c = await consoleRead(file, offset);
      if (c.reset) text = "";
      file = c.file;
      offset = c.next;
      running = c.running;
      if (c.text) {
        text = (text + c.text).slice(-KEEP);
        if (follow) queueMicrotask(() => box && (box.scrollTop = box.scrollHeight));
      }
      error = null;
    } catch (e) {
      error = toPlayError(e).message;
    }
  }

  $effect(() => {
    if (visible) {
      void tick();
      timer ??= setInterval(tick, 700);
    } else if (timer) {
      clearInterval(timer);
      timer = null;
    }
  });
  onDestroy(() => timer && clearInterval(timer));

  function onScroll() {
    if (box) follow = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
  }

  function copy() {
    void navigator.clipboard?.writeText(text).catch(() => {});
  }
</script>

<section class="page" class:compact>
  {#if compact}
    <div class="bar">
      <Icon name="terminal" size={16} />
      <b>{t("Consola")}</b>
      <span class="dim small">
        {#if !file}{t("Juega una partida para ver aquí lo que escribe Minecraft.")}
        {:else if running}{t("En vivo")}{:else}{t("Última partida")}{/if}
      </span>
      <span class="grow"></span>
      <button onclick={copy} disabled={!text}>{t("Copiar")}</button>
      <button onclick={() => (text = "")} disabled={!text}>{t("Limpiar pantalla")}</button>
      {#if !follow}<button onclick={() => { follow = true; box && (box.scrollTop = box.scrollHeight); }}>{t("Ir al final")}</button>{/if}
    </div>
  {:else}
  <header class="page-header">
    <div class="page-icon"><Icon name="terminal" size={20} /></div>
    <div>
      <h1>{t("Consola")}</h1>
      <p class="dim">
        {#if !file}{t("Juega una partida para ver aquí lo que escribe Minecraft.")}
        {:else if running}{t("En vivo")} · <span class="mono">{file}</span>
        {:else}{t("Última partida")} · <span class="mono">{file}</span>{/if}
      </p>
    </div>
  </header>
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  <div class="bar">
    <button onclick={copy} disabled={!text}>{t("Copiar")}</button>
    <button onclick={() => (text = "")} disabled={!text}>{t("Limpiar pantalla")}</button>
    {#if !follow}<button onclick={() => { follow = true; box && (box.scrollTop = box.scrollHeight); }}>{t("Ir al final")}</button>{/if}
  </div>
  {/if}
  <pre class="log" bind:this={box} onscroll={onScroll}>{text}</pre>
</section>

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .compact .log {
    min-height: 120px;
  }
  .compact .bar {
    align-items: center;
    margin-bottom: 8px;
  }
  .grow {
    flex: 1;
  }
  .small {
    font-size: 12px;
  }
  .bar {
    display: flex;
    gap: 8px;
    margin: 0 0 10px;
  }
  .log {
    flex: 1;
    min-height: 240px;
    margin: 0;
    overflow: auto;
    padding: 12px 14px;
    background: #0b0d12;
    border: 1px solid var(--border);
    border-radius: 10px;
    font: 12px/1.45 ui-monospace, Consolas, monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .mono {
    font-family: ui-monospace, Consolas, monospace;
    overflow-wrap: anywhere;
  }
  .err {
    color: var(--danger, #e5534b);
  }
</style>
