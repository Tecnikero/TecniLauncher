<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";
  import { chooseLegacyFolder, reloadLegacyPreview, toViewError } from "../lib/api";
  import type { LegacyPreviewView, Load } from "../lib/types";
  import StatePanel from "../components/StatePanel.svelte";
  import ProfileIcon from "../components/ProfileIcon.svelte";
  import PathBadge from "../components/PathBadge.svelte";
  import Icon from "../components/Icon.svelte";

  let { onBack }: { onBack?: () => void } = $props();

  let view = $state<Load<LegacyPreviewView>>({ kind: "idle" });
  let chosen = $state(false);
  // Selección solo en pantalla: todavía no se aplica nada.
  const selected = new SvelteSet<string>();
  let busy = $derived(view.kind === "loading");

  async function run(action: () => Promise<LegacyPreviewView | null>, isChoose: boolean) {
    const previous = view;
    view = { kind: "loading" };
    try {
      const result = await action();
      if (!result) {
        view = previous;
        return;
      }
      // Conserva la selección de los ID que siguen existiendo.
      const ids = new Set(result.profiles.map((p) => p.id));
      for (const id of [...selected]) if (!ids.has(id)) selected.delete(id);
      view = { kind: "ready", data: result };
      chosen = true;
    } catch (e) {
      view = { kind: "error", error: toViewError(e) };
      if (isChoose) chosen = true;
    }
  }

  function toggle(id: string) {
    if (selected.has(id)) selected.delete(id);
    else selected.add(id);
  }

  function selectAll(data: LegacyPreviewView, on: boolean) {
    for (const p of data.profiles) {
      if (on) selected.add(p.id);
      else selected.delete(p.id);
    }
  }

  function played(seconds: number): string {
    const h = Math.floor(seconds / 3600);
    const m = Math.floor((seconds % 3600) / 60);
    return `${h} h ${m} min`;
  }

  const yesNo = (v: boolean) => (v ? "Sí" : "No");
</script>

