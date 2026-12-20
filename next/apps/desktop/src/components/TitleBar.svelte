<script lang="ts">
  // Barra de título propia (solo Windows, D11): arrastrar, doble clic para maximizar, y los botones
  // minimizar, maximizar/restaurar y cerrar. Cerrar pregunta igual que la X nativa si hay un juego
  // o una descarga en marcha.
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import logo from "../assets/kero-logo.png";
  import { windowClose, windowMinimize, windowStartDrag, windowState, windowToggleMaximize } from "../lib/api";

  let maximized = $state(false);

  async function refresh() {
    maximized = (await windowState().catch(() => null))?.maximized ?? maximized;
  }

  onMount(() => {
    void refresh();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const onResize = () => {
      clearTimeout(timer);
      timer = setTimeout(() => void refresh(), 120);
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  });

  async function toggle() {
    maximized = await windowToggleMaximize().catch(() => maximized);
  }

  function down(e: MouseEvent) {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
    if (e.detail === 2) void toggle();
    else void windowStartDrag().catch(() => {});
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="titlebar" onmousedown={down}>
  <div class="name">
    <img src={logo} alt="" width="16" height="16" />
    <span>KeroLauncher</span>
  </div>
  <div class="buttons">
    <button type="button" aria-label={t("Minimizar")} title={t("Minimizar")} onclick={() => void windowMinimize()}>
      <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M0 5h10" /></svg>
    </button>
    <button type="button" aria-label={maximized ? t("Restaurar") : t("Maximizar")} title={maximized ? t("Restaurar") : t("Maximizar")} onclick={toggle}>
      {#if maximized}
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M2.5 2.5V.5h7v7h-2M.5 2.5h7v7h-7z" /></svg>
      {:else}
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M.5.5h9v9h-9z" /></svg>
      {/if}
    </button>
    <button type="button" class="close" aria-label={t("Cerrar")} title={t("Cerrar")} onclick={() => void windowClose()}>
      <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M0 0l10 10M10 0L0 10" /></svg>
    </button>
  </div>
</div>

<style>
  .titlebar {
    height: 32px;
    flex: none;
    display: flex;
    align-items: stretch;
    justify-content: space-between;
    background: var(--bg-sidebar);
    border-bottom: 1px solid var(--border);
    user-select: none;
    -webkit-user-select: none;
    position: relative;
    z-index: 1000;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-left: 12px;
    font-size: 12px;
    color: var(--text-dim);
  }
  .name img {
    border-radius: 4px;
  }
  .buttons {
    display: flex;
  }
  .buttons button {
    width: 46px;
    height: 100%;
    padding: 0;
    border: none;
    border-radius: 0;
    background: transparent;
    color: var(--text);
    display: grid;
    place-items: center;
    box-shadow: none;
  }
  .buttons button:hover {
    background: rgba(127, 127, 127, 0.18);
  }
  .buttons button.close:hover {
    background: #e81123;
    color: #fff;
  }
  svg {
    stroke: currentColor;
    stroke-width: 1;
    fill: none;
    shape-rendering: crispEdges;
  }
</style>
