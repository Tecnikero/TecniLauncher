<script lang="ts">
  import logo from "./assets/kero-logo.png";
  import Library from "./views/Library.svelte";
  import ImportPreview from "./views/ImportPreview.svelte";
  import Settings from "./views/Settings.svelte";

  type Section = "library" | "import" | "settings";

  const nav: { id: Section; label: string; hint: string }[] = [
    { id: "library", label: "Biblioteca", hint: "Perfiles de Next" },
    { id: "import", label: "Importar perfiles", hint: "Vista previa del launcher antiguo" },
    { id: "settings", label: "Ajustes", hint: "Launcher y cuenta" },
  ];

  let section = $state<Section>("library");
</script>

<div class="shell">
  <aside class="sidebar">
    <div class="brand">
      <img src={logo} alt="" width="40" height="40" />
      <div>
        <div class="brand-name">KeroLauncher</div>
        <div class="brand-sub">Next · vista previa técnica</div>
      </div>
    </div>

    <nav aria-label="Secciones">
      {#each nav as item (item.id)}
        <button
          class="nav-item"
          class:active={section === item.id}
          aria-current={section === item.id ? "page" : undefined}
          onclick={() => (section = item.id)}
        >
          <span class="nav-label">{item.label}</span>
          <span class="nav-hint">{item.hint}</span>
        </button>
      {/each}
    </nav>

    <p class="sidebar-foot faint">
      Modo solo lectura. El launcher estable sigue siendo TecniLauncher (WPF).
    </p>
  </aside>

  <main class="content">
    <!-- Las tres vistas se mantienen montadas para conservar lo cargado al cambiar de sección. -->
    <div hidden={section !== "library"}><Library /></div>
    <div hidden={section !== "import"}><ImportPreview /></div>
    <div hidden={section !== "settings"}><Settings /></div>
  </main>
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: 248px 1fr;
    height: 100%;
  }

  .sidebar {
    background: var(--bg-sidebar);
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    padding: 20px 14px;
    gap: 24px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 6px;
  }

  .brand-name {
    font-weight: 700;
    font-size: 16px;
  }

  .brand-sub {
    font-size: 12px;
    color: var(--accent-hover);
  }

  nav {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .nav-item {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
    text-align: left;
    border: 1px solid transparent;
    background: transparent;
    padding: 9px 12px;
  }

  .nav-item.active {
    background: var(--accent-dim);
    border-color: rgba(91, 140, 255, 0.35);
  }

  .nav-label {
    font-weight: 600;
  }

  .nav-hint {
    font-size: 12px;
    color: var(--text-faint);
  }

  .sidebar-foot {
    margin-top: auto;
    font-size: 12px;
    padding: 0 6px;
  }

  .content {
    overflow-y: auto;
  }
</style>
