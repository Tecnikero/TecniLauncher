<script lang="ts">
  // Ajustes › Minecraft: con qué opciones empieza cada perfil nuevo (1.21 en adelante).
  import { onMount } from "svelte";
  import { gameOptionsApply, gameOptionsFromProfile, gameOptionsGet, gameOptionsSet, reloadLibrary } from "../lib/api";
  import {
    BINDINGS,
    CONTROL_CHOICES,
    GUI_SCALE,
    LANGUAGE,
    SENSITIVITY,
    SOUND,
    VIDEO,
    VIDEO_CHOICES,
    keyFromButton,
    keyFromCode,
    keyName,
    repeatedKeys,
    withOption,
    type Binding,
    type Choice,
    type GameOptions,
    type Slider,
  } from "../lib/gameOptions";
  import { t } from "../lib/i18n";
  import { toPlayError } from "../lib/play";
  import { toast } from "../lib/toast.svelte";
  import type { LibraryProfile } from "../lib/types";

  let options = $state<GameOptions | null>(null);
  let error = $state<string | null>(null);
  let profiles = $state<LibraryProfile[]>([]);
  let source = $state("");
  let copying = $state(false);
  let confirmCopy = $state(false);
  let confirmReset = $state(false);
  let target = $state("");
  let applying = $state(false);
  let confirmApply = $state(false);
  /** Solo perfiles 1.21 o más nuevos (lo mismo que comprueba Rust). */
  const modern = $derived(profiles.filter((p) => /^(1\.21(\D|$)|[2-9]\d\.|\d\dw\d\d)/.test(p.minecraftVersion)));
  /** Valor de la barra que se está moviendo: se guarda al soltarla. */
  let dragging = $state<{ key: string; n: number } | null>(null);
  /** Acción que espera una tecla. */
  let listening = $state<string | null>(null);
  let layout = $state<ReadonlyMap<string, string> | undefined>();

  const chosen = $derived(options ? Object.keys(options).length : 0);
  const repeated = $derived(repeatedKeys(options ?? {}));

  onMount(() => {
    void gameOptionsGet()
      .then((o) => (options = o))
      .catch((e) => (error = toPlayError(e).message));
    void reloadLibrary()
      .then((l) => (profiles = l?.profiles ?? []))
      .catch(() => {});
    // Solo en Windows (Chromium): letras del teclado real. Sin esto se ven las del americano.
    const kb = (navigator as { keyboard?: { getLayoutMap?: () => Promise<ReadonlyMap<string, string>> } }).keyboard;
    void kb?.getLayoutMap?.().then((m) => (layout = m)).catch(() => {});
  });

  // Los guardados van en fila: dos cambios seguidos no se pisan.
  let queue: Promise<void> = Promise.resolve();
  function save(next: GameOptions, done = t("Guardado.")) {
    options = next;
    queue = queue.then(async () => {
      try {
        await gameOptionsSet(next);
        error = null;
        toast.ok(done);
      } catch (e) {
        error = toPlayError(e).message;
        options = await gameOptionsGet().catch(() => options);
      }
    });
  }
  const set = (key: string, value: string | null) => {
    if (options && options[key] !== (value ?? undefined)) save(withOption(options, key, value));
  };

  async function copyFrom() {
    if (!options || !source) return;
    if (chosen && !confirmCopy) {
      confirmCopy = true;
      return;
    }
    confirmCopy = false;
    copying = true;
    try {
      const found = await gameOptionsFromProfile(source);
      save({ ...options, ...found }, t("Opciones copiadas: {n}.", { n: Object.keys(found).length }));
    } catch (e) {
      error = toPlayError(e).message;
    } finally {
      copying = false;
    }
  }

  async function applyTo() {
    if (!target || !chosen) return;
    if (!confirmApply) {
      confirmApply = true;
      return;
    }
    confirmApply = false;
    applying = true;
    try {
      await queue;
      const n = await gameOptionsApply(target);
      error = null;
      toast.ok(n ? t("Opciones aplicadas: {n}. Se guardó una copia de las anteriores.", { n }) : t("Ese perfil ya tenía tus opciones."));
    } catch (e) {
      error = toPlayError(e).message;
    } finally {
      applying = false;
    }
  }

  function reset() {
    if (!confirmReset) {
      confirmReset = true;
      return;
    }
    confirmReset = false;
    save({}, t("Los perfiles nuevos empezarán como los trae Minecraft."));
  }

  // --- Captura de tecla: va antes que los atajos de la app ---
  function stop(e: Event) {
    e.preventDefault();
    e.stopImmediatePropagation();
  }
  function assign(value: string | null) {
    const key = listening;
    listening = null;
    if (!key || !value) return;
    const initial = BINDINGS.find((b) => b.key === key)?.initial;
    set(key, value === initial ? null : value);
  }
  $effect(() => {
    if (!listening) return;
    const onKey = (e: KeyboardEvent) => {
      stop(e);
      if (e.repeat) return;
      if (e.code === "Escape") listening = null;
      else {
        const v = keyFromCode(e.code);
        if (v) assign(v);
        else toast.info(t("Esa tecla no se puede usar."));
      }
    };
    const onMouse = (e: MouseEvent) => {
      stop(e);
      const value = keyFromButton(e.button);
      // El clic que sigue a este botón no debe pulsar nada ni cambiar de página.
      const swallow = (ev: Event) => stop(ev);
      const after = ["mouseup", "click", "auxclick", "contextmenu"];
      // Antes que `swallow`, que corta el resto de avisos del mismo suceso.
      window.addEventListener(
        "mouseup",
        () => setTimeout(() => after.forEach((n) => window.removeEventListener(n, swallow, true)), 50),
        { once: true, capture: true },
      );
      for (const n of after) window.addEventListener(n, swallow, true);
      assign(value);
    };
    const cancel = () => (listening = null);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("mousedown", onMouse, true);
    window.addEventListener("blur", cancel);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("mousedown", onMouse, true);
      window.removeEventListener("blur", cancel);
    };
  });

  function shownKey(value: string): string {
    const k = keyName(value, layout);
    return k.raw ?? t(k.text ?? "", { n: k.n ?? "" });
  }
