<script lang="ts">
  import { chooseLibraryFolder, reloadLibrary, toViewError } from "../lib/api";
  import type { Load, LibraryView } from "../lib/types";
  import StatePanel from "../components/StatePanel.svelte";
  import ProfileIcon from "../components/ProfileIcon.svelte";
  import PathBadge from "../components/PathBadge.svelte";

  let view = $state<Load<LibraryView>>({ kind: "idle" });
  let chosen = $state(false);
  let busy = $derived(view.kind === "loading");

  async function run(action: () => Promise<LibraryView | null>, isChoose: boolean) {
    const previous = view;
    view = { kind: "loading" };
    try {
      const result = await action();
      if (result) {
        view = { kind: "ready", data: result };
        chosen = true;
      } else {
        // Diálogo cancelado: se queda lo que había.
        view = previous;
      }
    } catch (e) {
      view = { kind: "error", error: toViewError(e) };
      if (isChoose) chosen = true;
    }
  }
</script>

<section class="page">
  <header class="page-header">
    <div>
      <h1>Biblioteca</h1>
      <p class="dim">Perfiles guardados en una carpeta de datos de KeroLauncher Next.</p>
    </div>
    <div class="actions">
      {#if chosen}
        <button onclick={() => run(reloadLibrary, false)} disabled={busy}>Volver a leer</button>
      {/if}
      <button class="primary" onclick={() => run(chooseLibraryFolder, true)} disabled={busy}>
        Elegir carpeta…
      </button>
    </div>
  </header>

  {#if view.kind === "ready"}
    <div class="folder-line">
      <span class="faint">Carpeta:</span>
      <span class="mono">{view.data.folder}</span>
      {#if view.data.hasData}
        <span class="badge neutral">revisión {view.data.revision}</span>
      {/if}
    </div>
  {/if}

  {#if view.kind === "idle"}
    <StatePanel kind="empty" title="Elige una carpeta de datos de Next">
      La biblioteca no se abre sola: elige la carpeta donde se guardan los datos de Next
      (la que contiene <span class="mono">state.json</span>). Solo se lee; no se crea ni se
      modifica nada.
    </StatePanel>
  {:else if view.kind === "loading"}
    <StatePanel kind="loading" title="Leyendo la carpeta…" />
  {:else if view.kind === "error"}
    <StatePanel kind="error" error={view.error} />
  {:else if !view.data.hasData}
    <StatePanel kind="empty" title="Esta carpeta no tiene datos de Next">
      No hay <span class="mono">state.json</span>. Next todavía no ha guardado perfiles aquí.
      No se ha creado nada en la carpeta.
    </StatePanel>
  {:else if view.data.profiles.length === 0}
    <StatePanel kind="empty" title="No hay perfiles guardados">
      La carpeta tiene datos de Next, pero ningún perfil.
    </StatePanel>
  {:else}
    <p class="faint count">{view.data.profiles.length} perfiles</p>
    <ul class="grid">
      {#each view.data.profiles as p (p.id)}
        <li class="card profile">
          <div class="head">
            <ProfileIcon icon={p.icon} name={p.name} />
            <div class="title">
              <h3>{p.name}</h3>
              <p class="dim">
                Minecraft {p.minecraftVersion || "(sin versión)"} · {p.loader}{p.loaderVersion
                  ? ` ${p.loaderVersion}`
                  : ""}
              </p>
            </div>
            {#if p.imported}<span class="badge accent">Importado</span>{/if}
          </div>
          <dl>
            <dt>Carpeta</dt>
            <dd>
              <span class="mono">{p.gameDir}</span>
              <span class="path-row"><PathBadge status={p.gameDirStatus} /><span class="faint small">{p.gameDirStatus.label}</span></span>
            </dd>
            <dt>Memoria</dt>
            <dd>{p.memoryMb ? `${p.memoryMb} MB` : "Por defecto"}</dd>
          </dl>
        </li>
      {/each}
    </ul>
    <p class="faint small">
      Jugar, crear y editar perfiles llegarán en fases posteriores. Esta pantalla solo muestra datos.
    </p>
  {/if}
</section>

<style>
  .grid {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(330px, 1fr));
    gap: 12px;
  }

  .profile {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .title {
    flex: 1;
    min-width: 0;
  }

  .title h3 {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  dl {
    margin: 0;
    display: grid;
    grid-template-columns: 70px 1fr;
    gap: 6px 10px;
  }

  dt {
    color: var(--text-faint);
    font-size: 12.5px;
  }

  dd {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .path-row {
    display: flex;
    gap: 8px;
    align-items: center;
    flex-wrap: wrap;
  }

  .small {
    font-size: 12px;
  }

  .count {
    margin-bottom: -8px;
  }
</style>
