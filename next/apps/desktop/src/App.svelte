<script lang="ts">
  import logo from "./assets/kero-logo.png";
  import Icon, { type IconName } from "./components/Icon.svelte";
  import Play from "./views/Play.svelte";
  import Settings from "./views/Settings.svelte";
  import ImportWizard from "./components/ImportWizard.svelte";
  import type { LibraryChoice } from "./lib/types";

  type Section = "play" | "settings";

  // Secciones del WPF que Next todavía no tiene: visibles, sin poder pulsarse, con explicación.
  const later: { label: string; icon: IconName; tone: string; tag?: string }[] = [
    { label: "Complementos", icon: "mods", tone: "mods" },
    { label: "ModPacks", icon: "pack", tone: "modpacks" },
    { label: "KeroClient", icon: "bolt", tone: "client" },
    { label: "Amigos", icon: "friends", tone: "friends", tag: "Próximamente" },
  ];

  let section = $state<Section>("play");
  const inSettings = $derived(section === "settings");
  // El asistente de importación se abre desde Ajustes › Launcher, encima de la app.
  let wizardOpen = $state(false);
  let play = $state<ReturnType<typeof Play> | null>(null);

  function showImported(choice: LibraryChoice) {
    wizardOpen = false;
    play?.show(choice);
    section = "play";
  }
</script>

