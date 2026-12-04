<script lang="ts">
  import { builtinIcon } from "../lib/icons";
  import type { IconView } from "../lib/types";

  let { icon, name }: { icon: IconView; name: string } = $props();

  // Solo iconos incluidos en la app. Los remotos no se cargan: se muestra la inicial.
  const src = $derived(icon.kind === "builtin" ? builtinIcon(icon.index) : undefined);
  const initial = $derived((name.trim()[0] ?? "?").toUpperCase());
  const title = $derived(
    icon.kind === "remote" ? "Icono remoto: no se descarga en esta fase" : undefined,
  );
</script>

<div class="icon" {title}>
  {#if src}
    <img {src} alt="" width="40" height="40" />
  {:else}
    <span class="initial">{initial}</span>
    {#if icon.kind === "remote"}<span class="remote-dot" aria-label="icono remoto no cargado"></span>{/if}
  {/if}
</div>

<style>
  .icon {
    position: relative;
    width: 44px;
    height: 44px;
    flex-shrink: 0;
    border-radius: 9px;
    background: var(--bg-card-alt);
    border: 1px solid var(--border);
    display: grid;
    place-items: center;
  }

  img {
    image-rendering: pixelated;
    width: 32px;
    height: 32px;
  }

  .initial {
    font-weight: 700;
    color: var(--text-dim);
  }

  .remote-dot {
    position: absolute;
    right: -3px;
    bottom: -3px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--text-faint);
    border: 2px solid var(--bg-card);
  }
</style>
