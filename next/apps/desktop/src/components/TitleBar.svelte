<script lang="ts">
  // Barra de título propia (solo Windows, D11): arrastrar, doble clic para maximizar, y los botones
  // minimizar, maximizar/restaurar y cerrar. Cerrar pregunta igual que la X nativa si hay un juego
  // o una descarga en marcha.
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import logo from "../assets/kero-logo.png";
  import { windowClose, windowMinimize, windowStartDrag, windowState, windowToggleMaximize } from "../lib/api";

  let maximized = $state(false);
  // Sin foco la barra se atenúa, como las ventanas de Windows.
  let focused = $state(document.hasFocus());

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
    const onFocus = () => (focused = true);
    const onBlur = () => (focused = document.hasFocus());
    window.addEventListener("resize", onResize);
    window.addEventListener("focus", onFocus);
    window.addEventListener("blur", onBlur);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("focus", onFocus);
      window.removeEventListener("blur", onBlur);
    };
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
<div class="titlebar" class:inactive={!focused} onmousedown={down}>
  <div class="name">
    <img src={logo} alt="" width="16" height="16" />
    <span>KeroLauncher</span>
  </div>
  <div class="buttons">
    <button type="button" aria-label={t("Minimizar")} title={t("Minimizar")} onclick={() => void windowMinimize()}>
      <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M.5 5.5h9" /></svg>
    </button>
    <button type="button" aria-label={maximized ? t("Restaurar") : t("Maximizar")} title={maximized ? t("Restaurar") : t("Maximizar")} onclick={toggle}>
      {#if maximized}
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M2.5 2.5V2A1.5 1.5 0 0 1 4 .5h4A1.5 1.5 0 0 1 9.5 2v4A1.5 1.5 0 0 1 8 7.5h-.5" /><rect x=".5" y="2.5" width="7" height="7" rx="1.2" /></svg>
      {:else}
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><rect x=".5" y=".5" width="9" height="9" rx="1.2" /></svg>
      {/if}
    </button>
    <button type="button" class="close" aria-label={t("Cerrar")} title={t("Cerrar")} onclick={() => void windowClose()}>
      <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M.5.5l9 9M9.5.5l-9 9" /></svg>
    </button>
  </div>
</div>

<style>
  .titlebar {
    height: 37px;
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
    gap: 9px;
    padding-left: 12px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text);
    transition: opacity 0.12s;
  }
  .name img {
    border-radius: 4px;
  }
  .inactive .name,
  .inactive .buttons {
    opacity: 0.5;
  }
  /* Al pasar el ratón se ven bien aunque la ventana no tenga el foco. */
  .inactive .buttons:hover {
    opacity: 1;
  }
  .buttons {
    display: flex;
    transition: opacity 0.12s;
  }
  /* min-height: el general de los botones (36 px) no puede mandar aquí, o se salen de la barra. */
  .buttons button {
    width: 46px;
    height: 100%;
    min-height: 0;
    padding: 0;
    border: none;
    border-radius: 0;
    background: transparent;
    color: var(--text-dim);
    display: grid;
    place-items: center;
    box-shadow: none;
    cursor: default;
    transition:
      background 0.12s,
      color 0.12s;
  }
  .titlebar .buttons button:hover {
    background: var(--bg-hover);
    color: var(--text);
  }
  .titlebar .buttons button:active {
    background: var(--border-strong);
  }
  .titlebar .buttons button.close:hover {
    background: #e81123;
    color: #fff;
  }
  .titlebar .buttons button.close:active {
    background: #b80f1d;
  }
  .buttons button:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: -3px;
  }
  /* 10 px justos (el general de los botones los agranda y salen borrosos). */
  .buttons svg {
    width: 10px;
    height: 10px;
    stroke: currentColor;
    stroke-width: 1;
    stroke-linecap: round;
    fill: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .name,
    .buttons,
    .buttons button {
      transition: none;
    }
  }
</style>
