<script lang="ts">
  import { t } from "../lib/i18n";
  import { builtinIcon } from "../lib/icons";
  import type { IconView } from "../lib/types";

  let {
    icon,
    name,
    size = "md",
  }: { icon: IconView; name: string; size?: "md" | "lg" } = $props();

  // Solo iconos incluidos en la app. Los remotos no se cargan: se muestra la inicial.
  const src = $derived(icon.kind === "builtin" ? builtinIcon(icon.index) : undefined);
  const initial = $derived((name.trim()[0] ?? "?").toUpperCase());
  const title = $derived(
    icon.kind === "remote" ? t("Icono de Modrinth") : undefined,
  );
</script>

<div class="icon {size}" {title}>
  {#if src}
    <img {src} alt="" width="40" height="40" />
  {:else}
    <span class="initial">{initial}</span>
    {#if icon.kind === "remote"}<span class="remote-dot" aria-label={t("icono remoto no cargado")}></span>{/if}
  {/if}
</div>

<style>
  .icon {
    position: relative;
    width: 38px;
    height: 38px;
    flex-shrink: 0;
    border-radius: 9px;
    background: var(--bg-card-alt);
    display: grid;
    place-items: center;
  }

  img {
    image-rendering: pixelated;
    width: 38px;
    height: 38px;
    border-radius: 9px;
  }

  .initial {
    font-weight: 700;
    color: var(--text-dim);
  }

  .icon.lg {
    width: 72px;
    height: 72px;
    border-radius: 16px;
  }

  .icon.lg img {
    width: 72px;
    height: 72px;
    border-radius: 16px;
  }

  .icon.lg .initial {
    font-size: 28px;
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
