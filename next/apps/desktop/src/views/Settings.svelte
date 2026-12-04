<script lang="ts">
  type Tab = "launcher" | "account";
  let tab = $state<Tab>("launcher");

  const launcherItems = [
    ["Carpeta de datos de Next", "Elegir dónde guarda Next sus datos de forma permanente."],
    ["Idioma", "Español, English y Português."],
    ["Ventana del juego", "Tamaño, pantalla completa y memoria por defecto."],
    ["Fuente de contenido preferida", "Modrinth o CurseForge."],
    ["Actualizaciones", "Comprobación y actualización firmadas de Next."],
  ];
  const accountItems = [
    ["Cuenta offline", "Nombre de jugador para jugar sin conexión."],
    ["TecniStudio", "Inicio de sesión, skins y Amigos."],
    ["Microsoft (premium)", "Inicio de sesión oficial de Microsoft."],
  ];
</script>

<section class="page">
  <header class="page-header">
    <div>
      <h1>Ajustes</h1>
      <p class="dim">Todavía no hay ajustes que se puedan cambiar en esta versión.</p>
    </div>
  </header>

  <div class="tabs" role="tablist" aria-label="Ajustes">
    <button
      role="tab"
      aria-selected={tab === "launcher"}
      class:active={tab === "launcher"}
      onclick={() => (tab = "launcher")}>Launcher</button
    >
    <button
      role="tab"
      aria-selected={tab === "account"}
      class:active={tab === "account"}
      onclick={() => (tab = "account")}>Cuenta</button
    >
  </div>

  <div role="tabpanel" class="panel">
    {#if tab === "launcher"}
      <p class="note">
        Estas opciones estarán disponibles en una fase posterior. Ahora la app solo lee datos.
      </p>
      <ul class="items">
        {#each launcherItems as [title, desc] (title)}
          <li class="card item">
            <div>
              <h3>{title}</h3>
              <p class="dim">{desc}</p>
            </div>
            <span class="badge neutral">Fase posterior</span>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="note">
        No hay inicio de sesión en esta versión. Next no lee ni importa sesiones, tokens ni
        contraseñas del launcher antiguo.
      </p>
      <ul class="items">
        {#each accountItems as [title, desc] (title)}
          <li class="card item">
            <div>
              <h3>{title}</h3>
              <p class="dim">{desc}</p>
            </div>
            <span class="badge neutral">Fase posterior</span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</section>

<style>
  .tabs {
    display: flex;
    gap: 4px;
    border-bottom: 1px solid var(--border);
  }

  .tabs button {
    border: none;
    border-bottom: 2px solid transparent;
    border-radius: 0;
    background: transparent;
    padding: 8px 16px;
    color: var(--text-dim);
  }

  .tabs button.active {
    color: var(--text);
    border-bottom-color: var(--accent);
  }

  .panel {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .note {
    color: var(--text-dim);
  }

  .items {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
</style>
