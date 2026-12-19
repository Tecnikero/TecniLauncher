<script lang="ts">
  import { toast } from "../lib/toast.svelte";
  import { t, tCore } from "../lib/i18n";
  // Modpacks: busca en Modrinth o CurseForge, elige versión e instala. La instalación sigue en
  // segundo plano (Rust) y crea un perfil nuevo en Jugar al terminar. Un perfil creado desde un
  // modpack se puede cambiar de versión («Tus modpacks»), conservando mundos, opciones y mods
  // añadidos. La descripción llega ya como texto (sin HTML) y la galería solo de Modrinth/CurseForge.
  import { onDestroy } from "svelte";
  import {
    addonsSources,
    modpacksCancel,
    modpacksDetails,
    modpacksInstall,
    modpacksInstalled,
    modpacksOpenLink,
    modpacksUpdate,
    modpacksSearch,
    modpacksStatus,
    modpacksVersions,
  } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import MissingFiles from "../components/MissingFiles.svelte";
  import { toPlayError } from "../lib/play";
  import type { AddonSource, InstalledPack, Pack, PackDetails, PackSpan, PackStatus, PackVersion } from "../lib/types";

  let { visible, onInstalled }: { visible: boolean; onInstalled: () => void } = $props();

  let source = $state<AddonSource>("modrinth");
  let curseforge = $state(false);
  let query = $state("");
  let packs = $state<Pack[]>([]);
  let more = $state(false);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let open = $state<Pack | null>(null);
  let versions = $state<PackVersion[]>([]);
  let versionId = $state<string | null>(null);
  let status = $state<PackStatus>({ state: "idle" });
  let details = $state<PackDetails | null>(null);
  let detailsFailed = $state(false);
  let mine = $state<InstalledPack[]>([]);
  /** Imagen de la galería en grande. */
  let zoom = $state<PackDetails["gallery"][number] | null>(null);
  /** Perfil con el cambio de versión pedido (el segundo clic confirma). */
  let confirmUpdate = $state<string | null>(null);
  let timer: ReturnType<typeof setInterval> | null = null;

  void addonsSources().then((s) => (curseforge = s.curseforge)).catch(() => {});

  const busy = $derived(status.state === "working");
  /** Perfiles creados desde el modpack abierto. */
  const owned = $derived(open ? mine.filter((m) => m.source === source && m.packId === open!.id) : []);
  const chosen = $derived(versions.find((v) => v.id === versionId) ?? null);

  let loadedFor = "";
  $effect(() => {
    if (!visible) return;
    if (loadedFor !== source) {
      loadedFor = source;
      void search(false);
    }
    void loadMine();
    void poll();
  });

  async function loadMine() {
    try {
      mine = await modpacksInstalled();
    } catch {
      mine = [];
    }
  }

  async function search(append: boolean) {
    loading = true;
    error = null;
    try {
      const page = await modpacksSearch(source, query, append ? packs.length : 0);
      packs = append ? [...packs, ...page] : page;
      more = page.length === 24;
    } catch (e) {
      error = toPlayError(e).message;
    } finally {
      loading = false;
    }
  }

  async function show(p: Pack) {
    open = p;
    versions = [];
    versionId = null;
    details = null;
    detailsFailed = false;
    confirmUpdate = null;
    error = null;
    const src = source;
    void modpacksDetails(src, p.id)
      .then((d) => {
        if (open?.id === p.id) details = d;
      })
      .catch(() => {
        if (open?.id === p.id) detailsFailed = true;
      });
    try {
      versions = await modpacksVersions(src, p.id);
      versionId = (versions.find((v) => v.versionType === "release") ?? versions[0])?.id ?? null;
    } catch (e) {
      error = toPlayError(e).message;
    }
  }

  /** Abre la ficha de un modpack ya instalado (desde «Tus modpacks»). */
  function showMine(m: InstalledPack) {
    if (source !== m.source) {
      source = m.source;
      loadedFor = m.source;
      void search(false);
    }
    void show({ id: m.packId, title: m.title, description: "", author: "", iconUrl: m.iconUrl, downloads: 0, url: "" });
  }

  async function changeVersion(m: InstalledPack) {
    if (!chosen) return;
    if (confirmUpdate !== m.profileId) {
      confirmUpdate = m.profileId;
      return;
    }
    confirmUpdate = null;
    error = null;
    try {
      status = await modpacksUpdate(m.profileId, chosen.id, chosen.name);
      void poll();
    } catch (e) {
      error = toPlayError(e).message;
    }
  }

  async function poll() {
    const before = status;
    try {
      status = await modpacksStatus();
    } catch {
      // Siguiente ciclo.
    }
    if (status.state === "working") {
      if (!timer) timer = setInterval(poll, 400);
    } else {
      if (timer) clearInterval(timer);
      timer = null;
      if (before.state === "working" && status.state === "done") {
        toast.ok(
          status.updated
            ? t("«{name}» cambió de versión.", { name: status.profileName })
            : t("{title} instalado.", { title: status.title }),
        );
        void loadMine();
        onInstalled();
      }
      if (before.state === "working" && status.state === "failed") toast.error(t("No se pudo instalar el modpack."));
    }
  }
  onDestroy(() => timer && clearInterval(timer));

  async function install() {
    if (!open || !versionId) return;
    error = null;
    try {
      status = await modpacksInstall(source, open.id, versionId, chosen?.name ?? "", open.title, open.iconUrl);
      void poll();
    } catch (e) {
      error = toPlayError(e).message;
    }
  }

  function stepText(s: Extract<PackStatus, { state: "working" }>): string {
    if (s.cancelling) return t("Cancelando…");
    if (s.step === "pack") return t("Descargando el modpack… {v1} MB", { v1: (s.done / 1048576).toFixed(1) });
    if (s.step === "files") return t("Descargando archivos: {v1} de {v2}", { v1: s.done, v2: s.total });
    return s.updating ? t("Cambiando los archivos del perfil…") : t("Creando el perfil…");
  }

  function openLink(i: number) {
    modpacksOpenLink(i).catch((e) => toast.error(toPlayError(e).message));
  }

  const fmt = (n: number) =>
    n >= 1e6 ? `${(n / 1e6).toFixed(1)} M` : n >= 1e3 ? `${Math.round(n / 1e3)} k` : `${n}`;
