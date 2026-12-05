<script lang="ts">
  import { onMount, tick } from "svelte";
  import { chooseLibraryFolder, reloadLibrary, startupLibrary, toViewError } from "../lib/api";
  import type { LibraryChoice, LibraryProfile, LibraryView, Load, SaveResult } from "../lib/types";
  import { fromStartup, rememberNote } from "../lib/library";
  import {
    formatMemory,
    formatPlayed,
    initialSelection,
    loaderClass,
    matchesQuery,
  } from "../lib/profiles";
  import Icon from "../components/Icon.svelte";
  import StatePanel from "../components/StatePanel.svelte";
  import ProfileIcon from "../components/ProfileIcon.svelte";
  import PathBadge from "../components/PathBadge.svelte";
  import ProfileForm from "../components/ProfileForm.svelte";

  let view = $state<Load<LibraryView>>({ kind: "loading" });
  let chosen = $state(false);
  /** Carpeta recordada que no se pudo abrir al iniciar. */
  let failedFolder = $state<string | null>(null);
  /** Aviso si la carpeta elegida no se podrá recordar. */
  let note = $state<string | null>(null);
  let selectedId = $state<string | null>(null);
  let query = $state("");
  let busy = $derived(view.kind === "loading");
  /** Formulario abierto: `profile: null` = crear. */
  let form = $state<{ profile: LibraryProfile | null; revision: number } | null>(null);
  /** Resultado del último guardado, para anunciarlo. */
  let saved = $state<string | null>(null);

  let searchEl = $state<HTMLInputElement | null>(null);
  let pageEl = $state<HTMLElement | null>(null);
  const optionEls = new Map<string, HTMLElement>();

  const data = $derived(view.kind === "ready" ? view.data : null);
  // El orden viene del núcleo (último jugado primero). Buscar filtra, nunca reordena.
  const visible = $derived(data ? data.profiles.filter((p) => matchesQuery(p, query)) : []);
  const selected = $derived(data?.profiles.find((p) => p.id === selectedId) ?? null);

  // Al iniciar, abre la carpeta recordada (si la hay). Solo lee esa carpeta.
  onMount(async () => {
    try {
      const start = fromStartup(await startupLibrary());
      if (start.view.kind === "ready") selectedId = initialSelection(start.view.data, null);
      ({ view, chosen, failedFolder } = start);
    } catch (e) {
      view = { kind: "error", error: toViewError(e) };
    }
  });

  async function run(action: () => Promise<LibraryView | null>, isChoose: boolean) {
    const previous = view;
    saved = null;
    view = { kind: "loading" };
    try {
      const result = await action();
      if (!result) {
        // Diálogo cancelado: se queda lo que había.
        view = previous;
        return;
      }
      selectedId = initialSelection(result, isChoose ? null : selectedId);
      if (isChoose) query = "";
      view = { kind: "ready", data: result };
      chosen = true;
      failedFolder = null;
    } catch (e) {
      view = { kind: "error", error: toViewError(e) };
      if (isChoose) {
        chosen = true;
        failedFolder = null;
        note = null;
      }
    }
  }

  async function choose() {
    await run(async () => {
      const choice = await chooseLibraryFolder();
      if (choice) note = rememberNote(choice);
      return choice?.library ?? null;
    }, true);
  }

  /** Muestra una carpeta ya leída (el destino recién importado, desde el asistente). */
  export function show(choice: LibraryChoice) {
    form = null;
    saved = null;
    selectedId = initialSelection(choice.library, null);
    query = "";
    view = { kind: "ready", data: choice.library };
    chosen = true;
    failedFolder = null;
    note = rememberNote(choice);
  }

  function openForm(profile: LibraryProfile | null) {
    if (!data) return;
    saved = null;
    form = { profile, revision: data.revision };
  }

  async function closeForm() {
    form = null;
    await tick();
    if (selectedId) optionEls.get(selectedId)?.focus();
  }

  // Tras guardar: la carpeta releída por Rust, con el perfil creado o editado seleccionado.
  async function onSaved(result: SaveResult) {
    const edited = result.library.profiles.find((p) => p.id === result.profileId);
    if (edited && !matchesQuery(edited, query)) query = "";
    selectedId = initialSelection(result.library, result.profileId);
    view = { kind: "ready", data: result.library };
    const wasCreate = form?.profile === null;
    saved = !result.written
      ? "No había cambios que guardar."
      : wasCreate
        ? `Perfil «${edited?.name ?? ""}» creado.`
        : `Cambios de «${edited?.name ?? ""}» guardados.`;
    await closeForm();
  }

  // Seleccionar solo cambia el detalle: no reordena la lista ni toca «último jugado».
  async function select(id: string, focus: boolean) {
    if (id !== selectedId) saved = null;
    selectedId = id;
    if (focus) {
      await tick();
      optionEls.get(id)?.focus();
    }
  }

  function onListKey(e: KeyboardEvent) {
    if (visible.length === 0) return;
    const i = visible.findIndex((p) => p.id === selectedId);
    let next = -1;
    if (e.key === "ArrowDown") next = i < 0 ? 0 : Math.min(i + 1, visible.length - 1);
    else if (e.key === "ArrowUp") next = i < 0 ? 0 : Math.max(i - 1, 0);
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = visible.length - 1;
    else return;
    e.preventDefault();
    select(visible[next].id, true);
  }

  function onSearchKey(e: KeyboardEvent) {
    if (e.key === "Escape" && query) {
      e.preventDefault();
      query = "";
    } else if (e.key === "ArrowDown" && visible.length > 0) {
      e.preventDefault();
      const target = visible.some((p) => p.id === selectedId) ? selectedId! : visible[0].id;
      select(target, true);
    }
  }

  // Ctrl+F (⌘F) lleva al buscador cuando Jugar está a la vista.
  function onWindowKey(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f" && searchEl) {
      if (!pageEl || pageEl.offsetParent === null) return;
      e.preventDefault();
      searchEl.focus();
      searchEl.select();
    }
  }

  function registerOption(node: HTMLElement, id: string) {
    optionEls.set(id, node);
    return {
      destroy() {
        if (optionEls.get(id) === node) optionEls.delete(id);
      },
    };
  }

  function loaderText(p: LibraryProfile): string {
    return p.loaderVersion ? `${p.loader} ${p.loaderVersion}` : p.loader;
  }
