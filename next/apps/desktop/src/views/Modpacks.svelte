<script lang="ts">
  import { toast } from "../lib/toast.svelte";
  import { t, tCore } from "../lib/i18n";
  // Modpacks: busca en Modrinth o CurseForge, elige versión e instala. La instalación sigue en
  // segundo plano (Rust) y crea un perfil nuevo en Jugar al terminar.
  import { onDestroy } from "svelte";
  import {
    addonsSources,
    modpacksCancel,
    modpacksInstall,
    modpacksSearch,
    modpacksStatus,
    modpacksVersions,
  } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import { toPlayError } from "../lib/play";
  import type { AddonSource, Pack, PackStatus, PackVersion } from "../lib/types";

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
  let timer: ReturnType<typeof setInterval> | null = null;

  void addonsSources().then((s) => (curseforge = s.curseforge)).catch(() => {});

  const busy = $derived(status.state === "working");

  let loadedFor = "";
  $effect(() => {
    if (!visible) return;
    if (loadedFor !== source) {
      loadedFor = source;
      void search(false);
    }
    void poll();
  });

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
    error = null;
    try {
      versions = await modpacksVersions(source, p.id);
      versionId = (versions.find((v) => v.versionType === "release") ?? versions[0])?.id ?? null;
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
        toast.ok(t("{title} instalado.", { title: status.title }));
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
      status = await modpacksInstall(source, open.id, versionId, open.title, open.iconUrl);
      void poll();
    } catch (e) {
      error = toPlayError(e).message;
    }
  }

  function stepText(s: Extract<PackStatus, { state: "working" }>): string {
    if (s.cancelling) return t("Cancelando…");
    if (s.step === "pack") return t("Descargando el modpack… {v1} MB", { v1: (s.done / 1048576).toFixed(1) });
    if (s.step === "files") return t("Descargando archivos: {v1} de {v2}", { v1: s.done, v2: s.total });
    return t("Creando el perfil…");
  }

  const fmt = (n: number) =>
    n >= 1e6 ? `${(n / 1e6).toFixed(1)} M` : n >= 1e3 ? `${Math.round(n / 1e3)} k` : `${n}`;
</script>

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
        <b>{t("Instalando {title}", { title: status.title })}</b>
        <div class="d">{stepText(status)}</div>
        <progress max={status.total || 1} value={status.step === "files" ? status.done : undefined}></progress>
        <button class="secondary" onclick={() => modpacksCancel().then((s) => (status = s))} disabled={status.cancelling}>{t("Cancelar")}</button>
      {:else if status.state === "done"}
        <b>{t("{title} instalado.", { title: status.title })}</b>
        <div class="d">{t("Perfil «{name}» creado en Jugar.", { name: status.profileName })}</div>
        {#if status.manual.length}
          <div class="warn">
            {t("Baja estos archivos a mano y ponlos en la carpeta del perfil:")}
            <ul>
              {#each status.manual as m}
                <li>{m.name} → <code>{m.folder}/</code>{#if m.url} · <span class="d">{m.url}</span>{/if}</li>
              {/each}
            </ul>
          </div>
        {/if}
      {:else if status.state === "failed"}
        <b>{t("No se pudo instalar {title}.", { title: status.title })}</b>
        <div>{tCore(status.error.message)}</div>
      {:else if status.state === "cancelled"}
        <b>{t("Instalación de {title} cancelada.", { title: status.title })}</b> <span class="d">{t("No quedó nada a medias.")}</span>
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
          <div class="d">{t("por {author} · {n} descargas", { author: open.author, n: fmt(open.downloads) })}</div>
        </div>
      </div>
      <p>{open.description}</p>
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
          {busy ? t("Instalando otro modpack…") : t("Instalar")}
        </button>
      {:else if !error}
        <p class="d">{t("Cargando versiones…")}</p>
      {/if}
    </div>
  {:else}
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
  .warn ul {
    margin: 6px 0 0;
    padding-left: 18px;
  }
  .err {
    color: var(--danger);
  }
</style>
