<script lang="ts">
  // Asistente de importación (diseño aprobado: next/design/mockups/importar.html).
  // La lógica del flujo está en `lib/importFlow.ts`; aquí solo se pinta.
  import { onMount, tick } from "svelte";
  import { importApi } from "../lib/api";
  import { ImportFlow, canCancel, canNext, steps, type FlowState } from "../lib/importFlow";
  import { formatPlayed } from "../lib/profiles";
  import type { LibraryChoice, WizardError } from "../lib/types";
  import Icon from "./Icon.svelte";
  import ProfileIcon from "./ProfileIcon.svelte";
  import PathBadge from "./PathBadge.svelte";

  let {
    onClose,
    onOpenInPlay,
  }: { onClose: () => void; onOpenInPlay: (choice: LibraryChoice) => void } = $props();

  let s = $state<FlowState>(undefined as unknown as FlowState);
  const flow = new ImportFlow(importApi, (next) => (s = next));
  s = flow.state;

  let dialogEl = $state<HTMLElement | null>(null);
  let bodyEl = $state<HTMLElement | null>(null);

  const stepIndex = $derived(steps.findIndex((x) => x.id === s.step));
  const applying = $derived(s.busy === "apply");
  const settingsAvailable = $derived(s.source?.settings != null);
  // Derivados del estado reactivo (no de `flow`, que Svelte no observa).
  const nextOk = $derived(canNext(s));
  const cancelOk = $derived(canCancel(s));

  onMount(() => {
    flow.start().catch(() => {});
    dialogEl?.focus();
  });

  // Cada paso empieza arriba y con el foco dentro del cuadro.
  $effect(() => {
    void s.step;
    tick().then(() => {
      if (bodyEl) bodyEl.scrollTop = 0;
    });
  });

  async function close() {
    if (await flow.close()) onClose();
  }

  async function openInPlay() {
    const view = await flow.openInPlay();
    if (view) {
      await flow.close();
      onOpenInPlay(view);
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      if (cancelOk) close();
      return;
    }
    if (e.key !== "Tab" || !dialogEl) return;
    // El foco no sale del cuadro mientras está abierto.
    const items = [
      ...dialogEl.querySelectorAll<HTMLElement>(
        "button:not(:disabled), input:not(:disabled), summary, [tabindex='0']",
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

  function loaderText(loader: string, version: string | null) {
    return version ? `${loader} ${version}` : loader;
  }

  const importLabel = $derived.by(() => {
    const n = s.plan?.summary.create ?? 0;
    const st = s.plan?.settings.status === "apply";
    if (n === 0 && st) return "Importar ajustes";
    const what = n === 1 ? "1 perfil" : `${n} perfiles`;
    return st ? `Importar ${what} y ajustes` : `Importar ${what}`;
  });

  const errorTitle: Partial<Record<WizardError["code"], string>> = {
    plan_stale: "El plan ha caducado",
    plan_expired: "La confirmación ya no es válida",
    locked: "El destino está bloqueado",
    write_failed: "No se pudo guardar",
    write_unverified: "No se pudo comprobar el guardado",
    forbidden_destination: "Destino no permitido",
    store_corrupt: "Los datos de Next del destino están dañados",
    store_newer_schema: "Datos de una versión más nueva de Next",
    store_unexpected_link: "Archivo de datos no admitido",
    legacy_data_missing: "No parece una carpeta de TecniLauncher",
    legacy_no_valid_data: "No hay perfiles ni ajustes legibles",
    source_changed_during_read: "El origen cambió mientras se leía",
    folder_not_found: "La carpeta no existe",
    not_a_folder: "No es una carpeta",
    nothing_to_import: "No hay nada que importar",
  };
  const titleOf = (e: WizardError) => errorTitle[e.code] ?? "No se pudo completar";

  const statusBadge: Record<string, { cls: string; text: string }> = {
    new: { cls: "success", text: "Se creará" },
    already_imported: { cls: "neutral", text: "Ya importado" },
    conflict: { cls: "warning", text: "Conflicto" },
    not_selected: { cls: "neutral", text: "No marcado" },
  };
  const writeLabel: Record<string, string> = {
    create: "Se crea",
    replace: "Se sustituye",
    backup: "Copia de seguridad",
    temporary: "Temporal",
  };
</script>

{#snippet errorBox(err: WizardError)}
  <div class="err" role="alert">
    <div class="err-t">{titleOf(err)}</div>
    <p>{err.message}</p>
    {#if err.checkedState}<p class="checked">{err.checkedState}</p>{/if}
    {#if err.recovery.length}
      <ol class="plain">
        {#each err.recovery as r (r)}<li>{r}</li>{/each}
      </ol>
    {/if}
  </div>
{/snippet}

<div class="backdrop">
  <div
    class="wiz card"
    role="dialog"
    aria-modal="true"
    aria-labelledby="wiz-title"
    aria-describedby="wiz-sub"
    tabindex="-1"
    bind:this={dialogEl}
    onkeydown={onKey}
  >
    <header>
      <h2 id="wiz-title">Traer tus perfiles de TecniLauncher</h2>
      <p class="sub" id="wiz-sub">
        Se copian a KeroLauncher Next. <b>El launcher anterior, tus mundos y tus mods no se modifican.</b>
      </p>
      {#if s.step !== "result"}
        <ol class="steps" aria-label="Pasos">
          {#each steps as st, i (st.id)}
            <li
              class:done={i < stepIndex}
              class:on={i === stepIndex}
              aria-current={i === stepIndex ? "step" : undefined}
            >
              <span class="num" aria-hidden="true">{i < stepIndex ? "✓" : i + 1}</span>{st.label}
            </li>
          {/each}
        </ol>
      {/if}
    </header>

    <div class="body" bind:this={bodyEl}>
      {#if s.step === "origin"}
        <!-- 1 · Origen y destino -->
        <section class="pick" aria-labelledby="src-t">
          <div class="pick-head">
            <div>
              <div class="t" id="src-t">Carpeta de TecniLauncher</div>
              <div class="m">La que contiene <span class="mono">Data/</span> (normalmente .TecniLauncher).</div>
            </div>
            <button onclick={() => flow.chooseSource()} disabled={s.busy !== null}>
              <Icon name="folder" />{s.source ? "Cambiar…" : "Elegir carpeta…"}
            </button>
          </div>
          {#if s.busy === "source"}
            <p class="dim small" role="status">Leyendo la carpeta…</p>
          {:else if s.sourceError}
            {@render errorBox(s.sourceError)}
          {:else if s.source}
            <div class="found">
              <span class="badge success">Lista</span>
              <span>
                {s.source.profiles.length}
                {s.source.profiles.length === 1 ? "perfil" : "perfiles"}{s.source.settings
                  ? " · ajustes del launcher"
                  : ""}
              </span>
            </div>
            <div class="mono path">{s.source.folder}</div>
          {/if}
        </section>

        <section class="pick" aria-labelledby="dst-t">
          <div class="pick-head">
            <div>
              <div class="t" id="dst-t">Carpeta de datos de Next (destino)</div>
              <div class="m">Aquí se guardará <span class="mono">state.json</span>. Elígela tú: no hay carpeta por defecto.</div>
            </div>
            <button onclick={() => flow.chooseDest()} disabled={s.busy !== null}>
              <Icon name="folder" />{s.dest ? "Cambiar…" : "Elegir carpeta…"}
            </button>
          </div>
          {#if s.busy === "dest"}
            <p class="dim small" role="status">Leyendo la carpeta…</p>
          {:else if s.destError}
            {@render errorBox(s.destError)}
          {:else if s.dest}
            <div class="found">
              <span class="badge success">Lista</span>
              <span>
                {#if s.dest.hasData}
                  Ya tiene {s.dest.profileCount}
                  {s.dest.profileCount === 1 ? "perfil" : "perfiles"} (revisión {s.dest.revision}). No se
                  borra ni se sobrescribe nada.
                {:else}
                  Sin datos de Next: se creará <span class="mono">state.json</span>.
                {/if}
              </span>
            </div>
            <div class="mono path">{s.dest.folder}</div>
          {/if}
        </section>

        <details class="note">
          <summary>Qué no se importa</summary>
          <p class="dim small">
            Sesiones, contraseñas y tokens nunca se leen. Las instancias, mundos y mods se quedan
            donde están: Next solo guarda la ruta de cada carpeta de juego.
          </p>
        </details>
      {:else if s.step === "profiles" && s.source}
        <!-- 2 · Perfiles y ajustes -->
        <div class="list-head">
          <h3 id="pl-t">Elige qué perfiles traer</h3>
          <span class="dim small">{s.selected.length} de {s.source.profiles.length}</span>
          <button onclick={() => flow.setAll(true)}>Todos</button>
          <button onclick={() => flow.setAll(false)}>Ninguno</button>
        </div>
        {#if s.source.profiles.length === 0}
          <p class="dim">El launcher anterior no tiene perfiles legibles.</p>
        {/if}
        <ul class="rows" aria-labelledby="pl-t">
          {#each s.source.profiles as p (p.id)}
            {@const on = s.selected.includes(p.id)}
            <li class="prow" class:off={!on}>
              <label>
                <input type="checkbox" checked={on} onchange={() => flow.toggle(p.id)} />
                <ProfileIcon icon={p.icon} name={p.name} />
                <span class="txt">
                  <span class="n">
                    {p.name}
                    {#if s.source.lastProfile === p.name}<span class="badge neutral">último usado</span>{/if}
                  </span>
                  <span class="m">
                    {p.minecraftVersion || "Sin versión"} · {loaderText(p.loader, p.loaderVersion)}{p.secondsPlayed >
                    0
                      ? ` · ${formatPlayed(p.secondsPlayed)}`
                      : ""}
                  </span>
                </span>
              </label>
              <PathBadge status={p.gameDirStatus} />
            </li>
          {/each}
        </ul>

        <h3 class="sec">Ajustes</h3>
        <div class="prow" class:off={!s.settings}>
          <label>
            <input
              type="checkbox"
              checked={s.settings}
              disabled={!settingsAvailable}
              onchange={(e) => flow.setSettings((e.currentTarget as HTMLInputElement).checked)}
            />
            <span class="txt">
              <span class="n">Traer también los ajustes del launcher</span>
              <span class="m">
                {#if s.source.settings}
                  Nombre sin conexión, idioma, ventana del juego, fuente preferida y Discord.
                {:else}
                  El launcher anterior no tiene ajustes legibles.
                {/if}
              </span>
            </span>
          </label>
        </div>
        {#if s.source.settings}
          {@const v = s.source.settings}
          <details class="note">
            <summary>Ver valores</summary>
            <p class="dim small">
              Nombre sin conexión: {v.offlineName || "(vacío)"} · Idioma: {v.language} · Ventana: {v.gameWidth}
              × {v.gameHeight}{v.fullscreen ? " (pantalla completa)" : ""} · Fuente: {v.preferredSource}
              · Discord: {v.discordRpc ? "sí" : "no"}
            </p>
          </details>
        {/if}
      {:else if s.step === "review"}
        <!-- 3 · Revisión -->
        {#if s.busy === "prepare"}
          <p class="dim" role="status">Preparando el plan… (solo se lee; no se escribe nada)</p>
        {:else if s.planError}
          {@render errorBox(s.planError)}
          <button class="primary" onclick={() => flow.prepare()}>Revisar otra vez</button>
        {:else if s.plan}
          {@const p = s.plan}
          <div class="sum">
            <div><b>{p.summary.create}</b><span>nuevos</span></div>
            <div><b>{p.summary.alreadyImported}</b><span>ya importados</span></div>
            <div><b>{p.summary.conflicts}</b><span>conflictos</span></div>
            <div><b>{p.summary.notSelected + p.summary.skippedEntries}</b><span>omitidos</span></div>
          </div>
          {#if !p.hasChanges}
            <p class="info" role="status">
              Este plan no crea nada: no hay perfiles nuevos marcados ni ajustes que aplicar. Vuelve
              atrás para cambiar la selección o cierra el asistente.
            </p>
          {/if}
          <ul class="rows" aria-label="Perfiles del plan">
            {#each p.profiles as q (q.id)}
              <li class="prow" class:off={!q.willCreate}>
                <ProfileIcon icon={q.icon} name={q.name} />
                <span class="txt">
                  <span class="n">{q.name}</span>
                  <span class="m">{q.minecraftVersion || "Sin versión"} · {loaderText(q.loader, q.loaderVersion)}</span>
                  {#if q.reason}<span class="m reason">{q.reason}</span>{/if}
                </span>
                <span class="badge {statusBadge[q.status].cls}">{statusBadge[q.status].text}</span>
              </li>
            {/each}
          </ul>
          <h3 class="sec">Ajustes</h3>
          <p class="small">
            {#if p.settings.status === "apply"}<span class="badge success">Se aplicarán</span>
            {:else if p.settings.status === "not_selected"}<span class="badge neutral">No marcados</span>
            {:else if p.settings.status === "already_imported"}<span class="badge neutral">Ya importados</span>
            {:else if p.settings.status === "not_available"}<span class="badge neutral">No disponibles</span>
            {:else}<span class="badge warning">Conflicto</span>{/if}
            {#if p.settings.reason}<span class="dim"> {p.settings.reason}</span>{/if}
          </p>
          {#if p.warnings.length || p.skipped.length}
            <h3 class="sec">Avisos ({p.warnings.length + p.skipped.length})</h3>
            <ul class="plain">
              {#each p.warnings as w, i (i)}<li>{w}</li>{/each}
              {#each p.skipped as k (k.position)}
                <li>Entrada n.º {k.position}{k.name ? ` («${k.name}»)` : ""}: {k.reason}. No se importa.</li>
              {/each}
            </ul>
          {/if}
        {/if}
      {:else if s.step === "confirm" && s.plan}
        <!-- 4 · Confirmar -->
        {@const p = s.plan}
        <div class="sum three">
          <div><b>{p.summary.create}</b><span>perfiles nuevos</span></div>
          <div><b>{p.settings.status === "apply" ? "Sí" : "No"}</b><span>ajustes del launcher</span></div>
          <div><b>{p.summary.warnings + p.summary.skippedEntries}</b><span>avisos revisados</span></div>
        </div>
        <div class="before">
          <div class="t">Qué se guardará y dónde</div>
          <ul class="writes">
            {#each p.writes as w (w.action + w.path)}
              <li>
                <span class="badge neutral">{writeLabel[w.action]}</span>
                <span class="mono">{w.path}</span>
                <span class="dim small">{w.detail}</span>
              </li>
            {/each}
          </ul>
          <ul class="plain">
            {#if p.summary.create > 0}
              <li>
                Perfiles que se crean: {p.profiles
                  .filter((q) => q.willCreate)
                  .map((q) => q.name)
                  .join(", ")}.
              </li>
            {/if}
            <li>Nada más se escribe. El launcher anterior y las carpetas de juego no se tocan.</li>
            <li>Los perfiles ya importados y los conflictos no se modifican.</li>
          </ul>
        </div>
        {#if applying}
          <p class="info" role="status">
            Guardando… La escritura no se puede cancelar a medias: espera a que termine.
          </p>
        {/if}
      {:else if s.step === "result"}
        {#if s.result}
          {@const r = s.result}
          <div class="ok-box" role="status">
            <div class="big">
              {r.created.length === 1 ? "1 perfil importado" : `${r.created.length} perfiles importados`}
            </div>
            <p>
              Guardado y comprobado en la revisión {r.revision}.{r.settingsApplied
                ? " Los ajustes también se aplicaron."
                : ""}
            </p>
            {#if r.created.length}
              <ul class="plain">{#each r.created as c (c.id)}<li>{c.name}</li>{/each}</ul>
            {/if}
          </div>
          <details class="note">
            <summary>Detalles técnicos</summary>
            <p class="small">Estado: <span class="mono">{r.stateFile}</span></p>
            {#if r.backup}<p class="small">Copia anterior: <span class="mono">{r.backup}</span></p>{/if}
          </details>
        {:else if s.applyError}
          {@render errorBox(s.applyError)}
        {/if}
      {/if}
    </div>

    <footer>
      {#if s.step === "result"}
        <span class="info-foot">Puedes volver aquí desde Ajustes › Launcher.</span>
        {#if s.result}
          <button onclick={close}>Cerrar</button>
          <button class="primary" onclick={openInPlay} disabled={s.busy !== null}>
            <Icon name="play" />Ver perfiles en Jugar
          </button>
        {:else}
          <button onclick={close}>Cerrar</button>
          <button class="primary" onclick={() => flow.reviewAgain()}>Volver a revisar</button>
        {/if}
      {:else}
        <span class="info-foot">
          {applying ? "Guardando: no cierres la app." : "Hasta confirmar no se escribe nada."}
        </span>
        <button class="ghost-text" onclick={close} disabled={!cancelOk}>Cancelar</button>
        {#if s.step !== "origin"}
          <button onclick={() => flow.back()} disabled={s.busy !== null}>Atrás</button>
        {/if}
        {#if s.step === "confirm"}
          <button
            class="primary"
            onclick={() => flow.confirm()}
            disabled={s.busy !== null || !s.plan?.hasChanges}
            aria-busy={applying}
          >
            {applying ? "Importando…" : importLabel}
          </button>
        {:else}
          <button class="primary" onclick={() => flow.next()} disabled={!nextOk}>Siguiente</button>
        {/if}
      {/if}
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

  .wiz {
    width: min(720px, 100%);
    /* D14: el cuadro nunca sale de la ventana; se desplaza su contenido. */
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

  .wiz:focus {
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
    line-height: 1.45;
  }

  .sub b {
    color: var(--text);
  }

  .steps {
    display: flex;
    gap: 6px;
    margin: 16px 0 0;
    list-style: none;
    padding: 0;
  }

  .steps li {
    flex: 1;
    display: flex;
    gap: 8px;
    align-items: center;
    color: var(--text-faint);
    font-weight: 600;
    font-size: 12px;
    padding-bottom: 10px;
    border-bottom: 2px solid var(--border);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .num {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--bg-card-alt);
    font-size: 11px;
    flex: none;
  }

  .steps li.done {
    color: var(--text-dim);
    border-color: var(--success);
  }

  .steps li.done .num {
    background: var(--success-dim);
    color: #4ade80;
  }

  .steps li.on {
    color: var(--text);
    border-color: var(--accent);
  }

  .steps li.on .num {
    background: var(--accent-strong);
    color: #fff;
  }

  .body {
    padding: 18px 26px;
    overflow: auto;
    min-height: 0;
    flex: 1;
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

  .ghost-text {
    background: transparent;
    color: var(--text-dim);
  }

  .pick {
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 12px 14px;
  }

  .pick + .pick {
    margin-top: 10px;
  }

  .pick-head {
    display: flex;
    gap: 14px;
    align-items: center;
    justify-content: space-between;
  }

  .t,
  .n {
    font-weight: 600;
  }

  .m {
    color: var(--text-dim);
    font-size: 12px;
    margin-top: 2px;
  }

  .found {
    display: flex;
    gap: 8px;
    align-items: center;
    margin-top: 10px;
  }

  .path {
    margin-top: 6px;
    color: var(--text-dim);
  }

  .note {
    margin-top: 14px;
  }

  .note summary {
    cursor: pointer;
    color: var(--text-dim);
    font-weight: 600;
    font-size: 12px;
  }

  .list-head {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 10px;
  }

  .list-head h3 {
    margin: 0 auto 0 0;
  }

  h3 {
    font-size: 14px;
  }

  h3.sec {
    margin: 18px 0 8px;
  }

  .rows {
    list-style: none;
    padding: 0;
    margin: 0;
  }

  .prow {
    display: flex;
    gap: 12px;
    align-items: center;
    padding: 10px 12px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: var(--bg-card);
  }

  .prow + .prow {
    margin-top: 6px;
  }

  .prow.off {
    opacity: 0.62;
  }

  .prow label {
    display: flex;
    gap: 12px;
    align-items: center;
    flex: 1;
    min-width: 0;
    cursor: pointer;
  }

  .prow input[type="checkbox"] {
    width: 18px;
    height: 18px;
    accent-color: var(--accent-strong);
    flex: none;
  }

  .txt {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }

  .txt .n {
    display: flex;
    gap: 8px;
    align-items: center;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .reason {
    color: var(--warning);
  }

  .sum {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 10px;
    margin-bottom: 14px;
  }

  .sum.three {
    grid-template-columns: repeat(3, 1fr);
  }

  .sum div {
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 12px;
  }

  .sum b {
    font-size: 22px;
    display: block;
  }

  .sum span {
    color: var(--text-dim);
    font-size: 12px;
  }

  .before {
    border: 1px solid rgba(91, 140, 255, 0.35);
    background: rgba(91, 140, 255, 0.07);
    border-radius: 10px;
    padding: 12px 14px;
  }

  .writes {
    list-style: none;
    padding: 0;
    margin: 8px 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .writes li {
    display: flex;
    flex-direction: column;
    gap: 2px;
    align-items: flex-start;
  }

  ul.plain,
  ol.plain {
    margin: 6px 0 0;
    padding-left: 18px;
    color: var(--text-dim);
    line-height: 1.6;
  }

  .info {
    color: var(--text-dim);
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 10px 12px;
  }

  .err {
    border: 1px solid rgba(240, 82, 82, 0.4);
    background: var(--danger-dim);
    border-radius: 10px;
    padding: 12px 14px;
    margin: 10px 0;
  }

  .err-t {
    font-weight: 700;
  }

  .err p {
    margin: 6px 0 0;
  }

  .checked {
    font-weight: 600;
  }

  .ok-box {
    border: 1px solid rgba(34, 197, 94, 0.35);
    background: var(--success-dim);
    border-radius: 10px;
    padding: 14px 16px;
  }

  .ok-box .big {
    font-size: 18px;
    font-weight: 700;
  }

  .ok-box p {
    margin: 4px 0 0;
  }

  @media (max-width: 760px) {
    .sum {
      grid-template-columns: repeat(2, 1fr);
    }
    header,
    .body {
      padding-left: 18px;
      padding-right: 18px;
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
    .steps {
      margin-top: 10px;
    }
  }
</style>
