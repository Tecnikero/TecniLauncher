<script lang="ts">
  // Descripción completa y galería de un modpack, como en su web. Rust ya la convierte en bloques
  // seguros (kero_modpacks::describe): aquí solo se dibujan, sin HTML. Los enlaces se abren en el
  // navegador del sistema; las imágenes son solo https.
  import { t } from "../lib/i18n";
  import { modpacksDetails, modpacksOpenLink } from "../lib/api";
  import { toPlayError } from "../lib/play";
  import { toast } from "../lib/toast.svelte";
  import type { AddonSource, DescInline, PackDetails } from "../lib/types";

  let { source, packId }: { source: AddonSource; packId: string } = $props();

  let details = $state<PackDetails | null>(null);
  let error = $state<string | null>(null);
  let tab = $state<"desc" | "gallery">("desc");
  let big = $state<number | null>(null);

  $effect(() => {
    const key = source + packId;
    details = null;
    error = null;
    tab = "desc";
    big = null;
    modpacksDetails(source, packId).then(
      (d) => key === source + packId && (details = d),
      (e) => key === source + packId && (error = toPlayError(e).message),
    );
  });

  async function go(url: string) {
    try {
      await modpacksOpenLink(url);
    } catch (e) {
      toast.error(toPlayError(e).message);
    }
  }

  function keys(e: KeyboardEvent) {
    if (big === null || !details) return;
    const n = details.gallery.length;
    if (e.key === "Escape") big = null;
    else if (e.key === "ArrowRight") big = (big + 1) % n;
    else if (e.key === "ArrowLeft") big = (big + n - 1) % n;
  }
</script>

<svelte:window onkeydown={keys} />