<div class="shell" inert={wizardOpen}>
  <aside class="sidebar">
    <div class="brand">
      <img src={logo} alt="" width="36" height="36" />
      <div class="brand-text">
        <div class="word">Kero<b>Launcher</b></div>
        <div class="sub">Next · by TecniStudio</div>
      </div>
    </div>

    <nav class="nav" aria-label="Secciones">
      <button
        class="item play"
        aria-current={section === "play" ? "page" : undefined}
        title="Jugar"
        onclick={() => (section = "play")}
      >
        <span class="ico"><Icon name="play" /></span><span class="lbl">Jugar</span>
      </button>
      {#each later as item (item.label)}
        <button
          class="item {item.tone}"
          aria-disabled="true"
          title="{item.label}: llega en una fase posterior"
          aria-label="{item.label}, no disponible todavía"
        >
          <span class="ico"><Icon name={item.icon} /></span><span class="lbl">{item.label}</span>
          {#if item.tag}<span class="tag-soon">{item.tag}</span>{/if}
        </button>
      {/each}
      <p class="later-note">Complementos, ModPacks y KeroClient llegan en fases posteriores.</p>
      <hr />
      <button
        class="item settings"
        aria-current={inSettings ? "page" : undefined}
        title="Ajustes"
        onclick={() => (section = "settings")}
      >
        <span class="ico"><Icon name="settings" /></span><span class="lbl">Ajustes</span>
      </button>
    </nav>

    <div class="foot">
      <div class="account" title="Las cuentas llegan en una fase posterior.">
        <span class="avatar"><Icon name="user" size={16} /></span>
        <span class="who"><span>Sin cuenta</span><span class="faint">Solo lectura</span></span>
      </div>
    </div>
  </aside>

  <main class="content">
    <!-- Las vistas se mantienen montadas para conservar lo cargado al cambiar de sección. -->
    <div class="view" hidden={section !== "play"}><Play bind:this={play} /></div>
    <div class="view" hidden={section !== "settings"}>
      <Settings onOpenImport={() => (wizardOpen = true)} />
    </div>
  </main>
</div>

{#if wizardOpen}
  <ImportWizard onClose={() => (wizardOpen = false)} onOpenInPlay={showImported} />
{/if}

<style>
  .shell {
    display: grid;
    grid-template-columns: 236px 1fr;
    height: 100%;
  }

  .sidebar {
    background: var(--bg-sidebar);
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 22px 20px 18px;
  }

  .brand img {
    border-radius: 9px;
    flex: none;
  }

  .word {
    font-weight: 800;
    font-size: 17px;
    letter-spacing: -0.01em;
  }

  .word b {
    color: var(--accent);
    font-weight: 800;
  }

  .sub {
    color: var(--text-faint);
    font-size: 11px;
    margin-top: 2px;
  }

  .nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 12px;
  }

  .nav hr {
    border: 0;
    border-top: 1px solid var(--border);
    margin: 8px;
  }

  .item {
    justify-content: flex-start;
    gap: 12px;
    min-height: 44px;
    padding: 0 10px;
    border-radius: 10px;
    background: transparent;
    color: var(--text-dim);
    position: relative;
    text-align: left;
  }

  .item .ico {
    width: 30px;
    height: 30px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    flex: none;
  }

  .item .lbl {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Color de cada sección (D13). */
  .play .ico {
    background: rgba(91, 140, 255, 0.15);
    color: var(--col-play);
  }
  .mods .ico {
    background: rgba(160, 124, 255, 0.15);
    color: var(--col-mods);
  }
  .modpacks .ico {
    background: rgba(46, 196, 182, 0.15);
    color: var(--col-modpacks);
  }
  .client .ico {
    background: rgba(244, 114, 182, 0.15);
    color: var(--col-client);
  }
  .friends .ico {
    background: var(--bg-card);
    color: var(--text-faint);
  }
  .settings .ico {
    background: rgba(148, 163, 184, 0.15);
    color: var(--col-settings);
  }

  .item[aria-current="page"] {
    background: var(--bg-card-alt);
    color: var(--text);
  }

  .item[aria-current="page"]::before {
    content: "";
    position: absolute;
    left: -12px;
    top: 10px;
    bottom: 10px;
    width: 3px;
    border-radius: 0 3px 3px 0;
    background: var(--accent);
  }

  .item.settings[aria-current="page"]::before {
    background: var(--col-settings);
  }

  .item[aria-disabled="true"] {
    opacity: 1;
    color: var(--text-faint);
  }

  .item[aria-disabled="true"] .ico {
    opacity: 0.6;
  }

  .later-note {
    margin: 6px 10px 0;
    font-size: 11px;
    color: var(--text-faint);
    line-height: 1.4;
  }

  .tag-soon {
    font-size: 10px;
    font-weight: 700;
    color: var(--text-faint);
    border: 1px solid var(--border-strong);
    border-radius: 5px;
    padding: 1px 5px;
  }

  .foot {
    margin-top: auto;
    padding: 12px;
  }

  .account {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px;
    border-radius: 12px;
    background: var(--bg-card);
    border: 1px solid var(--border);
  }

  .avatar {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    background: var(--bg-card-alt);
    color: var(--text-faint);
    display: grid;
    place-items: center;
    flex: none;
  }

  .who {
    display: flex;
    flex-direction: column;
    font-weight: 600;
    min-width: 0;
  }

  .who .faint {
    font-weight: 400;
    font-size: 11px;
  }

  .content {
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  /* D14: si la ventana es más pequeña que el contenido, se desplaza en vez de reducirse. */
  .view {
    height: 100%;
    overflow-y: auto;
  }

  .view[hidden] {
    display: none;
  }

  /* Ventana estrecha: barra lateral solo con iconos (el nombre queda en la descripción). */
  @media (max-width: 999px) {
    .shell {
      grid-template-columns: 72px 1fr;
    }

    .brand {
      justify-content: center;
      padding: 18px 0 14px;
    }

    .brand-text,
    .later-note,
    .lbl,
    .tag-soon,
    .who {
      display: none;
    }

    .nav {
      padding: 4px 10px;
    }

    .item {
      justify-content: center;
      padding: 0;
    }

    .item[aria-current="page"]::before {
      left: -10px;
    }

    .foot {
      padding: 10px;
    }

    .account {
      justify-content: center;
      padding: 8px 0;
    }
  }

  @media (max-height: 600px) {
    .brand {
      padding-top: 12px;
      padding-bottom: 8px;
    }

    .item {
      min-height: 38px;
    }
  }
</style>