</script>

{#snippet undo(key: string, label: string)}
  <button
    class="undo"
    class:off={options?.[key] === undefined}
    disabled={options?.[key] === undefined}
    title={t("Dejar como Minecraft")}
    aria-label={t("Dejar como Minecraft: {v1}", { v1: label })}
    onclick={() => set(key, null)}>↺</button
  >
{/snippet}

{#snippet slider(s: Slider)}
  {@const saved = options?.[s.key]}
  {@const n = dragging?.key === s.key ? dragging.n : saved === undefined ? s.initial : s.fromFile(saved)}
  {@const shown = s.show(n)}
  <div class="row">
    <label class="t" for="mc-{s.key}">{t(s.label)}</label>
    <input
      id="mc-{s.key}"
      type="range"
      class:unset={saved === undefined && dragging?.key !== s.key}
      min={s.min}
      max={s.max}
      step={s.step}
      value={n}
      aria-valuetext={t(shown.text, { n: shown.n ?? "" })}
      oninput={(e) => (dragging = { key: s.key, n: Number(e.currentTarget.value) })}
      onchange={(e) => {
        const v = s.toFile(Number(e.currentTarget.value));
        dragging = null;
        set(s.key, v);
      }}
    />
    <span class="val" class:faint={saved === undefined && dragging?.key !== s.key}>
      {saved === undefined && dragging?.key !== s.key ? t("Sin cambiar") : t(shown.text, { n: shown.n ?? "" })}
    </span>
    {@render undo(s.key, t(s.label))}
  </div>
{/snippet}

{#snippet choice(c: Choice)}
  {@const saved = options?.[c.key] ?? ""}
  <div class="row">
    <div class="txt">
      <label class="t" for="mc-{c.key}">{t(c.label)}</label>
      {#if c.hint}<div class="d">{t(c.hint)}</div>{/if}
    </div>
    <select id="mc-{c.key}" value={saved} onchange={(e) => set(c.key, e.currentTarget.value || null)}>
      <option value="">{t("Sin cambiar")}</option>
      {#each c.values as v (v.value)}<option value={v.value}>{v.raw ? v.text : t(v.text)}</option>{/each}
      {#if saved && !c.values.some((v) => v.value === saved)}<option value={saved}>{saved}</option>{/if}
    </select>
  </div>
{/snippet}

{#snippet binding(b: Binding)}
  {@const label = t(b.label, { n: b.n ?? "" })}
  <div class="key">
    <span class="t">{label}</span>
    <button
      class="secondary cap"
      class:faint={options?.[b.key] === undefined && listening !== b.key}
      class:listening={listening === b.key}
      class:repeated={repeated.has(b.key)}
      title={repeated.has(b.key) ? t("Otra acción usa la misma tecla.") : undefined}
      aria-label={`${label}: ${shownKey(options?.[b.key] ?? b.initial)}`}
      onclick={() => (listening = b.key)}
    >
      {listening === b.key ? t("Pulsa una tecla…") : shownKey(options?.[b.key] ?? b.initial)}
    </button>
    {@render undo(b.key, label)}
  </div>
{/snippet}

<p class="intro">
  {t("Con esto empieza cada perfil que crees desde ahora, de Minecraft 1.21 en adelante. Los perfiles que ya tienes solo cambian con «Aplicar mis opciones».")}
</p>
{#if error}<p class="err" role="alert">{error}</p>{/if}
{#if !options && !error}<p class="d">{t("Cargando…")}</p>{/if}

{#if options}
  <section class="group">
    <h2 class="section-label" style="--c: #5b8cff">{t("Empezar rápido")}</h2>
    <div class="card rows">
      <div class="row">
        <div class="txt">
          <label class="t" for="mc-source">{t("Traer de un perfil")}</label>
          <div class="d">{t("Copia aquí el sonido, el vídeo, los controles y el idioma de un perfil que ya configuraste.")}</div>
        </div>
        <select id="mc-source" bind:value={source} onchange={() => (confirmCopy = false)}>
          <option value="">{t("Elige un perfil")}</option>
          {#each profiles as p (p.id)}<option value={p.id}>{p.name} ({p.minecraftVersion})</option>{/each}
        </select>
        <button class="secondary" class:danger={confirmCopy} disabled={!source || copying} onclick={copyFrom}>
          {confirmCopy ? t("¿Cambiar las de ahora?") : t("Traer")}
        </button>
      </div>
      <div class="row">
        <div class="txt">
          <label class="t" for="mc-target">{t("Aplicar mis opciones")}</label>
          <div class="d">{t("Pone tus opciones en un perfil que ya existe (1.21 o más nuevo). Lo demás de ese perfil no cambia y se guarda una copia antes.")}</div>
        </div>
        <select id="mc-target" bind:value={target} onchange={() => (confirmApply = false)}>
          <option value="">{t("Elige un perfil")}</option>
          {#each modern as p (p.id)}<option value={p.id}>{p.name} ({p.minecraftVersion})</option>{/each}
        </select>
        <button class="secondary" class:danger={confirmApply} disabled={!target || !chosen || applying} onclick={applyTo}>
          {confirmApply ? t("¿Seguro? Pulsa otra vez") : t("Aplicar")}
        </button>
      </div>
      <div class="row">
        <div class="txt">
          <div class="t">{chosen ? t("Opciones elegidas: {n}", { n: chosen }) : t("Todo está como lo trae Minecraft")}</div>
          <div class="d">{t("Lo que no cambies queda como lo trae Minecraft. Si un modpack trae sus propias opciones, se usan las suyas.")}</div>
        </div>
        <button class="secondary" class:danger={confirmReset} disabled={!chosen} onclick={reset}>
          {confirmReset ? t("¿Seguro? Pulsa otra vez") : t("Quitar todo")}
        </button>
      </div>
    </div>
  </section>

  <section class="group">
    <h2 class="section-label" style="--c: #a07cff">{t("Vídeo")}</h2>
    <div class="card rows">
      {@render choice(GUI_SCALE)}
      {#each VIDEO as s (s.key)}{@render slider(s)}{/each}
      {#each VIDEO_CHOICES as c (c.key)}{@render choice(c)}{/each}
      <div class="row"><div class="d">{t("La pantalla completa y el tamaño de la ventana se eligen en la pestaña Launcher.")}</div></div>
    </div>
  </section>

  <section class="group">
    <h2 class="section-label" style="--c: #22c55e">{t("Sonido")}</h2>
    <div class="card rows">
      {#each SOUND as s (s.key)}{@render slider(s)}{/each}
    </div>
  </section>

  <section class="group">
    <h2 class="section-label" style="--c: #f5a524">{t("Idioma y controles")}</h2>
    <div class="card rows">
      {@render choice(LANGUAGE)}
      {@render slider(SENSITIVITY)}
      {#each CONTROL_CHOICES as c (c.key)}{@render choice(c)}{/each}
    </div>
  </section>

  <section class="group">
    <h2 class="section-label" style="--c: #f472b6">{t("Teclas")}</h2>
    <div class="card keys">
      {#each BINDINGS as b (b.key)}{@render binding(b)}{/each}
    </div>
    <p class="d note">{t("Pulsa una tecla de la lista y después la nueva. Escape cancela. En naranja, las repetidas.")}</p>
  </section>
{/if}

<style>
  .intro {
    margin: 0;
    font-size: 13px;
    color: var(--text-dim);
  }
  .rows {
    padding: 4px 18px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 11px 0;
  }
  .row + .row {
    border-top: 1px solid var(--border);
  }
  .txt {
    flex: 1;
    min-width: 0;
  }
  .t {
    font-weight: 600;
    font-size: 14px;
  }
  .row > .t {
    flex: 1;
    min-width: 0;
  }
  .d {
    color: var(--text-dim);
    font-size: 12px;
    margin-top: 3px;
  }
  .row > .d {
    margin: 0;
  }
  .note {
    margin: 8px 4px 0;
  }
  .row input[type="range"] {
    width: 200px;
    flex: none;
  }
  .row input.unset:not(:hover, :focus-visible) {
    opacity: 0.45;
  }
  .row select {
    max-width: 230px;
  }
  .val {
    width: 84px;
    flex: none;
    text-align: right;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }
  .faint {
    color: var(--text-faint);
  }
  .undo {
    width: 28px;
    min-height: 28px;
    flex: none;
    padding: 0;
    border: 0;
    background: none;
    color: var(--text-dim);
    font-size: 16px;
    cursor: pointer;
  }
  .undo:hover {
    color: var(--text);
  }
  .undo.off {
    visibility: hidden;
  }
  .keys {
    padding: 10px 18px;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(320px, 1fr));
    column-gap: 28px;
  }
  .key {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 0;
  }
  .key .t {
    flex: 1;
    min-width: 0;
    font-size: 13px;
  }
  .cap {
    min-width: 128px;
  }
  .cap.repeated {
    color: var(--warning);
    border-color: var(--warning);
  }
  .cap.listening {
    color: var(--accent-hover);
    border-color: var(--accent);
  }
  .err {
    color: var(--danger);
    margin: 0;
  }
</style>
