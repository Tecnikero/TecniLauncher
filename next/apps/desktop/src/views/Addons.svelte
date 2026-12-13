<script lang="ts">
  import { toast } from "../lib/toast.svelte";
  import { t, tCore } from "../lib/i18n";
  // Complementos (fase A: Modrinth). Elige perfil y tipo (mods, texturas, shaders); la pestaña
  // Buscar instala con dependencias en la carpeta del perfil y Instalados activa, desactiva o borra.
  import {
    addonsApplyUpdates,
    addonsInstall,
    addonsUpdates,
    addonsInstalled,
    addonsRemove,
    addonsSearch,
    addonsSetEnabled,
    addonsSources,
    addonsVersions,
    optionsGet,
    reloadLibrary,
  } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import SourceLogo from "../components/SourceLogo.svelte";
  import { CATEGORIES, installFrom, mergeHits, TECNISTUDIO_MODS, type MergedHit } from "../lib/addons";
  import { toPlayError } from "../lib/play";
  import type { AddonUpdate, AddonVersion, AddonKind, AddonSource, InstalledAddon, LibraryView } from "../lib/types";

  let {
    visible,
    wantProfile = null,
    onWanted,
  }: { visible: boolean; wantProfile?: string | null; onWanted?: () => void } = $props();

  // Colores del WPF: ColMods, ColTexturas, ColShaders.
  const KINDS: { id: AddonKind; label: string; color: string }[] = [
    { id: "mod", label: t("Mods"), color: "#a07cff" },
    { id: "resourcepack", label: t("Texturas"), color: "#38bdf8" },
    { id: "shader", label: t("Shaders"), color: "#f5a524" },
  ];

  let library = $state<LibraryView | null>(null);
  let profileId = $state<string | null>(null);
  let kind = $state<AddonKind>("mod");
  /** Categoría de Modrinth ("" = todas). Con categoría, CurseForge no se usa. */
  let category = $state("");

  // «Buscar actualizaciones» (Instalados), como el WPF.
  let updates = $state<AddonUpdate[] | null>(null);
  let checking = $state(false);

  async function checkUpdates() {
    if (!profileId || checking) return;
    checking = true;
    error = null;
    note = null;
    try {
      updates = await addonsUpdates(profileId, kind);
      if (!updates.length) {
        updates = null;
        toast.ok(t("Todo está al día."));
      }
    } catch (e) {
      error = toPlayError(e).message;
    } finally {
      checking = false;
    }
  }

  async function applyUpdates() {
    if (!profileId || !updates?.length || checking) return;
    checking = true;
    try {
      const r = await addonsApplyUpdates(profileId, kind, updates);
      updates = null;
      if (r.failed.length) toast.error(t("{n} actualizados; fallaron: {list}", { n: r.updated, list: r.failed.map(tCore).join(", ") }));
      else toast.ok(t("{n} actualizados.", { n: r.updated }));
      await loadInstalled(true);
    } catch (e) {
      error = toPlayError(e).message;
    } finally {
      checking = false;
    }
  }
  /** Fuente desde la que se instala si el mod está en las dos (Ajustes › «Fuente preferida»). */
  let preferred = $state<AddonSource>("modrinth");
  let curseforge = $state(false);
  // Como el WPF: se busca en Modrinth y, si esta compilación tiene clave, también en CurseForge.
  void addonsSources()
    .then((s) => (curseforge = s.curseforge))
    .catch(() => {});
  let tab = $state<"search" | "installed" | "tecni">("search");
  let query = $state("");
  let hits = $state<MergedHit[]>([]);
  let more = $state(false);
  // Página siguiente de cada fuente.
  let offMr = 0;
  let offCf = 0;
  let moreMr = false;
  let moreCf = false;
  let installed = $state<InstalledAddon[]>([]);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let note = $state<string | null>(null);
  let working = $state<Set<string>>(new Set());
  /** Archivo pendiente de confirmar el borrado (segundo clic). */
  let confirmDel = $state<string | null>(null);

  const profile = $derived(library?.profiles.find((p) => p.id === profileId) ?? null);
  const isVanilla = $derived(!profile || ["", "vanilla"].includes(profile.loader.toLowerCase()));
  const installedIds = $derived(
    new Set(installed.filter((i) => i.projectId).map((i) => `${i.source}:${i.projectId}`)),
  );
  const isInstalled = (h: MergedHit) =>
    (!!h.modrinth && installedIds.has(`modrinth:${h.modrinth}`)) ||
    (!!h.curseforge && installedIds.has(`curseforge:${h.curseforge}`));

  $effect(() => {
    if (!visible) return;
    void reloadLibrary()
      .then((v) => {
        library = v;
        if (v && wantProfile && v.profiles.some((p) => p.id === wantProfile)) {
          profileId = wantProfile;
          kind = "mod";
          onWanted?.();
        } else if (v && !v.profiles.some((p) => p.id === profileId)) {
          profileId = v.lastPlayedId ?? v.profiles[0]?.id ?? null;
        }
      })
      .catch((e) => (error = toPlayError(e).message));
  });

  // Al cambiar de perfil o tipo, se vuelve a cargar todo.
  $effect(() => {
    if (!visible || !profileId) return;
    void kind;
    void curseforge;
    void refreshAll();
  });

  async function refreshAll() {
    const o = await optionsGet().catch(() => null);
    preferred = curseforge && o?.preferredSource === "curseforge" ? "curseforge" : "modrinth";
    hits = [];
    error = null;
    note = null;
    updates = null;
    if (tab === "tecni" && kind !== "mod") tab = "search";
    if (category && !CATEGORIES[kind].includes(category)) category = "";
    await loadInstalled(true);
    if (tab === "search") await search(false);
    if (tab === "tecni") await loadTecni();
  }

  /** Cada búsqueda invalida la anterior: una respuesta lenta de otro perfil o tipo no la pisa. */
  let turn = 0;

  async function loadTecni() {
    if (!profileId) return;
    const id = profileId;
    const mine = ++turn;
    loading = true;
    error = null;
    try {
      const found = await Promise.all(
        TECNISTUDIO_MODS.map((m) =>
          addonsSearch(id, "curseforge", "mod", m.title, null, 0)
            .then((r) => r.filter((h) => h.projectId === m.curseforge))
            .catch(() => []),
        ),
      );
      if (mine !== turn) return;
      hits = mergeHits([], [], found.flat());
      if (!hits.length) note = t("Los mods de TecniStudio no están para la versión o el loader de este perfil.");
    } finally {
      if (mine === turn) loading = false;
    }
  }

  async function search(append: boolean) {
    if (!profileId) return;
    const mine = ++turn;
    if (kind === "mod" && isVanilla) {
      hits = [];
      loading = false;
      error = t("Este perfil es Vanilla: los mods necesitan Fabric, Quilt, Forge o NeoForge.");
      return;
    }
    loading = true;
    error = null;
    try {
      if (!append) {
        offMr = offCf = 0;
        moreMr = true;
        moreCf = curseforge && !category;
      }
      const id = profileId;
      const [mr, cf] = await Promise.all([
        moreMr ? addonsSearch(id, "modrinth", kind, query, category || null, offMr) : Promise.resolve([]),
        moreCf ? addonsSearch(id, "curseforge", kind, query, null, offCf).catch(() => []) : Promise.resolve([]),
      ]);
      if (mine !== turn) return;
      offMr += mr.length;
      offCf += cf.length;
      moreMr = moreMr && mr.length === 30;
      moreCf = moreCf && cf.length === 30;
      hits = mergeHits(append ? hits : [], mr, cf);
      more = moreMr || moreCf;
    } catch (e) {
      if (mine === turn) error = toPlayError(e).message;
    } finally {
      if (mine === turn) loading = false;
    }
  }

  async function loadInstalled(identify: boolean) {
    if (!profileId) return;
    const [id, k] = [profileId, kind];
    try {
      const list = await addonsInstalled(id, k, identify);
      if (id === profileId && k === kind) installed = list;
    } catch (e) {
      error = toPlayError(e).message;
    }
  }

  function busyWith(key: string, on: boolean) {
    const s = new Set(working);
    if (on) s.add(key);
    else s.delete(key);
    working = s;
  }

  // «⋯»: elegir de qué sitio y qué versión instalar (OverlayVersiones del WPF).
  let picker = $state<{ hit: MergedHit; source: AddonSource } | null>(null);
  let pickList = $state<AddonVersion[] | null>(null);
  let pickError = $state<string | null>(null);

  function openPicker(h: MergedHit) {
    picker = { hit: h, source: installFrom(h, preferred).source };
    void loadVersions();
  }

  async function loadVersions() {
    if (!picker || !profileId) return;
    const { hit, source } = picker;
    const id = source === "curseforge" ? hit.curseforge : hit.modrinth;
    pickList = null;
    pickError = null;
    if (!id) return;
    try {
      const l = await addonsVersions(profileId, source, kind, id);
      if (picker?.hit === hit && picker.source === source) pickList = l;
    } catch (e) {
      pickError = toPlayError(e).message;
    }
  }

  function pickSource(s: AddonSource) {
    if (!picker || picker.source === s) return;
    picker = { ...picker, source: s };
    void loadVersions();
  }

  async function installVersion(v: AddonVersion) {
    if (!picker) return;
    const { hit, source } = picker;
    picker = null;
    await install(hit, { source, projectId: v.projectId || (source === "curseforge" ? hit.curseforge! : hit.modrinth!), versionId: v.versionId });
  }

  async function install(h: MergedHit, chosen?: { source: AddonSource; projectId: string; versionId: string }) {
    if (!profileId) return;
    busyWith(h.key, true);
    note = null;
    try {
      const from = chosen ?? installFrom(h, preferred);
      const r = await addonsInstall(profileId, from.source, kind, from.projectId, chosen?.versionId ?? null);
      if (r.installed.length === 0) toast.info(t("{v1} ya estaba instalado.", { v1: h.title }));
      else toast.ok(t("Instalado: {v1}.", { v1: r.installed.join(", ") }));
      if (r.missing.length) toast.error(t("Sin versión compatible: {v1}.", { v1: r.missing.map(tCore).join(", ") }));
      await loadInstalled(true);
    } catch (e) {
      toast.error(`${h.title}: ${toPlayError(e).message}`);
    } finally {
      busyWith(h.key, false);
    }
  }

  async function toggle(a: InstalledAddon) {
    if (!profileId) return;
    busyWith(a.file, true);
    try {
      await addonsSetEnabled(profileId, kind, a.file, !a.enabled);
      a.enabled = !a.enabled;
    } catch (e) {
      error = toPlayError(e).message;
    } finally {
      busyWith(a.file, false);
    }
  }

  async function remove(a: InstalledAddon) {
    if (!profileId) return;
    if (confirmDel !== a.file) {
      confirmDel = a.file;
      return;
    }
    confirmDel = null;
    busyWith(a.file, true);
    try {
      await addonsRemove(profileId, kind, a.file);
      installed = installed.filter((x) => x.file !== a.file);
    } catch (e) {
      error = toPlayError(e).message;
    } finally {
      busyWith(a.file, false);
    }
  }

  const fmt = (n: number) =>
    n >= 1e6 ? `${(n / 1e6).toFixed(1)} M` : n >= 1e3 ? `${Math.round(n / 1e3)} k` : `${n}`;
  const mb = (b: number) => `${(b / 1048576).toFixed(1)} MB`;
