<script lang="ts">
  import { toast } from "../lib/toast.svelte";
  import { t, tCore } from "../lib/i18n";
  import { onMount, tick } from "svelte";
  import {
    deleteProfile,
    openProfileFolder,
    shareCreate,
    shareImport,
    shareImportCancel,
    shareImportStatus,
    reloadLibrary,
    startupLibrary,
    toViewError,
  } from "../lib/api";
  import type { ImportProgress, ImportResult, LibraryProfile, LibraryView, Load, SaveResult, ShareResult } from "../lib/types";
  import { fromStartup } from "../lib/library";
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
  import LaunchBar from "../components/LaunchBar.svelte";
  import MissingFiles from "../components/MissingFiles.svelte";
  import Console from "./Console.svelte";

  /** Ajustes › «Consola de depuración»: se muestra bajo el perfil. */
  let {
    consoleOn = false,
    shown = true,
    onMods,
  }: { consoleOn?: boolean; shown?: boolean; onMods?: (profileId: string) => void } = $props();

  // --- Borrar, compartir e importar con código (como el WPF) ---
  /** Perfil con el borrado pedido (segundo clic confirma). */
  let confirmDelete = $state<string | null>(null);
  let actionError = $state<string | null>(null);

  async function removeProfile(p: LibraryProfile) {
    if (!data) return;
    if (confirmDelete !== p.id) {
      confirmDelete = p.id;
      return;
    }
    confirmDelete = null;
    actionError = null;
    try {
      const r = await deleteProfile(p.id, data.revision);
      selectedId = initialSelection(r.library, null);
      view = { kind: "ready", data: r.library };
      // Rust avisa aquí si la carpeta no se pudo borrar (algún archivo abierto).
      if (r.profileId) toast.error(tCore(r.profileId));
      else toast.ok(t("Perfil «{v1}» borrado.", { v1: p.name }));
    } catch (e) {
      actionError = (e as { message?: string })?.message ?? String(e);
    }
  }

  let share = $state<{
    profile: LibraryProfile;
    mods: boolean;
    shaders: boolean;
    textures: boolean;
    busy: boolean;
    result: ShareResult | null;
    error: string | null;
    copied: boolean;
  } | null>(null);

  function openShare(p: LibraryProfile) {
    share = { profile: p, mods: true, shaders: false, textures: false, busy: false, result: null, error: null, copied: false };
  }

  async function makeCode() {
    if (!share || share.busy) return;
    const s = share;
    if (!s.mods && !s.shaders && !s.textures) {
      s.error = t("Elige al menos una cosa para compartir.");
      return;
    }
    s.busy = true;
    s.error = null;
    try {
      s.result = await shareCreate(s.profile.id, s.mods, s.shaders, s.textures);
    } catch (e) {
      s.error = (e as { message?: string })?.message ?? String(e);
    } finally {
      s.busy = false;
    }
  }

  async function copyCode() {
    if (!share?.result) return;
    try {
      await navigator.clipboard.writeText(share.result.code);
      share.copied = true;
    } catch {
      // Se puede copiar a mano.
    }
  }

  let importer = $state<{ code: string; busy: boolean; error: string | null; result: ImportResult | null; progress: ImportProgress | null } | null>(null);

  async function cancelImport() {
    if (!importer) return;
    if (importer.busy) importer.progress = await shareImportCancel();
    else importer = null;
  }

  async function runImport() {
    if (!importer || importer.busy) return;
    const im = importer;
    const code = im.code.trim();
    if (!/^\d{6}$/.test(code)) {
      im.error = t("El código debe tener 6 dígitos.");
      return;
    }
    im.busy = true;
    im.error = null;
    const timer = setInterval(() => void shareImportStatus().then((p) => (im.progress = p), () => {}), 400);
    try {
      im.result = await shareImport(code);
      const next = await reloadLibrary();
      if (next) {
        query = "";
        selectedId = initialSelection(next, im.result.profileId);
        view = { kind: "ready", data: next };
      }
      if (!im.result.failed.length) {
        toast.ok(t("Perfil «{v1}» creado.", { v1: im.result.name }));
        importer = null;
      }
    } catch (e) {
      if ((e as { code?: string })?.code === "cancelled") {
        toast.info(t("Importación cancelada. No queda nada a medias."));
        importer = null;
      } else im.error = (e as { message?: string })?.message ?? String(e);
    } finally {
      clearInterval(timer);
      im.progress = null;
      im.busy = false;
    }
  }
  let view = $state<Load<LibraryView>>({ kind: "loading" });
  let selectedId = $state<string | null>(null);
  let query = $state("");
  let busy = $derived(view.kind === "loading");
  /** Formulario abierto: `profile: null` = crear. */
  let form = $state<{ profile: LibraryProfile | null; revision: number } | null>(null);
  /** Resultado del último guardado, para anunciarlo. */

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
      view = start.view;
    } catch (e) {
      view = { kind: "error", error: toViewError(e) };
    }
  });

  let folderError = $state<string | null>(null);
  async function openFolder(id: string) {
    folderError = null;
    try {
      await openProfileFolder(id);
    } catch (e) {
      folderError = (e as { message?: string })?.message ?? String(e);
    }
  }

  async function run(action: () => Promise<LibraryView | null>, _isChoose: boolean) {
    const previous = view;
    view = { kind: "loading" };
    try {
      const result = await action();
      if (!result) {
        // Diálogo cancelado: se queda lo que había.
        view = previous;
        return;
      }
      selectedId = initialSelection(result, selectedId);
      view = { kind: "ready", data: result };
    } catch (e) {
      view = { kind: "error", error: toViewError(e) };
    }
  }

  /**
   * Sustituye la carpeta mostrada por otra lectura de la misma (tras guardar el nombre offline o
   * jugar). Conserva el perfil seleccionado si sigue existiendo.
   */
  export function replaceLibrary(next: LibraryView) {
    if (data && next.folder !== data.folder) return;
    selectedId = initialSelection(next, selectedId);
    view = { kind: "ready", data: next };
  }

  /** Vuelve a leer sin mostrar «cargando» (último jugado y tiempo de juego tras jugar). */
  async function reloadQuiet() {
    try {
      const next = await reloadLibrary();
      if (next) replaceLibrary(next);
    } catch {
      // Se verá al volver a leer a mano.
    }
  }

  function openForm(profile: LibraryProfile | null) {
    if (!data) return;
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
    if (!result.written) toast.info(t("No había cambios que guardar."));
    else toast.ok(wasCreate ? t("Perfil «{v1}» creado.", { v1: edited?.name ?? "" }) : t("Cambios guardados."));
    await closeForm();
  }

  // Seleccionar solo cambia el detalle: no reordena la lista ni toca «último jugado».
  async function select(id: string, focus: boolean) {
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
      <h1>{t("Jugar")}</h1>
      <p class="dim">{t("Elige un perfil para ver sus datos.")}</p>
    </div>
  </header>

  {#if view.kind === "idle"}
    <StatePanel kind="empty" title={t("No se encontró la carpeta del launcher")}>
      {t("Next no pudo abrir ni crear la carpeta .TecniLauncher de este equipo.")}
    </StatePanel>
  {:else if view.kind === "loading"}
    <StatePanel kind="loading" title={t("Leyendo la carpeta…")} />
  {:else if view.kind === "error"}
    <StatePanel kind="error" error={view.error}>
      <div class="panel-actions">
        <button onclick={() => run(reloadLibrary, false)} disabled={busy}><Icon name="refresh" />{t("Reintentar")}</button>
      </div>
    </StatePanel>
  {:else if data && !data.hasData}
    <StatePanel kind="empty" title={t("Aún no tienes perfiles")}>
      {t("Crea tu primer perfil para empezar a jugar.")}
      <div class="panel-actions">
        <button class="primary" onclick={() => openForm(null)}><Icon name="plus" />{t("Crear perfil")}</button>
        <button onclick={() => (importer = { code: "", busy: false, error: null, result: null, progress: null })}><Icon name="import" />{t("Usar código")}</button>
      </div>
    </StatePanel>
  {:else if data && data.profiles.length === 0}
    <StatePanel kind="empty" title={t("No hay perfiles guardados")}>
      {t("La carpeta tiene datos del launcher, pero ningún perfil. Puedes crear uno.")}
      <div class="panel-actions">
        <button class="primary" onclick={() => openForm(null)}><Icon name="plus" />{t("Crear perfil")}</button>
        <button onclick={() => (importer = { code: "", busy: false, error: null, result: null, progress: null })}><Icon name="import" />{t("Usar código")}</button>
      </div>
    </StatePanel>
  {:else if data}
    <div class="grid">
      <!-- Lista de perfiles -->
      <section class="plist" aria-label={t("Perfiles")}>
        <label class="search">
          <Icon name="search" size={15} />
          <span class="visually-hidden">{t("Buscar perfil")}</span>
          <input
            bind:this={searchEl}
            bind:value={query}
            onkeydown={onSearchKey}
            type="search"
            placeholder={t("Buscar perfil…")}
            autocomplete="off"
            spellcheck="false"
            aria-controls="profile-list"
            title={t("Buscar perfil (Ctrl+F)")}
          />
        </label>

        {#if visible.length === 0}
          <p class="no-match dim" role="status">{t("Ningún perfil coincide con «{query}».", { query })}</p>
        {:else}
          <div
            id="profile-list"
            class="items"
            role="listbox"
            aria-label={t("Perfiles ({n})", { n: visible.length })}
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
                    {p.minecraftVersion || t("Sin versión")} · {p.loader}
                  </div>
                </div>
                {#if p.id === data.lastPlayedId}
                  <span class="lastp" title={t("Último jugado")} aria-label={t("Último jugado")}>
                    <Icon name="clock" size={15} />
                  </span>
                {/if}
              </div>
            {/each}
          </div>
        {/if}

        <div class="foot">
          <button onclick={() => openForm(null)} disabled={busy}>
            <Icon name="plus" />{t("Crear perfil")}
          </button>
          <button onclick={() => (importer = { code: "", busy: false, error: null, result: null, progress: null })} disabled={busy}>
            <Icon name="import" />{t("Usar código")}
          </button>
        </div>
      </section>

      <!-- Perfil seleccionado -->
      <section class="detail" aria-label={t("Perfil seleccionado")} aria-live="polite">
        {#if selected}
          <div class="card hero">
            <ProfileIcon icon={selected.icon} name={selected.name} size="lg" />
            <div class="hero-body">
              <h2 class="pname">{selected.name}</h2>
              <div class="badges">
                <span class="badge accent">{selected.minecraftVersion || t("Sin versión")}</span>
                <span class="badge {loaderClass(selected.loader)}">{loaderText(selected)}</span>
                {#if selected.id === data.lastPlayedId}
                  <span class="badge neutral">{t("Último jugado")}</span>
                {/if}
              </div>
              <dl class="stats">
                <div>
                  <dt>{t("Tiempo jugado")}</dt>
                  <dd class:played={selected.secondsPlayed > 0}>
                    {#if selected.secondsPlayed > 0}<Icon name="clock" size={13} />{/if}
                    {formatPlayed(selected.secondsPlayed)}
                  </dd>
                </div>
                <div>
                  <dt>{t("Memoria")}</dt>
                  <dd>{formatMemory(selected.memoryMb)}</dd>
                </div>
              </dl>
              <div class="quick">
                <button onclick={() => openFolder(selected.id)}>
                  <Icon name="folder" />{t("Abrir carpeta")}
                </button>
                <button onclick={() => openForm(selected)} disabled={busy}>
                  <Icon name="edit" />{t("Editar")}
                </button>
                {#if selected.loader && selected.loader.toLowerCase() !== "vanilla"}
                  <button onclick={() => onMods?.(selected.id)}>
                    <Icon name="mods" />{t("Mods")}
                  </button>
                {/if}
                <button onclick={() => openShare(selected)} disabled={busy}>
                  <Icon name="friends" />{t("Compartir")}
                </button>
                <button
                  class:danger={confirmDelete === selected.id}
                  onclick={() => removeProfile(selected)}
                  onblur={() => (confirmDelete = null)}
                  disabled={busy}
                >
                  {confirmDelete === selected.id ? t("¿Seguro? Pulsa otra vez") : t("Borrar")}
                </button>
              </div>
              {#if actionError}<p class="ferr" role="alert">{actionError}</p>{/if}
              {#if folderError}<p class="ferr" role="alert">{folderError}</p>{/if}
              <!-- Modpack con archivos bloqueados en CurseForge: se completan desde aquí. -->
              {#key selected.id}<MissingFiles profileId={selected.id} files={[]} />{/key}
              <details class="more">
                <summary>{t("Detalles técnicos")}</summary>
                <dl class="tech">
                  <dt>{t("Carpeta del juego")}</dt>
                  <dd>
                    <span class="mono">{selected.gameDir || t("(sin carpeta)")}</span>
                    <span class="path-row">
                      <PathBadge status={selected.gameDirStatus} />
                      <span class="faint">{tCore(selected.gameDirStatus.label)}</span>
                    </span>
                  </dd>
                  <dt>{t("ID en Next")}</dt>
                  <dd class="mono">{selected.id}</dd>
                </dl>
              </details>
            </div>
          </div>

          {#if consoleOn}
            <div class="console"><Console compact visible={shown} /></div>
          {/if}

          <!-- Barra de lanzamiento: Vanilla con cuenta offline (perfiles Vanilla). -->
          <LaunchBar profile={selected} library={data} onLibrary={replaceLibrary} onReload={reloadQuiet} />
        {:else}
          <StatePanel kind="empty" title={t("Elige un perfil de la lista")} />
        {/if}
      </section>
    </div>
  {/if}
</section>

{#if share}
  {@const s = share}
  <div class="overlay" role="presentation" onclick={(e) => { if (e.target === e.currentTarget && !s.busy) share = null; }}>
    <div class="modal" role="dialog" aria-modal="true" aria-label={t("Compartir perfil")}>
      <h2>{t("Compartir «{v1}»", { v1: s.profile.name })}</h2>
      {#if s.result}
        <p class="faint">{t("Pasa este código a tus amigos. Con «Usar código» se crea el mismo perfil.")}</p>
        <div class="code">{s.result.code}</div>
        <p class="faint">
          {t("Incluye {m} mods, {s} shaders y {x} texturas.", { m: s.result.mods, s: s.result.shaders, x: s.result.textures })}
          {#if s.result.skipped}{t("{n} archivos no están en Modrinth ni CurseForge y no se incluyen.", { n: s.result.skipped })}{/if}
        </p>
        <div class="mrow">
          <button class="tinted" style="--c: var(--col-play)" onclick={copyCode}>{s.copied ? t("Copiado") : t("Copiar")}</button>
          <button class="secondary" onclick={() => (share = null)}>{t("Cerrar")}</button>
        </div>
      {:else}
        <p class="faint">{t("Qué incluir. Solo se comparten archivos que están en Modrinth o CurseForge.")}</p>
        <label class="opt"><input type="checkbox" bind:checked={s.mods} disabled={s.busy} />{t("Mods")}</label>
        <label class="opt"><input type="checkbox" bind:checked={s.shaders} disabled={s.busy} />{t("Shaders")}</label>
        <label class="opt"><input type="checkbox" bind:checked={s.textures} disabled={s.busy} />{t("Texturas")}</label>
        {#if s.error}<p class="ferr" role="alert">{s.error}</p>{/if}
        <div class="mrow">
          <button class="tinted" style="--c: var(--col-play)" onclick={makeCode} disabled={s.busy}>
            {s.busy ? t("Generando…") : t("Generar código")}
          </button>
          <button class="secondary" onclick={() => (share = null)} disabled={s.busy}>{t("Cancelar")}</button>
        </div>
      {/if}
    </div>
  </div>
{/if}

{#if importer}
  {@const im = importer}
  <div class="overlay" role="presentation" onclick={(e) => { if (e.target === e.currentTarget && !im.busy) importer = null; }}>
    <div class="modal" role="dialog" aria-modal="true" aria-label={t("Usar código")}>
      <h2>{t("Usar código")}</h2>
      {#if im.result}
        <p>{t("Perfil «{v1}» creado, pero {n} archivos no se pudieron bajar:", { v1: im.result.name, n: im.result.failed.length })}</p>
        <ul class="fails">
          {#each im.result.failed.slice(0, 8) as f, i (i)}<li class="mono">{tCore(f)}</li>{/each}
          {#if im.result.failed.length > 8}<li>… +{im.result.failed.length - 8}</li>{/if}
        </ul>
        <div class="mrow"><button class="secondary" onclick={() => (importer = null)}>{t("Cerrar")}</button></div>
      {:else}
        <p class="faint">{t("Escribe el código de 6 dígitos que te pasaron. Se crea un perfil nuevo con sus mods.")}</p>
        <form onsubmit={(e) => { e.preventDefault(); void runImport(); }}>
          <!-- svelte-ignore a11y_autofocus -->
          <input class="codein" inputmode="numeric" maxlength="6" autofocus bind:value={im.code} disabled={im.busy} placeholder="000000" />
          {#if im.busy}
            {@const p = im.progress}
            <p class="faint" role="status">
              {p?.cancelling
                ? t("Cancelando…")
                : p?.total
                  ? t("Descargando archivos: {v1} de {v2}", { v1: p.done, v2: p.total })
                  : t("Creando el perfil y bajando sus archivos…")}
            </p>
            <progress max={p?.total || 1} value={p?.total ? p.done : undefined}></progress>
          {/if}
          {#if im.error}<p class="ferr" role="alert">{im.error}</p>{/if}
          <div class="mrow">
            <button class="tinted" style="--c: var(--col-play)" type="submit" disabled={im.busy}>{t("Importar")}</button>
            <button class="secondary" type="button" onclick={() => void cancelImport()} disabled={im.progress?.cancelling}>{t("Cancelar")}</button>
          </div>
        </form>
      {/if}
    </div>
  </div>
{/if}

{#if form}
  <ProfileForm profile={form.profile} revision={form.revision} onClose={closeForm} {onSaved} />
{/if}

<style>
  .ferr {
    margin: 8px 0 0;
    color: var(--danger, #e5534b);
    font-size: 13px;
  }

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

  .console {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .console > :global(*) {
    flex: 1;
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
  .overlay {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.7);
    display: grid;
    place-items: center;
    z-index: 50;
  }
  .modal {
    width: min(440px, calc(100vw - 40px));
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 20px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-strong);
    border-radius: 16px;
    box-shadow: 0 0 40px rgba(0, 0, 0, 0.6);
  }
  .modal h2 {
    margin: 0;
    font-size: 16px;
  }
  .modal form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .mrow {
    display: flex;
    gap: 8px;
  }
  .opt {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .code,
  .codein {
    font: 700 32px/1.2 ui-monospace, monospace;
    letter-spacing: 8px;
    text-align: center;
  }
  .code {
    padding: 10px;
    border-radius: 12px;
    background: var(--bg-card-alt);
    user-select: all;
  }
  .modal progress {
    width: 100%;
    accent-color: var(--col-play);
  }
  .fails {
    margin: 0;
    padding-left: 18px;
    font-size: 12px;
    max-height: 160px;
    overflow-y: auto;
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
  }

  @media (max-height: 600px) {
    .play-page {
      padding-top: 18px;
      gap: 12px;
    }

    .hero {
      padding: 14px;
    }
  }
</style>