</script>

{#snippet piece(sp: PackSpan)}
  {#if sp.img}
    {#if sp.link !== undefined}
      <button class="imglink" title={details?.links[sp.link]} onclick={() => openLink(sp.link!)}><img src={sp.img} alt={sp.text} loading="lazy" referrerpolicy="no-referrer" /></button>
    {:else}
      <img src={sp.img} alt={sp.text} loading="lazy" referrerpolicy="no-referrer" />
    {/if}
  {:else if sp.link !== undefined}
    <button class="lnk" class:b={sp.bold} class:i={sp.italic} class:code={sp.code} title={details?.links[sp.link]} onclick={() => openLink(sp.link!)}>{sp.text}</button>
  {:else}
    <span class:b={sp.bold} class:i={sp.italic} class:code={sp.code}>{sp.text}</span>
  {/if}
{/snippet}

<div class="page">
  <header class="page-header">
    <div class="page-icon modpacks"><Icon name="pack" size={20} /></div>
    <div class="page-title">
      <h1>{t("Modpacks")}</h1>
      <p class="sub">{t("Instala un modpack completo: se crea un perfil nuevo listo para jugar.")}</p>
    </div>
  </header>

  {#if status.state !== "idle"}
    <div class="card status {status.state}" role="status">
      {#if status.state === "working"}
        <b>{status.updating ? t("Cambiando de versión «{name}»", { name: status.title }) : t("Instalando {title}", { title: status.title })}</b>
        <div class="d">{stepText(status)}</div>
        <progress max={status.total || 1} value={status.step === "files" ? status.done : undefined}></progress>
        <button class="secondary" onclick={() => modpacksCancel().then((s) => (status = s))} disabled={status.cancelling}>{t("Cancelar")}</button>
      {:else if status.state === "done" && status.updated}
        <b>{t("«{name}» cambió de versión.", { name: status.profileName })}</b>
        <div class="d">{t("Tus mundos, tus opciones y los mods que añadiste siguen ahí.")}</div>
        <MissingFiles profileId={status.profileId} files={status.manual} />
      {:else if status.state === "done"}
        <b>{t("{title} instalado.", { title: status.title })}</b>
        <div class="d">{t("Perfil «{name}» creado en Jugar.", { name: status.profileName })}</div>
        <MissingFiles profileId={status.profileId} files={status.manual} />
      {:else if status.state === "failed"}
        <b>{t("No se pudo terminar con {title}.", { title: status.title })}</b>
        <div>{tCore(status.error.message)}</div>
      {:else if status.state === "cancelled"}
        <b>{t("{title}: cancelado.", { title: status.title })}</b> <span class="d">{t("No quedó nada a medias.")}</span>
      {/if}
    </div>
  {/if}

  {#if error}<p class="err" role="alert">{error}</p>{/if}

  {#if open}
    <div class="card detail">
      <button class="ghost back" onclick={() => (open = null)}><Icon name="back" size={16} /> {t("← Volver").replace("← ", "")}</button>
      <div class="top">
        {#if open.iconUrl}<img src={open.iconUrl} alt="" width="64" height="64" />{:else}<span class="ph big"></span>{/if}
        <div>
          <h2>{open.title}</h2>
          {#if open.author}<div class="d">{t("por {author} · {n} descargas", { author: open.author, n: fmt(open.downloads) })}</div>{/if}
        </div>
      </div>
      {#if open.description && !details?.blocks.length}<p>{open.description}</p>{/if}
      {#if versions.length && owned.length}
        <div class="owned">
          {#each owned as m (m.profileId)}
            <div class="own">
              <div class="min">
                <b>{t("Lo tienes en «{name}»", { name: m.profileName })}</b>
                <div class="d">{m.versionName ? t("Versión instalada: {v}", { v: m.versionName }) : t("Versión instalada: desconocida")}</div>
              </div>
              {#if chosen && chosen.id !== m.versionId}
                <button class="tinted" style="--c: var(--col-modpacks)" disabled={busy} onclick={() => changeVersion(m)}>
                  {confirmUpdate === m.profileId ? t("¿Cambiar a {v}?", { v: chosen.name }) : t("Cambiar a esta versión")}
                </button>
              {:else}
                <span class="d">{t("Ya tiene esta versión")}</span>
              {/if}
            </div>
            {#if confirmUpdate === m.profileId}
              <p class="d note">{t("Se conservan tus mundos, tus opciones y los mods que añadiste. La configuración del modpack se reemplaza por la de la versión elegida.")}</p>
            {/if}
          {/each}
        </div>
      {/if}
      {#if versions.length}
        <label class="pick">
          <span class="field-label">{t("Versión")}</span>
          <select bind:value={versionId} disabled={busy}>
            {#each versions as v (v.id)}
              <option value={v.id}>
                {v.name}{v.gameVersions.length ? ` · ${v.gameVersions.join(", ")}` : ""}{v.versionType !== "release" ? ` (${v.versionType})` : ""}
              </option>
            {/each}
          </select>
        </label>
        <button class="tinted go" style="--c: var(--col-modpacks)" disabled={busy || !versionId} onclick={install}>
          {busy ? t("Instalando otro modpack…") : owned.length ? t("Instalar como perfil nuevo") : t("Instalar")}
        </button>
      {:else if !error}
        <p class="d">{t("Cargando versiones…")}</p>
      {/if}
      {#if details?.gallery.length}
        <div class="gallery" aria-label={t("Galería")}>
          {#each details.gallery as g (g.url)}
            <button class="shot" title={g.title} onclick={() => (zoom = g)}>
              <img src={g.thumb} alt={g.title} loading="lazy" />
            </button>
          {/each}
        </div>
      {/if}
      {#if details?.blocks.length}
        <div class="about-long">
          {#each details.blocks as b, i (i)}
            {#if b.kind === "h"}
              <h3 class="h{Math.min(Math.max(b.level, 1), 4)}">{#each b.spans as sp, j (j)}{@render piece(sp)}{/each}</h3>
            {:else if b.kind === "li"}
              <p class="li">• {#each b.spans as sp, j (j)}{@render piece(sp)}{/each}</p>
            {:else if b.kind === "quote"}
              <blockquote>{#each b.spans as sp, j (j)}{@render piece(sp)}{/each}</blockquote>
            {:else}
              <p>{#each b.spans as sp, j (j)}{@render piece(sp)}{/each}</p>
            {/if}
          {/each}
        </div>
      {:else if !details && !detailsFailed}
        <p class="d">{t("Cargando descripción…")}</p>
      {/if}
    </div>
    {#if zoom}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="zoom" onclick={() => (zoom = null)}>
        <figure>
          <img src={zoom.url} alt={zoom.title} />
          {#if zoom.title}<figcaption>{zoom.title}</figcaption>{/if}
        </figure>
        <button class="secondary" onclick={() => (zoom = null)}>{t("Cerrar")}</button>
      </div>
    {/if}
  {:else}
    {#if mine.length}
      <section class="mine">
        <h2 class="small">{t("Tus modpacks")}</h2>
        <ul>
          {#each mine as m (m.profileId)}
            <li>
              {#if m.iconUrl}<img src={m.iconUrl} alt="" width="32" height="32" />{:else}<span class="ph sm"></span>{/if}
              <div class="min">
                <div class="name" title={m.title}>{m.profileName}</div>
                <div class="meta">{m.title}{m.versionName ? ` · ${m.versionName}` : ""}</div>
              </div>
              <button class="secondary" disabled={m.source === "curseforge" && !curseforge} onclick={() => showMine(m)}>{t("Versiones")}</button>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
    <form class="find" onsubmit={(e) => { e.preventDefault(); void search(false); }}>
      <div class="searchbox">
        <Icon name="search" size={16} />
        <input type="search" placeholder={t("Buscar modpacks…")} bind:value={query} />
      </div>
      <div class="segmented" role="tablist" aria-label={t("Fuente")}>
        <button type="button" class="dot" style="--c: #3fa66b" role="tab" aria-selected={source === "modrinth"} onclick={() => (source = "modrinth")}>{t("Modrinth")}</button>
        <button
          type="button"
          class="dot"
          style="--c: #e06a35"
          role="tab"
          aria-selected={source === "curseforge"}
          disabled={!curseforge}
          title={curseforge ? "" : t("Esta compilación no incluye la clave de CurseForge")}
          onclick={() => (source = "curseforge")}
        >
          {t("CurseForge")}
        </button>
      </div>
      <button class="tinted go" style="--c: var(--col-modpacks)" type="submit" disabled={loading}>{t("Buscar")}</button>
    </form>
    <ul class="cards">
      {#each packs as p (p.id)}
        <li class="tile" style="--c: var(--col-modpacks)">
          <div class="head">
            {#if p.iconUrl}<img src={p.iconUrl} alt="" width="48" height="48" loading="lazy" />{:else}<span class="ph"></span>{/if}
            <div class="min">
              <div class="name" title={p.title}>{p.title}</div>
              <div class="meta">{p.author}</div>
              <div class="meta dl">⬇ {fmt(p.downloads)}</div>
            </div>
          </div>
          <div class="about">{p.description}</div>
          <button class="tinted" style="--c: var(--col-modpacks)" onclick={() => show(p)}>{t("Ver")}</button>
        </li>
      {/each}
    </ul>
    {#if loading}<p class="d">{t("Buscando…")}</p>{/if}
    {#if !loading && packs.length === 0 && !error}<p class="d empty">{t("Sin resultados.")}</p>{/if}
    {#if more && !loading}<button class="secondary more" onclick={() => search(true)}>{t("Cargar más")}</button>{/if}
  {/if}
</div>

<style>
  .page {
    max-width: 1100px;
  }
  h2 {
    margin: 0;
    font-size: 20px;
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
  .find {
    display: flex;
    gap: 10px;
    align-items: center;
  }
  .go {
    min-height: 44px;
    min-width: 130px;
  }
  .min {
    min-width: 0;
  }
  .dl {
    font-weight: 600;
    margin-top: 2px;
  }
  .more {
    align-self: center;
  }
  .ph.big {
    width: 72px;
    height: 72px;
    border-radius: 14px;
    background: var(--bg-card-alt);
    flex: none;
  }
  .detail {
    padding: 18px;
    display: grid;
    gap: 14px;
    justify-items: start;
  }
  .back {
    padding: 0 10px;
  }
  .top {
    display: flex;
    gap: 16px;
    align-items: center;
  }
  .top img {
    border-radius: 14px;
    width: 72px;
    height: 72px;
  }
  .detail > p {
    color: var(--text-dim);
  }
  .pick {
    display: flex;
    flex-direction: column;
    min-width: 320px;
    max-width: 100%;
  }
  .status {
    padding: 16px 18px;
    display: grid;
    gap: 8px;
    justify-items: start;
    border-left: 3px solid var(--col-modpacks);
  }
  .status progress {
    width: 100%;
    accent-color: var(--col-modpacks);
  }
  .status.failed {
    color: var(--danger);
    border-left-color: var(--danger);
  }
  .status.done {
    border-left-color: var(--success);
  }
  .err {
    color: var(--danger);
  }
  .owned {
    display: grid;
    gap: 8px;
    width: 100%;
  }
  .own {
    display: flex;
    gap: 12px;
    align-items: center;
    justify-content: space-between;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--bg-card-alt);
  }
  .note {
    max-width: 640px;
  }
  .gallery {
    display: flex;
    gap: 8px;
    overflow-x: auto;
    width: 100%;
    padding-bottom: 4px;
  }
  .shot {
    flex: none;
    padding: 0;
    border-radius: 8px;
    overflow: hidden;
    background: var(--bg-card-alt);
  }
  .shot img {
    display: block;
    height: 110px;
    width: auto;
  }
  .about-long {
    width: 100%;
    max-width: 820px;
    color: var(--text-dim);
    font-size: 13.5px;
    line-height: 1.55;
    overflow-wrap: anywhere;
  }
  /* Saltos de línea forzados (`<br>`) dentro del texto. */
  .about-long span {
    white-space: pre-line;
  }
  .about-long h3 {
    margin: 16px 0 6px;
    color: var(--text);
  }
  .about-long h3.h1 {
    font-size: 20px;
  }
  .about-long h3.h2 {
    font-size: 17px;
  }
  .about-long h3.h3,
  .about-long h3.h4 {
    font-size: 15px;
  }
  .about-long p {
    margin: 0 0 9px;
  }
  .about-long .li {
    padding-left: 12px;
    margin-bottom: 4px;
  }
  .about-long blockquote {
    margin: 0 0 9px;
    padding: 4px 12px;
    border-left: 3px solid var(--bg-card-alt);
  }
  .about-long img {
    max-width: 100%;
    height: auto;
    vertical-align: middle;
    border-radius: 4px;
  }
  .about-long .b {
    font-weight: 700;
    color: var(--text);
  }
  .about-long .i {
    font-style: italic;
  }
  .about-long .code {
    font-family: ui-monospace, monospace;
    font-size: 12.5px;
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--bg-card-alt);
  }
  .about-long .lnk {
    all: unset;
    color: var(--col-modpacks);
    cursor: pointer;
    white-space: pre-line;
  }
  .about-long .lnk:hover,
  .about-long .lnk:focus-visible {
    text-decoration: underline;
  }
  .about-long .imglink {
    all: unset;
    cursor: pointer;
    display: inline-block;
    vertical-align: middle;
  }
  .about-long .imglink:focus-visible {
    outline: 2px solid var(--col-modpacks);
  }
  .zoom {
    position: fixed;
    inset: 0;
    z-index: 50;
    background: rgb(0 0 0 / 0.8);
    display: grid;
    place-items: center;
    align-content: center;
    gap: 12px;
    padding: 24px;
  }
  .zoom figure {
    margin: 0;
    display: grid;
    gap: 8px;
    justify-items: center;
  }
  .zoom img {
    max-width: 100%;
    max-height: 75vh;
    border-radius: 10px;
  }
  .zoom figcaption {
    color: #fff;
    font-size: 13px;
  }
  .mine {
    margin-bottom: 16px;
  }
  .mine h2.small {
    font-size: 15px;
    margin: 0 0 8px;
  }
  .mine ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  .mine li {
    display: flex;
    gap: 10px;
    align-items: center;
    padding: 8px 12px;
    border-radius: 10px;
    background: var(--bg-card);
  }
  .mine li .min {
    flex: 1;
  }
  .mine li img {
    border-radius: 8px;
  }
  .ph.sm {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    background: var(--bg-card-alt);
    flex: none;
  }
</style>
