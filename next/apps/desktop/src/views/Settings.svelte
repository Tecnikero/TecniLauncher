<script lang="ts">
  import Icon from "../components/Icon.svelte";

  let { onOpenImport }: { onOpenImport: () => void } = $props();

  type Tab = "launcher" | "account";
  let tab = $state<Tab>("launcher");
  const tabs: { id: Tab; label: string }[] = [
    { id: "launcher", label: "Launcher" },
    { id: "account", label: "Cuenta" },
  ];
  const tabEls: Record<Tab, HTMLButtonElement | undefined> = { launcher: undefined, account: undefined };

  // Flechas izquierda/derecha entre pestañas (patrón de pestañas de ARIA).
  function onTabKey(e: KeyboardEvent) {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    e.preventDefault();
    tab = tab === "launcher" ? "account" : "launcher";
    tabEls[tab]?.focus();
  }

  type Row = [title: string, desc: string];
  // Opciones del launcher WPF reagrupadas como en la maqueta aprobada. Aún no se pueden cambiar.
  const launcherGroups: { title: string; rows: Row[] }[] = [
    { title: "Idioma", rows: [["Idioma del launcher", "Español, English y Português (BR)."]] },
    {
      title: "Juego",
      rows: [
        ["Resolución y pantalla completa", "Tamaño con el que se abre Minecraft."],
        ["Ocultar el launcher al jugar", "Vuelve a aparecer al cerrar el juego."],
        ["Mostrar snapshots", "Versiones experimentales y betas."],
      ],
    },
    {
      title: "Contenido",
      rows: [
        ["Fuente preferida", "Dónde se busca primero en Complementos y ModPacks."],
        ["Versión de los mods", "Estable o la más reciente al instalar y actualizar."],
      ],
    },
  ];
  const laterGroups: { title: string; rows: Row[] }[] = [
    {
      title: "Integraciones y privacidad",
      rows: [
        ["Estado en Discord", "Muestra en Discord a qué estás jugando."],
        ["Estadísticas anónimas", "Solo con tu consentimiento."],
      ],
    },
    {
      title: "Avanzado",
      rows: [
        ["Consola de depuración", "Registro del juego en Jugar."],
        ["Actualizaciones", "Comprobación y actualización firmadas de Next."],
      ],
    },
  ];
  const accountRows: Row[] = [
    ["Microsoft", "Inicio de sesión oficial para cuentas premium."],
    ["TecniStudio", "Cuenta de TecniStudio y skins."],
    ["Sin conexión", "Nombre de jugador para jugar sin conexión."],
    ["Skin", "Vista previa y cambio de skin."],
  ];
</script>

<section class="page">
  <header class="page-header">
    <div class="page-icon settings"><Icon name="settings" size={20} /></div>
    <div>
      <h1>Ajustes</h1>
      <p class="dim">Todavía no hay opciones que se puedan cambiar. Desde aquí se abre la importación.</p>
    </div>
  </header>

  <div class="tabs" role="tablist" aria-label="Ajustes">
    {#each tabs as t (t.id)}
      <button
        role="tab"
        id="tab-{t.id}"
        aria-controls="panel-{t.id}"
        aria-selected={tab === t.id}
        tabindex={tab === t.id ? 0 : -1}
        class:active={tab === t.id}
        bind:this={tabEls[t.id]}
        onclick={() => (tab = t.id)}
        onkeydown={onTabKey}>{t.label}</button
      >
    {/each}
  </div>

  {#if tab === "launcher"}
    <div role="tabpanel" id="panel-launcher" aria-labelledby="tab-launcher" class="panel">
      {#snippet group(title: string, rows: Row[])}
        <section class="group">
          <h2 class="label">{title}</h2>
          <div class="card rows">
            {#each rows as [t, d] (t)}
              <div class="row">
                <div class="txt"><div class="t">{t}</div><div class="d">{d}</div></div>
                <span class="badge neutral">Fase posterior</span>
              </div>
            {/each}
          </div>
        </section>
      {/snippet}

      {#each launcherGroups as g (g.title)}{@render group(g.title, g.rows)}{/each}

      <section class="group">
        <h2 class="label">Datos y almacenamiento</h2>
        <div class="card rows">
          <div class="row">
            <div class="txt">
              <div class="t">Importar desde TecniLauncher</div>
              <div class="d">
                Copia perfiles y ajustes del launcher anterior a una carpeta de datos de Next que
                eliges tú. Revisas el plan antes de confirmar; el launcher anterior no se modifica.
              </div>
            </div>
            <button class="primary" onclick={onOpenImport}>Importar…</button>
          </div>
          <div class="row">
            <div class="txt">
              <div class="t">Carpeta de datos de Next</div>
              <div class="d">Por ahora se elige en Jugar cada vez que se abre la app.</div>
            </div>
            <span class="badge neutral">Fase posterior</span>
          </div>
          <div class="row">
            <div class="txt">
              <div class="t">Limpiar caché</div>
              <div class="d">Instaladores antiguos, registros grandes y temporales.</div>
            </div>
            <span class="badge neutral">Fase posterior</span>
          </div>
        </div>
      </section>

      {#each laterGroups as g (g.title)}{@render group(g.title, g.rows)}{/each}
    </div>
  {:else}
    <div role="tabpanel" id="panel-account" aria-labelledby="tab-account" class="panel">
      <p class="dim">
        No hay inicio de sesión en esta versión. Next no lee ni importa sesiones, tokens ni
        contraseñas del launcher anterior.
      </p>
      <div class="card rows">
        {#each accountRows as [t, d] (t)}
          <div class="row">
            <div class="txt"><div class="t">{t}</div><div class="d">{d}</div></div>
            <span class="badge neutral">Fase posterior</span>
          </div>
        {/each}
        <div class="row">
          <div class="txt"><div class="t">Amigos</div><div class="d">Lista de amigos de TecniStudio.</div></div>
          <span class="badge neutral">Próximamente</span>
        </div>
      </div>
    </div>
  {/if}
</section>

<style>
  .tabs {
    display: flex;
    gap: 18px;
    border-bottom: 1px solid var(--border);
  }

  .tabs button {
    background: transparent;
    border-radius: 0;
    border-bottom: 2px solid transparent;
    margin-bottom: -1px;
    padding: 6px 2px 10px;
    color: var(--text-dim);
  }

  .tabs button:hover {
    background: transparent;
    color: var(--text);
  }

  .tabs button.active {
    color: var(--text);
    border-bottom-color: var(--col-settings);
  }

  .panel {
    display: flex;
    flex-direction: column;
    gap: 18px;
    max-width: 820px;
  }

  .label {
    font-size: 11px;
    font-weight: 700;
    color: var(--text-dim);
    margin: 0 0 8px 4px;
  }

  .rows {
    padding: 4px 18px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 20px;
    padding: 14px 0;
  }

  .row + .row {
    border-top: 1px solid var(--border);
  }

  .txt {
    flex: 1;
    min-width: 0;
  }

  .t {
    font-weight: 600;
  }

  .d {
    color: var(--text-dim);
    font-size: 12px;
    margin-top: 3px;
  }
</style>