</script>

<svelte:window onkeydown={onWindowKey} />

<section class="play-page" bind:this={pageEl}>
  <header class="page-header">
    <div class="page-icon play"><Icon name="play" size={20} /></div>
    <div class="titles">
      <h1>Jugar</h1>
      <p class="dim">Elige un perfil para ver sus datos.</p>
    </div>
    <div class="actions">
      {#if chosen}
        <button onclick={() => run(reloadLibrary, false)} disabled={busy}>
          <Icon name="refresh" />Volver a leer
        </button>
      {/if}
      <button class="primary" onclick={choose} disabled={busy}>
        <Icon name="folder" />{chosen ? "Cambiar carpeta…" : "Elegir carpeta…"}
      </button>
    </div>
  </header>

  {#if data}
    <div class="folder-line small">
      <span class="faint">Carpeta de datos de Next:</span>
      <span class="mono">{data.folder}</span>
    </div>
  {/if}
  {#if data && note}
    <p class="remember-note small" role="status">{note}</p>
  {/if}
  {#if data && saved}
    <p class="saved-note small" role="status">{saved}</p>
  {/if}

  {#if view.kind === "idle"}
    <StatePanel kind="empty" title="Elige la carpeta de datos de Next">
      Elige la carpeta donde Next guarda sus datos (la que contiene
      <span class="mono">state.json</span>). Elegirla solo la lee: nada se escribe hasta que crees o
      edites un perfil. Se recordará para abrirla la próxima vez.
    </StatePanel>
  {:else if view.kind === "loading"}
    <StatePanel kind="loading" title="Leyendo la carpeta…" />
  {:else if view.kind === "error"}
    <StatePanel kind="error" error={view.error}>
      {#if failedFolder}
        No se pudo abrir la carpeta recordada <span class="mono">{failedFolder}</span>. Elige otra
        con «Cambiar carpeta…» o vuelve a leer esta cuando la hayas revisado.
      {:else if chosen}
        Puedes elegir otra carpeta o volver a leer esta cuando lo hayas revisado.
      {:else}
        Elige la carpeta con «Elegir carpeta…».
      {/if}
    </StatePanel>
  {:else if data && !data.hasData}
    <StatePanel kind="empty" title="Esta carpeta no tiene datos de Next">
      No hay <span class="mono">state.json</span>. Next todavía no ha guardado perfiles aquí. No se
      ha creado nada en la carpeta. Puedes crear el primer perfil o traer los del launcher anterior
      en Ajustes › Launcher › Importar desde TecniLauncher.
      <div class="panel-actions">
        <button class="primary" onclick={() => openForm(null)}><Icon name="plus" />Crear perfil</button>
      </div>
    </StatePanel>
  {:else if data && data.profiles.length === 0}
    <StatePanel kind="empty" title="No hay perfiles guardados">
      La carpeta tiene datos de Next, pero ningún perfil. Puedes crear uno o traer los del launcher
      anterior en Ajustes › Launcher › Importar desde TecniLauncher.
      <div class="panel-actions">
        <button class="primary" onclick={() => openForm(null)}><Icon name="plus" />Crear perfil</button>
      </div>
    </StatePanel>
  {:else if data}
    <div class="grid">
      <!-- Lista de perfiles -->
      <section class="plist" aria-label="Perfiles">
        <label class="search">
          <Icon name="search" size={15} />
          <span class="visually-hidden">Buscar perfil</span>
          <input
            bind:this={searchEl}
            bind:value={query}
            onkeydown={onSearchKey}
            type="search"
            placeholder="Buscar perfil…"
            autocomplete="off"
            spellcheck="false"
            aria-controls="profile-list"
            title="Buscar perfil (Ctrl+F)"
          />
        </label>

        {#if visible.length === 0}
          <p class="no-match dim" role="status">Ningún perfil coincide con «{query}».</p>
        {:else}
          <div
            id="profile-list"
            class="items"
            role="listbox"
            aria-label="Perfiles ({visible.length})"
            tabindex="-1"
            onkeydown={onListKey}
          >
            {#each visible as p (p.id)}
              {@const isSel = p.id === selectedId}
              <div
                class="pitem"
                class:sel={isSel}
                role="option"
                aria-selected={isSel}
                tabindex={isSel || (!visible.some((v) => v.id === selectedId) && p === visible[0])
                  ? 0
                  : -1}
                onclick={() => select(p.id, false)}
                onkeydown={(e) => {
                  if (e.key === " " || e.key === "Enter") {
                    e.preventDefault();
                    select(p.id, false);
                  }
                }}
                use:registerOption={p.id}
              >
                <ProfileIcon icon={p.icon} name={p.name} />
                <div class="txt">
                  <div class="n" title={p.name}>{p.name}</div>
                  <div class="m">
                    {p.minecraftVersion || "Sin versión"} · {p.loader}
                  </div>
                </div>
                {#if p.id === data.lastPlayedId}
                  <span class="lastp" title="Último jugado" aria-label="Último jugado">
                    <Icon name="clock" size={15} />
                  </span>
                {/if}
              </div>
            {/each}
          </div>
        {/if}

        <div class="foot">
          <button onclick={() => openForm(null)} disabled={busy}>
            <Icon name="plus" />Crear perfil
          </button>
          <button
            aria-disabled="true"
            aria-describedby="code-note"
            title="Usar un código de instancia: planificado, todavía no disponible"
          >
            Usar código
          </button>
        </div>
      </section>

      <!-- Perfil seleccionado -->
      <section class="detail" aria-label="Perfil seleccionado" aria-live="polite">
        {#if selected}
          <div class="card hero">
            <ProfileIcon icon={selected.icon} name={selected.name} size="lg" />
            <div class="hero-body">
              <h2 class="pname">{selected.name}</h2>
              <div class="badges">
                <span class="badge accent">{selected.minecraftVersion || "Sin versión"}</span>
                <span class="badge {loaderClass(selected.loader)}">{loaderText(selected)}</span>
                {#if selected.id === data.lastPlayedId}
                  <span class="badge neutral">Último jugado</span>
                {/if}
                {#if selected.imported}
                  <span class="badge neutral" title="Importado del launcher anterior">Importado</span>
                {/if}
              </div>
              <dl class="stats">
                <div>
                  <dt>Tiempo jugado</dt>
                  <dd class:played={selected.secondsPlayed > 0}>
                    {#if selected.secondsPlayed > 0}<Icon name="clock" size={13} />{/if}
                    {formatPlayed(selected.secondsPlayed)}
                  </dd>
                </div>
                <div>
                  <dt>Memoria</dt>
                  <dd>{formatMemory(selected.memoryMb)}</dd>
                </div>
              </dl>
              <div class="quick">
                <button aria-disabled="true" aria-describedby="later-note" title="Llega en una fase posterior">
                  Mods y contenido
                </button>
                <button aria-disabled="true" aria-describedby="later-note" title="Llega en una fase posterior">
                  <Icon name="folder" />Abrir carpeta
                </button>
                <button
                  aria-disabled="true"
                  aria-describedby="code-note"
                  title="Compartir por código: planificado, todavía no disponible"
                >
                  Compartir
                </button>
                <button onclick={() => openForm(selected)} disabled={busy}>
                  <Icon name="edit" />Editar
                </button>
                <button
                  class="ghost"
                  aria-disabled="true"
                  aria-describedby="later-note"
                  aria-label="Más acciones: eliminar (llega en una fase posterior)"
                  title="Eliminar: llega en una fase posterior"
                >
                  <Icon name="more" />
                </button>
              </div>
              <details class="more">
                <summary>Detalles técnicos</summary>
                <dl class="tech">
                  <dt>Carpeta del juego</dt>
                  <dd>
                    <span class="mono">{selected.gameDir || "(sin carpeta)"}</span>
                    <span class="path-row">
                      <PathBadge status={selected.gameDirStatus} />
                      <span class="faint">{selected.gameDirStatus.label}</span>
                    </span>
                  </dd>
                  <dt>ID en Next</dt>
                  <dd class="mono">{selected.id}</dd>
                </dl>
              </details>
            </div>
          </div>

          <!-- Barra de lanzamiento: en esta entrega Jugar no está disponible. -->
          <div class="card launch">
            <div class="state">
              <div class="t">Jugar todavía no está disponible en Next</div>
              <p id="later-note" class="s">
                Ya puedes crear y editar perfiles. Jugar, abrir carpetas y eliminar llegarán en
                fases posteriores; mientras tanto, usa el launcher actual para jugar.
              </p>
              <p id="code-note" class="s">
                «Usar código» y «Compartir» (códigos de instancia) están planificados. Son distintos
                de «Importar desde TecniLauncher», que trae perfiles de este equipo.
              </p>
            </div>
            <button
              class="play-btn"
              aria-disabled="true"
              aria-describedby="later-note"
              title="Jugar llega en una fase posterior"
            >
              <Icon name="play" size={18} />JUGAR
            </button>
          </div>
        {:else}
          <StatePanel kind="empty" title="Elige un perfil de la lista" />
        {/if}
      </section>
    </div>
  {/if}
</section>

{#if form}
  <ProfileForm profile={form.profile} revision={form.revision} onClose={closeForm} {onSaved} />
{/if}

<style>
  .play-page {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 28px 32px 24px;
    height: 100%;
    /* D14: por debajo de esta altura, la página se desplaza en vez de comprimirse. */
    min-height: 500px;
  }

  .titles {
    min-width: 0;
  }

  .titles p {
    margin-top: 2px;
  }

  .folder-line {
    margin-top: -6px;
  }

  .remember-note {
    margin: -6px 0 0;
    color: var(--warning);
  }

  .saved-note {
    margin: -6px 0 0;
    color: var(--success);
  }

  .panel-actions {
    margin-top: 14px;
    display: flex;
    justify-content: center;
  }

  .grid {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 300px minmax(0, 1fr);
    gap: 18px;
  }

  /* Lista */
  .plist {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }

  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 12px;
    border-radius: 9px;
    border: 1px solid var(--border-strong);
    background: var(--bg-sidebar);
    color: var(--text-dim);
  }

  .search:focus-within {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    outline: none;
    height: 100%;
  }

  .search input::placeholder {
    color: var(--text-faint);
  }

  .items {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 3px;
    margin: -3px;
  }

  .pitem {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 9px 10px;
    border-radius: 10px;
    border: 1px solid transparent;
    cursor: pointer;
  }

  .pitem:hover {
    background: var(--bg-hover);
  }

  .pitem.sel {
    background: var(--accent-dim);
    border-color: rgba(91, 140, 255, 0.45);
  }

  .pitem .txt {
    flex: 1;
    min-width: 0;
  }

  .pitem .n {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pitem .m {
    color: var(--text-dim);
    font-size: 12px;
    margin-top: 2px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .lastp {
    color: var(--col-play);
    display: grid;
    place-items: center;
    flex: none;
  }

  .no-match {
    flex: 1;
    padding: 14px 4px;
  }

  .foot {
    display: flex;
    gap: 8px;
  }

  .foot button {
    flex: 1;
    padding: 0 8px;
  }

  /* Detalle */
  .detail {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-height: 0;
    min-width: 0;
  }

  .hero {
    display: flex;
    gap: 18px;
    align-items: flex-start;
    padding: 18px;
    overflow-y: auto;
    min-height: 0;
  }

  .hero-body {
    flex: 1;
    min-width: 0;
  }

  .pname {
    font-size: 22px;
    font-weight: 700;
    overflow-wrap: anywhere;
  }

  .badges {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    margin-top: 8px;
  }

  .stats {
    display: flex;
    gap: 24px;
    flex-wrap: wrap;
    margin: 14px 0 0;
  }

  .stats div {
    display: flex;
    gap: 6px;
    align-items: baseline;
  }

  .stats dt {
    color: var(--text-dim);
  }

  .stats dd {
    margin: 0;
    font-weight: 600;
    display: inline-flex;
    gap: 5px;
    align-items: center;
  }

  .stats dd.played {
    color: var(--warning);
  }

  .quick {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    margin-top: 16px;
  }

  .quick button {
    padding: 0 12px;
  }

  .quick button.ghost {
    width: 36px;
    padding: 0;
  }

  details.more {
    margin-top: 12px;
    font-size: 12px;
  }

  details.more summary {
    cursor: pointer;
    color: var(--text-dim);
    font-weight: 600;
    width: max-content;
    border-radius: 4px;
  }

  .tech {
    margin: 8px 0 0;
    padding: 10px 12px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border);
    border-radius: 8px;
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 6px 12px;
  }

  .tech dt {
    color: var(--text-faint);
  }

  .tech dd {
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

  .launch {
    display: flex;
    align-items: center;
    gap: 18px;
    padding: 14px 16px;
    margin-top: auto;
  }

  .launch .state {
    flex: 1;
    min-width: 0;
  }

  .launch .t {
    font-weight: 600;
  }

  .launch .s {
    color: var(--text-dim);
    font-size: 12px;
    margin-top: 3px;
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

  /* Ventana estrecha */
  @media (max-width: 999px) {
    .play-page {
      padding: 22px 22px 18px;
    }

    .grid {
      grid-template-columns: 240px minmax(0, 1fr);
      gap: 14px;
    }

    .quick button {
      min-height: 32px;
      padding: 0 10px;
      font-size: 12px;
    }

    .play-btn {
      min-width: 0;
      padding: 0 20px;
    }
  }

  @media (max-height: 600px) {
    .play-page {
      padding-top: 18px;
      gap: 12px;
    }

    .hero {
      padding: 14px;
    }

    .launch {
      padding: 10px 14px;
    }

    .play-btn {
      height: 44px;
    }
  }
</style>