<section class="page">
  {#if onBack}
    <button class="ghost back" onclick={onBack}><Icon name="back" />Ajustes</button>
  {/if}
  <header class="page-header">
    <div class="page-icon import"><Icon name="import" size={20} /></div>
    <div>
      <h1>Importar desde TecniLauncher</h1>
      <p class="dim">Vista previa de lo que se podría traer del launcher anterior.</p>
    </div>
    <div class="actions">
      {#if chosen}
        <button onclick={() => run(reloadLegacyPreview, false)} disabled={busy}>Volver a leer</button>
      {/if}
      <button class="primary" onclick={() => run(chooseLegacyFolder, true)} disabled={busy}>
        Elegir carpeta…
      </button>
    </div>
  </header>

  <div class="preview-banner" role="note">
    <strong>Vista previa.</strong>
    No se importa nada y no se modifica la carpeta del launcher antiguo, sus instancias ni sus
    mundos. Aplicar la importación desde aquí llegará en una fase posterior. No se leen sesiones,
    tokens ni contraseñas.
  </div>

  {#if view.kind === "ready"}
    <div class="folder-line">
      <span class="faint">Carpeta:</span>
      <span class="mono">{view.data.folder}</span>
    </div>
  {/if}

  {#if view.kind === "idle"}
    <StatePanel kind="empty" title="Elige la carpeta del launcher antiguo">
      Normalmente es <span class="mono">.TecniLauncher</span> (la que contiene
      <span class="mono">Data/</span>). No se abre ninguna carpeta automáticamente.
    </StatePanel>
  {:else if view.kind === "loading"}
    <StatePanel kind="loading" title="Leyendo los datos del launcher antiguo…" />
  {:else if view.kind === "error"}
    <StatePanel kind="error" error={view.error} />
  {:else}
    {@const data = view.data}
    <section class="block">
      <div class="block-head">
        <h2>Perfiles ({data.profiles.length})</h2>
        {#if data.profiles.length > 0}
          <div class="sel">
            <span class="faint">{selected.size} seleccionados</span>
            <button onclick={() => selectAll(data, true)}>Seleccionar todos</button>
            <button onclick={() => selectAll(data, false)} disabled={selected.size === 0}>
              Ninguno
            </button>
          </div>
        {/if}
      </div>
      {#if data.profiles.length === 0}
        <StatePanel kind="empty" title="No hay perfiles legibles" />
      {:else}
        <ul class="list">
          {#each data.profiles as p (p.id)}
            <li class="row" class:on={selected.has(p.id)}>
              <label>
                <input
                  type="checkbox"
                  checked={selected.has(p.id)}
                  onchange={() => toggle(p.id)}
                  aria-label={`Seleccionar ${p.name}`}
                />
                <ProfileIcon icon={p.icon} name={p.name} />
                <span class="info">
                  <span class="name">
                    {p.name}
                    {#if data.lastProfile === p.name}<span class="badge neutral">último jugado</span>{/if}
                  </span>
                  <span class="dim">
                    Minecraft {p.minecraftVersion || "(sin versión)"} · {p.loader}{p.loaderVersion
                      ? ` ${p.loaderVersion}`
                      : ""} · {p.memoryMb ? `${p.memoryMb} MB` : "RAM por defecto"} · {played(
                      p.secondsPlayed,
                    )}
                  </span>
                  <span class="mono faint">{p.gameDir}</span>
                  <span class="faint id">ID en Next: <span class="mono">{p.id}</span></span>
                </span>
                <PathBadge status={p.gameDirStatus} />
              </label>
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <section class="block">
      <h2>Ajustes compatibles</h2>
      {#if data.settings}
        <dl class="card settings">
          <dt>Nombre offline</dt><dd>{data.settings.offlineName}</dd>
          <dt>Idioma</dt><dd>{data.settings.language}</dd>
          <dt>Ventana del juego</dt><dd>{data.settings.gameWidth} × {data.settings.gameHeight}{data.settings.fullscreen ? " · pantalla completa" : ""}</dd>
          <dt>Fuente preferida</dt><dd>{data.settings.preferredSource}</dd>
          <dt>Mostrar snapshots</dt><dd>{yesNo(data.settings.showSnapshots)}</dd>
          <dt>Discord</dt><dd>{yesNo(data.settings.discordRpc)}</dd>
          <dt>Preferir última versión</dt><dd>{yesNo(data.settings.preferLatestVersion)}</dd>
        </dl>
        <p class="faint small">La sesión de TecniStudio no es un ajuste y nunca se importa.</p>
      {:else}
        <p class="dim">El launcher antiguo no tiene configuración legible.</p>
      {/if}
    </section>

    <section class="block">
      <h2>Advertencias ({data.warnings.length})</h2>
      {#if data.warnings.length === 0}
        <p class="dim">Ninguna.</p>
      {:else}
        <ul class="notes warn">
          {#each data.warnings as w, i (i)}<li>{w}</li>{/each}
        </ul>
      {/if}
    </section>

    <section class="block">
      <h2>Entradas omitidas ({data.skipped.length})</h2>
      {#if data.skipped.length === 0}
        <p class="dim">Ninguna.</p>
      {:else}
        <ul class="notes">
          {#each data.skipped as s (s.position)}
            <li>
              Entrada n.º {s.position}{#if s.name}&nbsp;«{s.name}»{/if}: {s.reason}
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  {/if}
</section>

<style>
  .back {
    align-self: flex-start;
    margin: -8px 0 -6px -10px;
    padding: 0 10px;
  }

  .preview-banner {
    border: 1px solid rgba(245, 165, 36, 0.45);
    background: var(--warning-dim);
    color: #f8d08a;
    border-radius: var(--radius);
    padding: 12px 16px;
  }

  .preview-banner strong {
    color: var(--warning);
  }

  .block {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .block-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .sel {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .sel button {
    padding: 5px 10px;
    font-size: 13px;
  }

  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .row {
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  .row.on {
    border-color: rgba(91, 140, 255, 0.55);
    background: #181d29;
  }

  .row label {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    cursor: pointer;
  }

  input[type="checkbox"] {
    width: 17px;
    height: 17px;
    accent-color: var(--accent);
    flex-shrink: 0;
  }

  .info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .name {
    font-weight: 600;
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .id {
    font-size: 12px;
  }

  .settings {
    margin: 0;
    display: grid;
    grid-template-columns: 200px 1fr;
    gap: 8px 16px;
  }

  .settings dt {
    color: var(--text-faint);
  }

  .settings dd {
    margin: 0;
  }

  .notes {
    margin: 0;
    padding: 12px 16px 12px 32px;
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .notes.warn li::marker {
    color: var(--warning);
  }

  .small {
    font-size: 12px;
  }
</style>