{#snippet line(inlines: DescInline[])}
  {#each inlines as i, k (k)}
    {#if i.kind === "text"}
      {#if i.bold && i.italic}<b><i>{i.text}</i></b>{:else if i.bold}<b>{i.text}</b>{:else if i.italic}<i>{i.text}</i>{:else}{i.text}{/if}
    {:else if i.kind === "code"}
      <code>{i.text}</code>
    {:else if i.kind === "link"}
      <a href={i.url} title={i.url} onclick={(e) => { e.preventDefault(); void go(i.url); }}>{i.text}</a>
    {:else}
      <br />
    {/if}
  {/each}
{/snippet}

<div class="desc">
  {#if error}
    <p class="d">{t("No se pudo cargar la descripción.")} <span class="faint">{error}</span></p>
  {:else if !details}
    <p class="d">{t("Cargando descripción…")}</p>
  {:else}
    {#if details.gallery.length}
      <div class="segmented" role="tablist">
        <button type="button" role="tab" aria-selected={tab === "desc"} onclick={() => (tab = "desc")}>{t("Descripción")}</button>
        <button type="button" role="tab" aria-selected={tab === "gallery"} onclick={() => (tab = "gallery")}>
          {t("Galería ({n})", { n: details.gallery.length })}
        </button>
      </div>
    {/if}
    {#if tab === "desc"}
      <article class="body">
        {#each details.body as b, k (k)}
          {#if b.kind === "heading"}
            {#if b.level <= 1}<h3>{@render line(b.inlines)}</h3>{:else if b.level === 2}<h4>{@render line(b.inlines)}</h4>{:else}<h5>{@render line(b.inlines)}</h5>{/if}
          {:else if b.kind === "paragraph"}
            <p>{@render line(b.inlines)}</p>
          {:else if b.kind === "quote"}
            <blockquote>{@render line(b.inlines)}</blockquote>
          {:else if b.kind === "list"}
            {#if b.ordered}
              <ol>{#each b.items as it, j (j)}<li>{@render line(it)}</li>{/each}</ol>
            {:else}
              <ul>{#each b.items as it, j (j)}<li>{@render line(it)}</li>{/each}</ul>
            {/if}
          {:else if b.kind === "code"}
            <pre>{b.text}</pre>
          {:else if b.kind === "image"}
            {#if b.link}
              <a class="img" href={b.link} title={b.link} onclick={(e) => { e.preventDefault(); void go(b.link!); }}>
                <img src={b.url} alt={b.alt} loading="lazy" referrerpolicy="no-referrer" />
              </a>
            {:else}
              <img class="img" src={b.url} alt={b.alt} loading="lazy" referrerpolicy="no-referrer" />
            {/if}
          {:else}
            <hr />
          {/if}
        {/each}
        {#if !details.body.length}<p class="d">{t("Este modpack no tiene descripción.")}</p>{/if}
      </article>
    {:else}
      <div class="grid">
        {#each details.gallery as g, k (g.url)}
          <button type="button" class="shot" onclick={() => (big = k)} title={g.title}>
            <img src={g.thumb} alt={g.title} loading="lazy" referrerpolicy="no-referrer" />
          </button>
        {/each}
      </div>
    {/if}
  {/if}
</div>

{#if big !== null && details}
  {@const g = details.gallery[big]}
  <div class="lightbox" role="dialog" aria-modal="true" aria-label={g.title || t("Galería")}>
    <button type="button" class="ghost close" onclick={() => (big = null)} aria-label={t("Cerrar")}>✕</button>
    <img src={g.url} alt={g.title} referrerpolicy="no-referrer" />
    {#if g.title}<div class="cap">{g.title}</div>{/if}
    {#if details.gallery.length > 1}
      <div class="nav">
        <button type="button" class="secondary" onclick={() => (big = (big! + details!.gallery.length - 1) % details!.gallery.length)}>←</button>
        <span>{big + 1} / {details.gallery.length}</span>
        <button type="button" class="secondary" onclick={() => (big = (big! + 1) % details!.gallery.length)}>→</button>
      </div>
    {/if}
  </div>
{/if}

<style>
  .desc {
    width: 100%;
    display: grid;
    gap: 12px;
  }
  .body {
    line-height: 1.55;
    overflow-wrap: anywhere;
    max-width: 860px;
  }
  .body h3,
  .body h4,
  .body h5 {
    margin: 18px 0 6px;
  }
  .body h3 {
    font-size: 1.35em;
  }
  .body h4 {
    font-size: 1.15em;
  }
  .body h5 {
    font-size: 1em;
  }
  .body p,
  .body blockquote,
  .body ul,
  .body ol,
  .body pre {
    margin: 0 0 10px;
  }
  .body blockquote {
    border-left: 3px solid var(--border, #555);
    padding-left: 10px;
    color: var(--text-dim);
  }
  .body pre {
    white-space: pre-wrap;
    background: var(--surface-2, rgba(127, 127, 127, 0.12));
    padding: 8px 10px;
    border-radius: 8px;
  }
  .body code {
    background: var(--surface-2, rgba(127, 127, 127, 0.12));
    padding: 0 4px;
    border-radius: 4px;
  }
  .img {
    display: block;
    max-width: 100%;
    margin: 6px 0 12px;
  }
  .img img,
  img.img {
    max-width: 100%;
    height: auto;
    border-radius: 8px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 10px;
  }
  .shot {
    padding: 0;
    border: none;
    background: none;
    cursor: zoom-in;
    border-radius: 8px;
    overflow: hidden;
    aspect-ratio: 16 / 9;
  }
  .shot img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .lightbox {
    position: fixed;
    inset: 0;
    z-index: 50;
    background: rgba(0, 0, 0, 0.85);
    display: grid;
    place-items: center;
    align-content: center;
    gap: 10px;
    padding: 30px;
  }
  .lightbox img {
    width: min(92vw, 1400px);
    max-height: 78vh;
    object-fit: contain;
    border-radius: 8px;
  }
  .lightbox .close {
    position: absolute;
    top: 14px;
    right: 18px;
    font-size: 20px;
    color: #fff;
  }
  .cap,
  .nav span {
    color: #ddd;
  }
  .nav {
    display: flex;
    gap: 12px;
    align-items: center;
  }
</style>