</script>

<div class="page">
  <header class="page-header">
    <div class="page-icon mods"><Icon name="mods" size={20} /></div>
    <div class="page-title">
      <h1>{t("Complementos")}</h1>
      <p class="sub">{t("Mods, texturas y shaders de Modrinth y CurseForge para tus perfiles.")}</p>
    </div>
  </header>

  {#if !library}
    <p class="d">{error ?? t("Elige primero la carpeta .TecniLauncher en Jugar.")}</p>
  {:else if library.profiles.length === 0}
    <p class="d">{t("No hay perfiles. Crea uno en Jugar.")}</p>
  {:else}
    <div class="target">
      <label class="grow">
        <span class="field-label">{t("Perfil")}</span>
        <select bind:value={profileId}>
          {#each library.profiles as p (p.id)}
            <option value={p.id}>{p.name}</option>
          {/each}
        </select>
      </label>
      {#if profile}
        <div class="chip"><span>{t("Versión")}</span><b class="v">{profile.minecraftVersion}</b></div>
        <div class="chip"><span>Loader</span><b class="l">{profile.loader || "Vanilla"}</b></div>
      {/if}
    </div>

    {#if tab === "search"}
      <form class="find" onsubmit={(e) => { e.preventDefault(); void search(false); }}>
        <div class="searchbox">
          <Icon name="search" size={16} />
          <input type="search" placeholder={curseforge ? t("Buscar en Modrinth y CurseForge…") : t("Buscar en Modrinth…")} bind:value={query} />
        </div>
        <select class="cat" bind:value={category} onchange={() => void search(false)} aria-label={t("Categoría")}>
          <option value="">{t("Todas las categorías")}</option>
          {#each CATEGORIES[kind] as c (c)}<option value={c}>{c}</option>{/each}
        </select>
        <button class="tinted go" style="--c: var(--col-mods)" type="submit" disabled={loading}>{t("Buscar")}</button>
      </form>
    {/if}

    <div class="tabrow">
      <div class="utabs" role="tablist">
        <button role="tab" aria-selected={tab === "search"} onclick={() => { const was = tab; tab = "search"; if (!hits.length || was === "tecni") void search(false); }}>
          {t("Buscar")}
        </button>
        <button role="tab" aria-selected={tab === "installed"} onclick={() => (tab = "installed")}>
          {t("Instalados ({n})", { n: installed.length })}
        </button>
        {#if curseforge && kind === "mod"}
          <button role="tab" aria-selected={tab === "tecni"} onclick={() => { tab = "tecni"; void loadTecni(); }}>
            TecniStudio
          </button>
        {/if}
      </div>
      <div class="segmented" role="tablist" aria-label={t("Tipo")}>
        {#each KINDS as k (k.id)}
          <button class="dot" style="--c: {k.color}" role="tab" aria-selected={kind === k.id} onclick={() => (kind = k.id)}>
            {k.label}
          </button>
        {/each}
      </div>
    </div>

    {#if note}<p class="note" role="status">{note}</p>{/if}
    {#if error}<p class="err" role="alert">{error}</p>{/if}

    {#if tab === "search" || tab === "tecni"}
      <ul class="cards">
        {#each hits as h (h.key + (h.modrinth ?? "") + (h.curseforge ?? ""))}
          {@const has = isInstalled(h)}
          <li class="tile" class:ok={has} style="--c: var(--col-mods)">
            <div class="head">
              {#if h.iconUrl}<img src={h.iconUrl} alt="" width="48" height="48" loading="lazy" />{:else}<span class="ph"></span>{/if}
              <div class="min">
                <div class="name" title={h.title}>{h.title}{#if kind === "mod" && /sodium|iris|lithium/i.test(h.title)}<span class="rec">⭐ {t("Recomendado")}</span>{/if}</div>
                <div class="meta">{h.author}</div>
                <div class="meta dl">
                  {#if h.modrinth}<span title={t("En Modrinth")}><SourceLogo source="modrinth" /></span>{/if}
                  {#if h.curseforge}<span title={t("En CurseForge")}><SourceLogo source="curseforge" size={14} /></span>{/if}
                  ⬇ {fmt(h.downloads)}
                </div>
              </div>
            </div>
            <div class="about">{h.description}</div>
            <div class="acts">
            <button
              class={has ? "done" : "tinted"}
              style="--c: var(--col-mods)"
              disabled={has || working.has(h.key)}
              title={has ? "" : t("Se instala desde {source}", { source: installFrom(h, preferred).source === "curseforge" ? "CurseForge" : "Modrinth" })}
              onclick={() => install(h)}
            >
              {has ? t("Instalado") : working.has(h.key) ? t("Instalando…") : t("Instalar")}
            </button>
            <button
              class="more-btn"
              title={t("Elegir sitio y versión")}
              aria-label={t("Elegir sitio y versión")}
              disabled={working.has(h.key)}
              onclick={() => openPicker(h)}>⋯</button
            >
            </div>
          </li>
        {/each}
      </ul>
      {#if loading}<p class="d">{t("Buscando…")}</p>{/if}
      {#if !loading && hits.length === 0 && !error}<p class="d empty">{t("Sin resultados.")}</p>{/if}
      {#if more && !loading && tab === "search"}<button class="secondary more" onclick={() => search(true)}>{t("Cargar más")}</button>{/if}
    {:else}
      <div class="upd">
        <button class="secondary" onclick={checkUpdates} disabled={checking || !installed.length}>
          {checking ? t("Buscando…") : t("Buscar actualizaciones")}
        </button>
        {#if updates}
          <span class="faint">{t("{n} con versión nueva", { n: updates.length })}</span>
          <button class="tinted" style="--c: var(--col-mods)" onclick={applyUpdates} disabled={checking}>{t("Actualizar todo")}</button>
        {/if}
      </div>
      {#if updates}
        <ul class="updlist">
          {#each updates as u (u.file)}<li><SourceLogo source={u.source} /> {u.title} → <b>{u.versionName}</b></li>{/each}
        </ul>
      {/if}
      <ul class="list">
        {#each installed as a (a.file)}
          <li class="card row" class:off={!a.enabled}>
            {#if a.iconUrl}<img src={a.iconUrl} alt="" width="40" height="40" loading="lazy" />{:else}<span class="ph"></span>{/if}
            <div class="info">
              <b>
                {#if a.source === "modrinth" || a.source === "curseforge"}<SourceLogo source={a.source} size={13} />{/if}
                {a.title ?? a.file}
              </b>
              <div class="d">
                {a.file} · {mb(a.size)}
              </div>
            </div>
            <input
              type="checkbox"
              checked={a.enabled}
              disabled={working.has(a.file)}
              onchange={() => toggle(a)}
              title={t("Activo")}
              aria-label={t("Activo")}
            />
            <button class="danger" disabled={working.has(a.file)} onclick={() => remove(a)}>
              {confirmDel === a.file ? t("¿Borrar? No se puede deshacer") : t("Borrar")}
            </button>
          </li>
        {/each}
      </ul>
      {#if installed.length === 0}<p class="d empty">{t("No hay nada instalado de este tipo.")}</p>{/if}
    {/if}
  {/if}
</div>

{#if picker}
  <div class="overlay" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) picker = null; }}>
    <div class="modal" role="dialog" aria-modal="true" aria-label={t("Elegir sitio y versión")}>
      <header class="mhead">
        {#if picker.hit.iconUrl}<img src={picker.hit.iconUrl} alt="" width="40" height="40" />{:else}<span class="ph"></span>{/if}
        <div class="min">
          <b class="mtitle">{picker.hit.title}</b>
          <div class="meta">{t("Elige de dónde y qué versión instalar.")}</div>
        </div>
        <button class="ghost close" aria-label={t("Cancelar")} onclick={() => (picker = null)}>✕</button>
      </header>
      <div class="segmented" role="tablist" aria-label={t("Fuente")}>
        <button class="dot" style="--c: #3fa66b" role="tab" aria-selected={picker.source === "modrinth"} disabled={!picker.hit.modrinth} onclick={() => pickSource("modrinth")}>
          <SourceLogo source="modrinth" /> Modrinth
        </button>
        <button class="dot" style="--c: #e06a35" role="tab" aria-selected={picker.source === "curseforge"} disabled={!picker.hit.curseforge} onclick={() => pickSource("curseforge")}>
          <SourceLogo source="curseforge" size={14} /> CurseForge
        </button>
      </div>
      <div class="vlist">
        {#if pickError}
          <p class="err">{pickError}</p>
        {:else if !pickList}
          <p class="d">{t("Cargando versiones…")}</p>
        {:else if pickList.length === 0}
          <p class="d">{t("No hay versiones para la versión de Minecraft de este perfil.")}</p>
        {:else}
          {#each pickList as v (v.versionId)}
            <div class="vrow">
              <div class="min">
                <div class="vname">{v.name}</div>
                <div class="meta">{v.filename}</div>
              </div>
              <span class="badge {v.versionType === 'release' ? 'success' : v.versionType === 'beta' ? 'warning' : 'danger'}">{v.versionType}</span>
              <button class="tinted" style="--c: var(--col-mods)" onclick={() => installVersion(v)}>{t("Instalar")}</button>
            </div>
          {/each}
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .page {
    max-width: 1100px;
  }
  .d {
    color: var(--text-dim);
    font-size: 13px;
    margin: 0;
  }
  .empty {
    text-align: center;
    padding: 30px 0;
  }
  .target {
    display: flex;
    align-items: flex-end;
    gap: 8px;
  }
  .grow {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .grow select {
    min-height: 42px;
  }
  .chip {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 42px;
    padding: 0 14px;
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: 8px;
    font-size: 12px;
    color: var(--text-dim);
  }
  .chip .v {
    color: var(--col-play);
    font-size: 14px;
  }
  .chip .l {
    color: var(--col-profiles);
    font-size: 14px;
  }
  .find {
    display: flex;
    gap: 10px;
    align-items: center;
  }
  .go {
    min-height: 44px;
    min-width: 130px;
  }
  .tabrow {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 12px;
    border-bottom: 1px solid var(--border);
  }
  .tabrow .utabs {
    border-bottom: 0;
  }
  .tabrow .segmented {
    margin-bottom: 6px;
  }
  .min {
    min-width: 0;
  }
  .dl {
    font-weight: 600;
    margin-top: 4px;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .dl span {
    display: inline-flex;
  }
  .info b {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .more {
    align-self: center;
  }
  .list {
    list-style: none;
    padding: 0;
    margin: 0;
    display: grid;
    /* Sin esto, una descripción larga ensancha la fila y el botón queda fuera. */
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 14px;
    min-width: 0;
  }
  .row > button {
    flex: none;
  }
  .row.off {
    opacity: 0.6;
  }
  .row img,
  .row .ph {
    width: 40px;
    height: 40px;
    border-radius: 10px;
    flex: none;
    background: var(--bg-card-alt);
  }
  .info {
    flex: 1;
    min-width: 0;
  }
  .info .d {
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .note {
    color: var(--accent);
  }
  .acts {
    display: flex;
    gap: 8px;
  }
  .acts > button:first-child {
    flex: 1;
    min-height: 34px;
    font-size: 12px;
    font-weight: 700;
  }
  .acts .done {
    background: #1f9d55;
    color: #fff;
    opacity: 1;
  }
  .more-btn {
    width: 38px;
    min-height: 34px;
    padding: 0;
    font-size: 16px;
    font-weight: 700;
    color: var(--text-dim);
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
    width: min(560px, calc(100vw - 40px));
    max-height: calc(100vh - 80px);
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 20px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-strong);
    border-radius: 16px;
    box-shadow: 0 0 40px rgba(0, 0, 0, 0.6);
  }
  .mhead {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .mhead img,
  .mhead .ph {
    width: 40px;
    height: 40px;
    border-radius: 10px;
    background: var(--bg-card-alt);
    flex: none;
  }
  .mhead .min {
    flex: 1;
  }
  .mtitle {
    font-size: 16px;
  }
  .meta {
    color: var(--text-dim);
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .close {
    min-height: 32px;
    width: 32px;
    padding: 0;
  }
  .modal .segmented {
    align-self: flex-start;
  }
  .vlist {
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 120px;
  }
  .vrow {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .vrow .min {
    flex: 1;
  }
  .vname {
    font-weight: 600;
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .vrow button {
    min-height: 32px;
    font-size: 12px;
  }
  .err {
    color: var(--danger);
  }
  .rec {
    margin-left: 8px;
    padding: 1px 5px;
    border-radius: 4px;
    background: #26f5a524;
    color: #f5a524;
    font-size: 10px;
    font-weight: 700;
    vertical-align: middle;
  }
  .cat {
    flex: none;
    width: auto;
    max-width: 180px;
  }
  .upd {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 10px;
  }
  .updlist {
    margin: 0 0 12px;
    padding-left: 4px;
    list-style: none;
    font-size: 12px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
</style>
