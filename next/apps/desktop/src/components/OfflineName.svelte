<script lang="ts">
  import { t } from "../lib/i18n";
  // Nombre de jugador offline: se guarda en `Data/config.json` de la carpeta abierta en Jugar.
  // Lo usan Ajustes › Cuenta y la barra de Jugar cuando aún no hay un nombre válido.
  import { setOfflineName } from "../lib/api";
  import { playerNameError } from "../lib/play";
  import type { LibraryView, ProfileError } from "../lib/types";

  let {
    library,
    onSaved,
    idPrefix = "on",
    compact = false,
  }: {
    library: LibraryView;
    onSaved: (view: LibraryView) => void;
    idPrefix?: string;
    compact?: boolean;
  } = $props();

  let name = $state("");
  let touched = $state(false);
  let saving = $state(false);
  let error = $state<string | null>(null);
  let done = $state<string | null>(null);

  // Al abrir otra carpeta (o guardar), se muestra el nombre guardado.
  $effect(() => {
    name = library.offlineName ?? "";
    touched = false;
  });

  const fieldError = $derived(touched ? playerNameError(name) : null);
  const unchanged = $derived(name.trim() === (library.offlineName ?? ""));

  async function save(e: SubmitEvent) {
    e.preventDefault();
    touched = true;
    done = null;
    error = null;
    if (playerNameError(name) || saving) return;
    saving = true;
    try {
      const r = await setOfflineName(name.trim(), library.revision);
      done = r.written ? t("Nombre guardado.") : t("Ese ya era tu nombre.");
      onSaved(r.library);
    } catch (err) {
      const pe = err as ProfileError;
      error = pe.fields?.[0]?.message ?? pe.message ?? String(err);
      if (pe.code === "changed") error = t("Los datos cambiaron mientras tanto. Vuelve a intentarlo.");
    } finally {
      saving = false;
    }
  }
</script>

<form class="on" class:compact onsubmit={save} novalidate>
  <label for="{idPrefix}-name">{t("Nombre de jugador offline")}</label>
  <div class="line">
    <input
      id="{idPrefix}-name"
      bind:value={name}
      oninput={() => {
        touched = true;
        done = null;
      }}
      maxlength="16"
      autocomplete="off"
      spellcheck="false"
      aria-invalid={fieldError || error ? "true" : undefined}
      aria-describedby="{idPrefix}-help{fieldError || error ? ` ${idPrefix}-err` : ''}"
    />
    <button class="primary" type="submit" disabled={saving || (unchanged && !!library.offlineName)}>
      {saving ? t("Guardando…") : t("Guardar")}
    </button>
  </div>
  {#if fieldError || error}<p id="{idPrefix}-err" class="ferr" role="alert">{fieldError ?? error}</p>{/if}
  {#if done}<p class="ok" role="status">{done}</p>{/if}
  <p id="{idPrefix}-help" class="help">
    {t("De 3 a 16 caracteres: letras sin acentos, números o _. Se guarda en Data/config.json.")}
  </p>
</form>

<style>
  .on {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  label {
    font-weight: 600;
    font-size: 13px;
  }

  .line {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  input {
    font: inherit;
    color: var(--text);
    height: 36px;
    width: 220px;
    padding: 0 10px;
    border-radius: 9px;
    border: 1px solid var(--border-strong);
    background: var(--bg-card);
  }

  .compact input {
    height: 32px;
    width: 170px;
  }

  input[aria-invalid="true"] {
    border-color: var(--danger);
  }

  .ferr {
    color: var(--danger);
    font-size: 12px;
    margin: 0;
  }

  .ok {
    color: var(--success);
    font-size: 12px;
    margin: 0;
  }

  .help {
    color: var(--text-dim);
    font-size: 12px;
    margin: 0;
  }
</style>
