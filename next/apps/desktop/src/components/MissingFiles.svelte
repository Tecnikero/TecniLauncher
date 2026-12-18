<script lang="ts">
  // Archivos que el modpack no pudo bajar (su autor bloqueó la descarga fuera de CurseForge).
  // Como en el launcher de siempre: abres la página, lo bajas con tu navegador y «Listo» lo busca en
  // Descargas y lo copia al perfil si es el archivo correcto (mismo hash). Igual en Windows, Linux y macOS.
  import { t } from "../lib/i18n";
  import { modpacksCollect, modpacksMissing, modpacksOpenPage } from "../lib/api";
  import { toPlayError } from "../lib/play";
  import { toast } from "../lib/toast.svelte";
  import type { ManualFile } from "../lib/types";

  let { profileId, files }: { profileId: string; files: ManualFile[] } = $props();

  let missing = $state<ManualFile[]>([]);
  let busy = $state(false);
  $effect(() => {
    missing = files;
    void modpacksMissing(profileId).then((m) => (missing = m), () => {});
  });

  async function open(m: ManualFile) {
    try {
      await modpacksOpenPage(profileId, m.sha1);
    } catch (e) {
      toast.error(toPlayError(e).message);
    }
  }
  async function openAll() {
    // De a poco: abrir muchas pestañas de golpe hace que el navegador bloquee algunas.
    for (const m of missing.filter((x) => x.url).slice(0, 10)) {
      await open(m);
      await new Promise((r) => setTimeout(r, 400));
    }
  }
  async function collect(pick: boolean) {
    busy = true;
    try {
      const r = await modpacksCollect(profileId, pick);
      if (!r) return;
      missing = r.missing;
      if (!r.missing.length) toast.ok(t("Listo: el modpack ya tiene todos sus archivos."));
      else if (r.found.length) toast.info(t("Copiados {n}. Faltan {m}.", { n: r.found.length, m: r.missing.length }));
      else toast.info(t("No encontré ninguno en Descargas. Bájalos desde su página y vuelve a pulsar «Listo»."));
    } catch (e) {
      toast.error(toPlayError(e).message);
    } finally {
      busy = false;
    }
  }
</script>

{#if missing.length}
  <div class="warn">
    <b>{t("Faltan {n} archivos que su autor solo deja bajar desde CurseForge.", { n: missing.length })}</b>
    <div class="d">
      {t("Abre cada página y pulsa Descargar en tu navegador. Cuando termines, pulsa «Listo»: los busco en tu carpeta de Descargas y los pongo en el perfil.")}
    </div>
    <ul>
      {#each missing as m (m.sha1)}
        <li>
          <span class="n">{m.name}</span> <code>{m.folder}/</code>
          {#if m.url}<button class="ghost small" onclick={() => open(m)}>{t("Abrir página")}</button>{/if}
        </li>
      {/each}
    </ul>
    <div class="row">
      <button onclick={() => collect(false)} disabled={busy}>{busy ? t("Buscando…") : t("Listo, ya los bajé")}</button>
      <button class="secondary" onclick={openAll} disabled={busy}>{t("Abrir todas las páginas")}</button>
      <button class="ghost" onclick={() => collect(true)} disabled={busy}>{t("Están en otra carpeta…")}</button>
    </div>
  </div>
{/if}

<style>
  .warn ul {
    margin: 8px 0;
    padding-left: 18px;
  }
  .warn li {
    margin: 2px 0;
  }
  .n {
    word-break: break-all;
  }
  .small {
    padding: 2px 8px;
    font-size: 0.85em;
  }
  .row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
</style>
