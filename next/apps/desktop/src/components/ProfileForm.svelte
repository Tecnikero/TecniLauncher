<script lang="ts">
  import { loadSysmem, sysmem } from "../lib/sysmem.svelte";
  import { t } from "../lib/i18n";
  // «Crear perfil» y «Editar perfil». La lógica está en `lib/profileForm.ts` y la validación
  // de verdad en Rust (`kero-profiles`). Cancelar no escribe nada.
  import { onMount, tick, untrack } from "svelte";
  import { createProfile, loaderVersions, minecraftVersions, optionsGet, updateProfile } from "../lib/api";
  import { builtinIcon } from "../lib/icons";
  import {
    BUILTIN_ICONS,
    LOADERS,
    MAX_NAME_CHARS,
    emptyForm,
    errorTitle,
    fieldErrors,
    formFromProfile,
    generalError,
    memoryOptions,
    modeFor,
    once,
    toInput,
    toProfileError,
    withoutField,
    type FormMode,
    type FormState,
  } from "../lib/profileForm";
  import type { LibraryProfile, ProfileError, ProfileField, SaveResult } from "../lib/types";
  import Icon from "./Icon.svelte";

  let {
    profile = null,
    revision,
    onClose,
    onSaved,
  }: {
    /** `null` = crear; un perfil = editarlo. */
    profile?: LibraryProfile | null;
    /** Revisión de la carpeta que se ve en Jugar. */
    revision: number;
    onClose: () => void;
    onSaved: (result: SaveResult) => void;
  } = $props();

  // El formulario se abre con una copia tomada una sola vez: cancelar no toca la lista de Jugar
  // y una relectura de Jugar no cambia lo que se está editando.
  const start = untrack(() => profile);
  const mode: FormMode = start ? modeFor(start) : { kind: "create" };
  let form = $state<FormState>(start ? formFromProfile(start) : emptyForm());
  loadSysmem();
  const memOptions = $derived(memoryOptions(start?.memoryMb ?? null, sysmem.totalMb));
  // Como en el WPF, versión y loader de un perfil existente no se cambian.
  const locked = mode.kind === "edit";

  let error = $state<ProfileError | null>(null);
  let saving = $state(false);
  const byField = $derived(fieldErrors(error));
  const general = $derived(generalError(error));

  let dialogEl = $state<HTMLElement | null>(null);
  let nameEl = $state<HTMLInputElement | null>(null);

  onMount(() => {
    nameEl?.focus();
    nameEl?.select();
    if (!locked) void loadMinecraft();
  });

  // Selectores como en el WPF: versiones de Mojang y, para cada loader, sus versiones para la
  // versión de Minecraft elegida. Si no hay red, se puede escribir la versión a mano.
  let mcList = $state<string[] | null>(null);
  let mcError = $state<string | null>(null);
  let lvList = $state<string[] | null>(null);
  let lvLoading = $state(false);
  let lvError = $state<string | null>(null);
  let lvRequest = 0;

  async function loadMinecraft() {
    mcError = null;
    try {
      // Ajustes › «Mostrar snapshots».
      const snapshots = await optionsGet().then((o) => o.showSnapshots).catch(() => false);
      const list = (await minecraftVersions(snapshots)).map((v) => v.id);
      mcList = list;
      if (!form.minecraftVersion && list.length) form.minecraftVersion = list[0];
    } catch (e) {
      mcError = (e as { message?: string }).message ?? String(e);
    }
  }

  $effect(() => {
    const loader = form.loader;
    const mc = form.minecraftVersion.trim();
    if (locked) return;
    const id = ++lvRequest;
    lvList = null;
    lvError = null;
    if (loader === "vanilla" || !mc) {
      lvLoading = false;
      return;
    }
    lvLoading = true;
    loaderVersions(loader, mc).then(
      (list) => {
        if (id !== lvRequest) return;
        lvList = list;
        lvLoading = false;
        // Como el WPF: se elige la más nueva; si la que había sigue en la lista, se conserva.
        if (!untrack(() => list.includes(form.loaderVersion))) form.loaderVersion = list[0] ?? "";
      },
      (e) => {
        if (id !== lvRequest) return;
        lvLoading = false;
        lvError = (e as { message?: string }).message ?? String(e);
      },
    );
  });

  const save = once(async () => {
    saving = true;
    error = null;
    try {
      const input = toInput(form, mode);
      const result =
        mode.kind === "create"
          ? await createProfile(input, revision)
          : await updateProfile(mode.id, input, revision);
      onSaved(result);
    } catch (e) {
      error = toProfileError(e);
    } finally {
      saving = false;
    }
    if (error) {
      // Los campos estaban desactivados mientras se guardaba: el foco vuelve al primero que hay
      // que corregir (o al aviso general).
      await tick();
      const target = dialogEl?.querySelector<HTMLElement>("[aria-invalid='true']:not(:disabled)");
      (target ?? dialogEl)?.focus();
    }
  });

  function edited(field: ProfileField) {
    error = withoutField(error, field);
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    save.run();
  }

  function cancel() {
    if (!saving) onClose();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      cancel();
      return;
    }
    if (e.key !== "Tab" || !dialogEl) return;
    // El foco no sale del cuadro mientras está abierto.
    const items = [
      ...dialogEl.querySelectorAll<HTMLElement>(
        "button:not(:disabled), input:not(:disabled), select:not(:disabled), summary",
      ),
    ].filter((el) => el.offsetParent !== null);
    if (items.length === 0) return;
    const first = items[0];
    const last = items[items.length - 1];
    if (e.shiftKey && (document.activeElement === first || document.activeElement === dialogEl)) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }

  const title = mode.kind === "create" ? t("Crear perfil") : t("Editar perfil");
  const initial = $derived((form.name.trim()[0] ?? "?").toUpperCase());
</script>

<div class="backdrop">
  <div
    class="pform card"
    role="dialog"
    aria-modal="true"
    aria-labelledby="pf-title"
    aria-describedby="pf-sub"
    tabindex="-1"
    bind:this={dialogEl}
    onkeydown={onKey}
  >
    <header>
      <h2 id="pf-title">{title}</h2>
      <p class="sub" id="pf-sub">
        {#if mode.kind === "create"}
          {t("Se guarda en Data/perfiles.json y se crea su carpeta en Instances/, como en el launcher anterior.")}
        {:else}
          {t("Los cambios se guardan en Data/perfiles.json. Si cambias el nombre, su carpeta se renombra con él.")}
          <b>{t("Tus mundos y tus mods no se modifican.")}</b>
        {/if}
      </p>
    </header>

    <form class="body" onsubmit={submit} novalidate id="pf-form">
      {#if general}
        <div class="err" role="alert">
          <div class="err-t">{errorTitle(general)}</div>
          <p>{general.message}</p>
          {#if general.recovery.length}
            <ol class="plain">
              {#each general.recovery as r (r)}<li>{r}</li>{/each}
            </ol>
          {/if}
        </div>
      {/if}

      <div class="field">
        <label for="pf-name">{t("Nombre")}</label>
        <input
          id="pf-name"
          oninput={() => edited("name")}
          bind:this={nameEl}
          bind:value={form.name}
          maxlength={MAX_NAME_CHARS * 2}
          autocomplete="off"
          spellcheck="false"
          aria-invalid={byField.name ? "true" : undefined}
          aria-describedby={byField.name ? "pf-name-err" : undefined}
          disabled={saving}
        />
        {#if byField.name}<p class="ferr" id="pf-name-err">{byField.name}</p>{/if}
      </div>

      {#if locked}
        <div class="locked" id="pf-locked">
          <div class="locked-vals">
            <span class="badge accent">{start?.minecraftVersion || t("Sin versión")}</span>
            <span class="badge neutral">
              {start?.loaderVersion ? `${start.loader} ${start.loaderVersion}` : start?.loader}
            </span>
          </div>
          <p class="small dim">
            {t("Como en el launcher anterior, la versión y el loader no se cambian aquí: su carpeta de juego ya tiene mundos y mods de esa versión.")}
          </p>
        </div>
      {:else}
        <div class="row">
          <div class="field">
            <label for="pf-mc">{t("Versión de Minecraft")}</label>
            {#if mcList}
              <select
                id="pf-mc"
                onchange={() => edited("minecraftVersion")}
                bind:value={form.minecraftVersion}
                aria-invalid={byField.minecraftVersion ? "true" : undefined}
                aria-describedby={byField.minecraftVersion ? "pf-mc-err" : undefined}
                disabled={saving}
              >
                {#if form.minecraftVersion && !mcList.includes(form.minecraftVersion)}
                  <option value={form.minecraftVersion}>{form.minecraftVersion}</option>
                {/if}
                {#each mcList as v (v)}<option value={v}>{v}</option>{/each}
              </select>
            {:else if mcError}
              <input
                id="pf-mc"
                oninput={() => edited("minecraftVersion")}
                bind:value={form.minecraftVersion}
                placeholder={t("por ejemplo 1.21.1")}
                autocomplete="off"
                spellcheck="false"
                aria-invalid={byField.minecraftVersion ? "true" : undefined}
                aria-describedby="pf-mc-note"
                disabled={saving}
              />
              <p class="small faint" id="pf-mc-note">
                {t("No se pudo cargar la lista ({error}). Escribe la versión o", { error: mcError })}
                <button type="button" class="link" onclick={loadMinecraft}>{t("reintenta")}</button>.
              </p>
            {:else}
              <select id="pf-mc" disabled><option>{t("Cargando…")}</option></select>
            {/if}
            {#if byField.minecraftVersion}
              <p class="ferr" id="pf-mc-err">{byField.minecraftVersion}</p>
            {/if}
          </div>
          <div class="field">
            <label for="pf-loader">{t("Loader")}</label>
            <select
              id="pf-loader"
              onchange={() => edited("loader")}
              bind:value={form.loader}
              aria-invalid={byField.loader ? "true" : undefined}
              disabled={saving}
            >
              {#each LOADERS as l (l.value)}<option value={l.value}>{l.label}</option>{/each}
            </select>
            {#if byField.loader}<p class="ferr">{byField.loader}</p>{/if}
          </div>
          {#if form.loader !== "vanilla"}
            <div class="field">
              <label for="pf-lv">{t("Versión del loader")}</label>
              {#if lvLoading}
                <select id="pf-lv" disabled><option>{t("Buscando…")}</option></select>
              {:else if lvList && lvList.length}
                <select
                  id="pf-lv"
                  onchange={() => edited("loaderVersion")}
                  bind:value={form.loaderVersion}
                  aria-invalid={byField.loaderVersion ? "true" : undefined}
                  aria-describedby={byField.loaderVersion ? "pf-lv-err" : undefined}
                  disabled={saving}
                >
                  {#each lvList as v (v)}<option value={v}>{v}</option>{/each}
                </select>
              {:else if lvList}
                <select id="pf-lv" disabled><option>{t("No disponible para esta versión")}</option></select>
              {:else}
                <input
                  id="pf-lv"
                  oninput={() => edited("loaderVersion")}
                  bind:value={form.loaderVersion}
                  placeholder={t("Vacío = la última")}
                  autocomplete="off"
                  spellcheck="false"
                  aria-invalid={byField.loaderVersion ? "true" : undefined}
                  aria-describedby="pf-lv-note"
                  disabled={saving}
                />
                {#if lvError}
                  <p class="small faint" id="pf-lv-note">{t("No se pudo cargar la lista ({error}).", { error: lvError })}</p>
                {/if}
              {/if}
              {#if byField.loaderVersion}
                <p class="ferr" id="pf-lv-err">{byField.loaderVersion}</p>
              {/if}
            </div>
          {/if}
        </div>
      {/if}

      <div class="field">
        <label for="pf-mem">{t("Memoria")}</label>
        <select
          id="pf-mem"
          onchange={() => edited("memoryMb")}
          bind:value={form.memory}
          aria-invalid={byField.memoryMb ? "true" : undefined}
          disabled={saving}
        >
          {#each memOptions as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
        </select>
        {#if byField.memoryMb}<p class="ferr">{byField.memoryMb}</p>{/if}
      </div>

      <fieldset class="field icons" disabled={saving} onchange={() => edited("icon")}>
        <legend>{t("Icono")}</legend>
        <div class="icon-grid" role="radiogroup" aria-label={t("Icono")}>
          {#if mode.kind === "edit" && mode.remoteIcon}
            <label class="ico" class:on={form.icon === "keep"} title={t("Conservar el icono actual")}>
              <input type="radio" name="pf-icon" value="keep" bind:group={form.icon} />
              <span class="initial">{initial}</span>
              <span class="visually-hidden">{t("Conservar el icono actual")}</span>
            </label>
          {/if}
          <label class="ico" class:on={form.icon === "default"} title={t("Inicial del nombre")}>
            <input type="radio" name="pf-icon" value="default" bind:group={form.icon} />
            <span class="initial">{initial}</span>
            <span class="visually-hidden">{t("Inicial del nombre")}</span>
          </label>
          {#each BUILTIN_ICONS as i (i)}
            <label class="ico" class:on={form.icon === i} title={t("Icono {i}", { i })}>
              <input type="radio" name="pf-icon" value={i} bind:group={form.icon} />
              <img src={builtinIcon(i)} alt="" width="34" height="34" />
              <span class="visually-hidden">{t("Icono {i}", { i })}</span>
            </label>
          {/each}
        </div>
        {#if mode.kind === "edit" && mode.remoteIcon}
          <p class="small faint">{t("El icono remoto actual no se descarga; se conserva si no eliges otro.")}</p>
        {/if}
        {#if byField.icon}<p class="ferr">{byField.icon}</p>{/if}
      </fieldset>
    </form>

    <footer>
      <span class="info-foot">{t("Cancelar no cambia nada.")}</span>
      <button type="button" onclick={cancel} disabled={saving}>{t("Cancelar")}</button>
      <button type="submit" form="pf-form" class="primary" disabled={saving}>
        <Icon name={mode.kind === "create" ? "plus" : "check"} />
        {saving ? t("Guardando…") : mode.kind === "create" ? t("Crear perfil") : t("Guardar cambios")}
      </button>
    </footer>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(5, 6, 8, 0.72);
    display: grid;
    place-items: center;
    z-index: 50;
    padding: 16px;
  }

  .pform {
    width: min(620px, 100%);
    max-height: calc(100vh - 32px);
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: 0;
    border-radius: var(--radius-big);
    background: var(--bg-sidebar);
    border: 1px solid var(--border-strong);
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.5);
  }

  .pform:focus {
    outline: none;
  }

  header {
    padding: 22px 26px 0;
  }

  h2 {
    margin: 0;
    font-size: 19px;
  }

  .sub {
    color: var(--text-dim);
    margin: 4px 0 0;
  }

  .body {
    padding: 18px 26px;
    overflow: auto;
    min-height: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  label,
  legend {
    font-weight: 600;
    font-size: 13px;
  }

  input:not([type="radio"]),
  select {
    font: inherit;
    color: var(--text);
    height: 38px;
    padding: 0 12px;
    border-radius: 9px;
    border: 1px solid var(--border-strong);
    background: var(--bg-card);
    min-width: 0;
  }

  input:disabled,
  select:disabled {
    opacity: 0.55;
  }

  input[aria-invalid="true"],
  select[aria-invalid="true"] {
    border-color: var(--danger);
  }

  .ferr {
    color: var(--danger);
    font-size: 12px;
  }

  .row {
    display: grid;
    grid-template-columns: 1.2fr 1fr 1fr;
    gap: 12px;
  }


  .link {
    background: none;
    border: 0;
    padding: 0;
    color: var(--accent, inherit);
    text-decoration: underline;
    cursor: pointer;
    font: inherit;
  }

  .locked {
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .locked-vals {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  fieldset {
    border: 0;
    margin: 0;
    padding: 0;
  }

  legend {
    padding: 0;
    margin-bottom: 6px;
  }

  .icon-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .ico {
    position: relative;
    width: 46px;
    height: 46px;
    border-radius: 10px;
    border: 2px solid transparent;
    background: var(--bg-card-alt);
    display: grid;
    place-items: center;
    cursor: pointer;
  }

  .ico:hover {
    background: var(--bg-hover);
  }

  .ico.on {
    border-color: var(--accent);
    background: var(--accent-dim);
  }

  .ico:focus-within {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  .ico input {
    position: absolute;
    opacity: 0;
    inset: 0;
    margin: 0;
    cursor: pointer;
  }

  .ico img {
    border-radius: 7px;
    image-rendering: pixelated;
  }

  .initial {
    font-weight: 700;
    font-size: 17px;
    color: var(--text-dim);
  }

  .err {
    border: 1px solid rgba(240, 82, 82, 0.4);
    background: var(--danger-dim);
    border-radius: 10px;
    padding: 12px 14px;
  }

  .err-t {
    font-weight: 700;
  }

  .err p {
    margin: 6px 0 0;
  }

  ol.plain {
    margin: 8px 0 0;
    padding-left: 20px;
  }

  footer {
    padding: 14px 26px 20px;
    display: flex;
    gap: 10px;
    align-items: center;
    border-top: 1px solid var(--border);
  }

  .info-foot {
    color: var(--text-dim);
    font-size: 12px;
    margin-right: auto;
  }

  @media (max-width: 760px) {
    header,
    .body {
      padding-left: 18px;
      padding-right: 18px;
    }
    .row {
      grid-template-columns: 1fr;
    }
    footer {
      padding: 12px 18px 16px;
      flex-wrap: wrap;
    }
  }

  @media (max-height: 600px) {
    header {
      padding-top: 14px;
    }
    .body {
      gap: 10px;
    }
  }
</style>
