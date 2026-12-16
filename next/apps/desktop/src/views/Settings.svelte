<script lang="ts">
  import { toast } from "../lib/toast.svelte";
  import { loadSysmem, sysmem } from "../lib/sysmem.svelte";
  import { memoryLabel, memorySteps } from "../lib/profileForm";
  loadSysmem();
  import { LANGS, t } from "../lib/i18n";
  import Icon from "../components/Icon.svelte";
  import OfflineName from "../components/OfflineName.svelte";
  import AccountsPanel from "../components/AccountsPanel.svelte";
  import MinecraftOptions from "../components/MinecraftOptions.svelte";
  import {
    openLink,
    optionsCacheSize,
    optionsClearCache,
    optionsGet,
    optionsSet,
    reloadLibrary,
    skinInfo,
    statsSet,
    statsStatus,
    toViewError,
  } from "../lib/api";
  import { toPlayError } from "../lib/play";
  import type { CacheSummary, LibraryView, Options, SkinView, StatsView } from "../lib/types";

  let {
    onLibrary,
    visible,
  }: {
    /** La carpeta releída tras guardar el nombre (para que Jugar la muestre igual). */
    onLibrary: (view: LibraryView) => void;
    visible: boolean;
  } = $props();

  /** Carpeta abierta en Jugar, para la pestaña Cuenta. */
  let library = $state<LibraryView | null>(null);
  let libraryError = $state<string | null>(null);

  // Al mostrar Cuenta, lee la carpeta abierta en Jugar (puede haber cambiado allí).
  $effect(() => {
    if (visible && tab === "account") void loadLibrary();
  });

  async function loadLibrary() {
    try {
      library = await reloadLibrary();
      libraryError = null;
    } catch (e) {
      library = null;
      libraryError = toViewError(e).message;
    }
  }

  // --- Launcher: opciones en Data/config.json (mismas que el WPF) ---
  let options = $state<Options | null>(null);
  let optError = $state<string | null>(null);
  let width = $state("");
  let height = $state("");
  let cache = $state<CacheSummary | null>(null);
  let cacheBusy = $state(false);
  let cacheNote = $state<string | null>(null);
  let confirmClear = $state(false);

  $effect(() => {
    if (visible && tab === "launcher") void loadOptions();
  });

  // --- Privacidad y estadísticas ---
  let stats = $state<StatsView | null>(null);
  let statsBusy = $state(false);
  let statsNote = $state<string | null>(null);
  async function toggleStats(on: boolean) {
    statsBusy = true;
    statsNote = null;
    try {
      stats = await statsSet(on);
      statsNote = on
        ? t("Activadas. Gracias por ayudar a mejorar KeroLauncher.")
        : stats.deleted
          ? t("Desactivadas. Se pidió borrar lo enviado y el servidor lo confirmó.")
          : t("Desactivadas. No se envía nada más; el borrado se volverá a pedir al abrir Next.");
    } catch (e) {
      statsNote = toPlayError(e).message;
    } finally {
      statsBusy = false;
    }
  }

  // --- Personalización (skin) ---
  let skin = $state<SkinView | null>(null);
  let skinError = $state<string | null>(null);
  let skinLoading = $state(false);
  async function loadSkin() {
    skinLoading = true;
    skinError = null;
    try {
      const lib = await reloadLibrary().catch(() => null);
      skin = await skinInfo(lib?.offlineName ?? null);
    } catch (e) {
      skin = null;
      skinError = toPlayError(e).message;
    } finally {
      skinLoading = false;
    }
  }
  $effect(() => {
    if (visible && tab === "personal") {
      void loadSkin();
    }
  });
  $effect(() => {
    if (visible && tab === "launcher") void statsStatus().then((s) => (stats = s)).catch(() => {});
  });

  async function loadOptions() {
    try {
      options = await optionsGet();
      width = String(options.gameWidth);
      height = String(options.gameHeight);
      optError = null;
    } catch (e) {
      options = null;
      optError = toPlayError(e).message;
    }
    cache = await optionsCacheSize().catch(() => null);
  }

  async function save(change: Partial<Options>) {
    if (!options) return;
    try {
      options = await optionsSet({ ...options, ...change });
      width = String(options.gameWidth);
      height = String(options.gameHeight);
      optError = null;
      toast.ok(t("Guardado."));
      // config.json cambió: Jugar debe leer la revisión nueva.
      const v = await reloadLibrary().catch(() => null);
      if (v) onLibrary(v);
    } catch (e) {
      optError = toPlayError(e).message;
    }
  }

  function saveSize() {
    const w = Number(width);
    const h = Number(height);
    if (!Number.isInteger(w) || !Number.isInteger(h) || w < 1 || h < 1 || w > 16384 || h > 16384) {
      optError = t("El ancho y el alto deben ser números enteros entre 1 y 16384.");
      return;
    }
    if (options && (w !== options.gameWidth || h !== options.gameHeight)) void save({ gameWidth: w, gameHeight: h });
  }

  async function clearCache() {
    if (!confirmClear) {
      confirmClear = true;
      return;
    }
    confirmClear = false;
    cacheBusy = true;
    cacheNote = null;
    try {
      const freed = await optionsClearCache();
      cacheNote = freed ? t("Se liberaron {v1}.", { v1: size(freed) }) : t("No había nada que limpiar.");
    } catch (e) {
      cacheNote = toPlayError(e).message;
    } finally {
      cacheBusy = false;
      cache = await optionsCacheSize().catch(() => null);
    }
  }

  function size(b: number): string {
    const u = ["B", "KB", "MB", "GB", "TB"];
    let v = b;
    let i = 0;
    while (v >= 1024 && i < u.length - 1) {
      v /= 1024;
      i++;
    }
    return i === 0 ? `${b} B` : `${v.toFixed(1).replace(/\.0$/, "")} ${u[i]}`;
  }

  function onSaved(v: LibraryView) {
    library = v;
    onLibrary(v);
  }

  type Tab = "launcher" | "minecraft" | "personal" | "account";
  let tab = $state<Tab>("launcher");
  const tabs: { id: Tab; label: string }[] = [
    { id: "launcher", label: t("Launcher") },
    { id: "minecraft", label: "Minecraft" },
    { id: "personal", label: t("Personalización") },
    { id: "account", label: t("Cuenta") },
  ];
  const tabEls: Record<Tab, HTMLButtonElement | undefined> = {
    launcher: undefined,
    minecraft: undefined,
    personal: undefined,
    account: undefined,
  };

  // Flechas izquierda/derecha entre pestañas (patrón de pestañas de ARIA).
  function onTabKey(e: KeyboardEvent) {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    e.preventDefault();
    const i = tabs.findIndex((t) => t.id === tab);
    const n = (i + (e.key === "ArrowRight" ? 1 : tabs.length - 1)) % tabs.length;
    tab = tabs[n].id;
    tabEls[tab]?.focus();
  }

</script>

<section class="page">
  <header class="page-header">
    <div class="page-icon settings"><Icon name="settings" size={20} /></div>
    <div class="page-title">
      <h1>{t("Ajustes")}</h1>
      <p class="sub">{t("Opciones del juego, privacidad, skin, cuentas y nombre offline.")}</p>
    </div>
  </header>

  <div class="utabs" style="--c: var(--col-settings)" role="tablist" aria-label={t("Ajustes")}>
    {#each tabs as t (t.id)}
      <button
        role="tab"
        id="tab-{t.id}"
        aria-controls="panel-{t.id}"
        aria-selected={tab === t.id}
        tabindex={tab === t.id ? 0 : -1}
        class:active={tab === t.id}
        bind:this={tabEls[t.id]}
        onclick={() => (tab = t.id)}
        onkeydown={onTabKey}>{t.label}</button
      >
    {/each}
  </div>

  {#if tab === "launcher"}
    <div role="tabpanel" id="panel-launcher" aria-labelledby="tab-launcher" class="panel">
      {#if optError}<p class="err" role="alert">{optError}</p>{/if}
      {#if !options && !optError}<p class="dim">{t("Cargando…")}</p>{/if}
      {#if options}
        <section class="group">
          <h2 class="section-label" style="--c: #5b8cff">Idioma / Language / Idioma</h2>
          <div class="card rows">
            <div class="row">
              <div class="txt">
                <div class="t">{t("Idioma de la interfaz")}</div>
                <div class="d">Select your language / Escolha seu idioma</div>
              </div>
              <select value={options.language} onchange={(e) => save({ language: e.currentTarget.value })}>
                {#each LANGS as l (l.id)}
                  <option value={l.id}>{l.label}</option>
                {/each}
              </select>
            </div>
          </div>
        </section>

        <section class="group">
          <h2 class="section-label" style="--c: #f5a524">{t("General")}</h2>
          <div class="card rows">
            <label class="row">
              <div class="txt">
                <div class="t">{t("Ocultar el launcher al jugar")}</div>
                <div class="d">{t("Si no, se minimiza. Vuelve al cerrar el juego, o antes desde el icono junto al reloj.")}</div>
              </div>
              <input type="checkbox" checked={options.hideOnPlay} onchange={(e) => save({ hideOnPlay: e.currentTarget.checked })} />
            </label>
            <label class="row">
              <div class="txt">
                <div class="t">{t("Recibir versiones beta")}</div>
                <div class="d">{t("Novedades antes que nadie, pero pueden tener errores. Se aplica la próxima vez que abras Next.")}</div>
              </div>
              <input type="checkbox" checked={options.betaUpdates} onchange={(e) => save({ betaUpdates: e.currentTarget.checked })} />
            </label>
            <div class="row">
              <div class="txt">
                <div class="t">{t("RAM predeterminada")}</div>
                <div class="d">{t("Memoria de los perfiles nuevos, los importados con código y los modpacks.")}{#if sysmem.totalMb} {t("Tu equipo tiene {n}.").replace("{n}", memoryLabel(sysmem.totalMb))}{/if}</div>
              </div>
              <select value={String(options.defaultMemoryMb)} onchange={(e) => save({ defaultMemoryMb: Number(e.currentTarget.value) })}>
                {#each memorySteps(sysmem.totalMb) as mb (mb)}
                  <option value={String(mb)}>{memoryLabel(mb)}</option>
                {/each}
                {#if !memorySteps(sysmem.totalMb).includes(options.defaultMemoryMb)}
                  <option value={String(options.defaultMemoryMb)}>{memoryLabel(options.defaultMemoryMb)}</option>
                {/if}
              </select>
            </div>
            <label class="row">
              <div class="txt">
                <div class="t">{t("Mostrar snapshots")}</div>
                <div class="d">{t("Versiones de prueba de Minecraft al crear o editar un perfil.")}</div>
              </div>
              <input type="checkbox" checked={options.showSnapshots} onchange={(e) => save({ showSnapshots: e.currentTarget.checked })} />
            </label>
          </div>
        </section>

        <section class="group">
          <h2 class="section-label" style="--c: #a07cff">{t("Vídeo")}</h2>
          <div class="card rows">
            <div class="row">
              <div class="txt">
                <div class="t">{t("Resolución del juego")}</div>
                <div class="d">{t("Tamaño de la ventana de Minecraft al abrirse.")}</div>
              </div>
              <label class="num">{t("Ancho")} <input type="number" min="1" max="16384" bind:value={width} onchange={saveSize} /></label>
              <label class="num">{t("Alto")} <input type="number" min="1" max="16384" bind:value={height} onchange={saveSize} /></label>
            </div>
            <label class="row">
              <div class="txt">
                <div class="t">{t("Pantalla completa")}</div>
                <div class="d">{t("Abre Minecraft a pantalla completa.")}</div>
              </div>
              <input type="checkbox" checked={options.fullscreen} onchange={(e) => save({ fullscreen: e.currentTarget.checked })} />
            </label>
          </div>
        </section>

        <section class="group">
          <h2 class="section-label" style="--c: #a07cff">{t("Complementos")}</h2>
          <div class="card rows">
            <div class="row">
              <div class="txt">
                <div class="t">{t("Fuente preferida")}</div>
                <div class="d">{t("Dónde se busca primero en Complementos.")}</div>
              </div>
              <select value={options.preferredSource} onchange={(e) => save({ preferredSource: e.currentTarget.value as Options["preferredSource"] })}>
                <option value="modrinth">{t("Modrinth")}</option>
                <option value="curseforge">{t("CurseForge")}</option>
              </select>
            </div>
            <label class="row">
              <div class="txt">
                <div class="t">{t("Instalar la última versión aunque sea beta")}</div>
                <div class="d">{t("Si no, se instala la última versión estable.")}</div>
              </div>
              <input type="checkbox" checked={options.preferLatestVersion} onchange={(e) => save({ preferLatestVersion: e.currentTarget.checked })} />
            </label>
          </div>
        </section>
        <section class="group">
          <h2 class="section-label" style="--c: #7c87f5">{t("Integraciones")}</h2>
          <div class="card rows">
            <label class="row">
              <div class="txt">
                <div class="t">{t("Discord Rich Presence")}</div>
                <div class="d">{t("Muestra en tu perfil de Discord a qué estás jugando con KeroLauncher.")}</div>
              </div>
              <input type="checkbox" checked={options.discordRpc} onchange={(e) => save({ discordRpc: e.currentTarget.checked })} />
            </label>
          </div>
        </section>

        <section class="group">
          <h2 class="section-label" style="--c: #22c55e">{t("Depuración")}</h2>
          <div class="card rows">
            <label class="row">
              <div class="txt">
                <div class="t">{t("Consola de depuración")}</div>
                <div class="d">
                  {t("Muestra el registro del juego en Jugar. Útil si un mod falla. Si no ocultas el launcher, se queda abierto al jugar.")}
                </div>
              </div>
              <input type="checkbox" checked={options.debugConsole} onchange={(e) => save({ debugConsole: e.currentTarget.checked })} />
            </label>
          </div>
        </section>
      {/if}

      <section class="group">
        <h2 class="section-label" style="--c: #2ec4b6">{t("Datos y almacenamiento")}</h2>
        <div class="card rows">
          <div class="row">
            <div class="txt">
              <div class="t">{t("Carpeta de datos")}</div>
              <div class="d">
                {t("La carpeta .TecniLauncher: los mismos perfiles, mundos y ajustes de siempre.")}
              </div>
            </div>
          </div>
          <div class="row">
            <div class="txt">
              <div class="t">{t("Limpiar caché")}</div>
              <div class="d">
                {t("Temporales y registros viejos. No toca mundos ni mods.")}
                {#if cache}
                  {cache.total ? t("Ahora: {v1}.", { v1: size(cache.total) }) : t("Ahora no hay nada que limpiar.")}
                {/if}
              </div>
              {#if cacheNote}<div class="d" role="status">{cacheNote}</div>{/if}
            </div>
            <button class="secondary" class:danger={confirmClear} disabled={cacheBusy || (cache !== null && cache.total === 0)} onclick={clearCache}>
              {cacheBusy ? t("Limpiando…") : confirmClear ? t("¿Seguro? Pulsa otra vez") : t("Limpiar caché")}
            </button>
          </div>
        </div>
      </section>

      <section class="group">
        <h2 class="section-label" style="--c: #f472b6">{t("Privacidad y estadísticas")}</h2>
        <div class="card rows">
          <label class="row">
            <div class="txt">
              <div class="t">{t("Estadísticas de uso voluntarias")}</div>
              {#if statsNote}<div class="d" role="status">{statsNote}</div>
              {:else}<div class="d">
                {#if stats && !stats.available}{t("No disponibles en este sistema.")}
                {:else if stats?.enabled}{t("Activadas. Gracias por ayudar a mejorar KeroLauncher.")}
                {:else}{t("Desactivadas. No se envía nada.")}{/if}
              </div>{/if}
            </div>
            <input
              type="checkbox"
              checked={stats?.enabled ?? false}
              disabled={statsBusy || !stats?.available}
              onchange={(e) => toggleStats(e.currentTarget.checked)}
            />
          </label>
          <div class="row">
            <div class="txt">
              <div class="t">{t("Qué se recopila")}</div>
              <div class="d">
                {t("Solo si lo activas: un identificador aleatorio de esta instalación (no está ligado a tu cuenta), la versión del launcher, tu sistema, la versión de Minecraft y el loader al pulsar Jugar, si el juego arrancó o el tipo de error, y cuánto duró la sesión del launcher. Nunca se envían tu cuenta, correo, nombre de usuario, UUID, nombres de perfiles, rutas ni hardware. Tu IP no se guarda: solo se usa un hash temporal para limitar abusos. Los datos se borran a los 30 días y, al desactivarlo, se pide su borrado. Next tiene su propio identificador, distinto del launcher anterior.")}
              </div>
              <button class="link" onclick={() => openLink("privacy")}>{t("Política de privacidad ↗")}</button>
            </div>
          </div>
          <details class="row pol">
            <summary class="t">{t("Amigos y tus datos")}</summary>
            <ul class="d">
              <li>{t("Al abrir Next con cuenta Microsoft o TecniStudio apareces en Amigos con tu nombre: otros pueden encontrarte solo escribiendo tu nombre exacto.")}</li>
              <li>{t("Se guarda: tu nombre y UUID de Minecraft (cuenta Microsoft, comprobados con Mojang) o tu usuario TecniStudio, si estás en línea, tu última conexión redondeada a 5 minutos, tus solicitudes, amigos y bloqueos.")}</li>
              <li>{t("Tu token de Minecraft nunca se guarda: solo un resumen cifrado durante 1 hora para no preguntar a Mojang cada vez.")}</li>
              <li>{t("Solo tus amigos ven si estás en línea y tu última conexión, y puedes ocultarlo en Amigos → Privacidad. Nadie ve tu correo, IP, mods, servidores ni perfiles.")}</li>
              <li>{t("Chat: solo texto y solo con tus amigos. Los mensajes se guardan 30 días y luego se borran solos. Si reportas a alguien, se guarda una copia de sus últimos mensajes contigo para revisarlo.")}</li>
              <li>{t("Mundos con amigos: la invitación (con las direcciones IP de tu PC) va por el chat. La conexión es directa entre los dos PCs; si no se puede, pasa cifrada por un servidor de n0 (los creadores de iroh), que ve vuestras IP pero no el juego.")}</li>
              <li>{t("Estos datos solo se usan para Amigos. No se venden ni se usan para publicidad. Para borrarlos, elimina tu cuenta TecniStudio o pídelo en Discord.")}</li>
            </ul>
          </details>
        </div>
      </section>

    </div>
  {:else if tab === "minecraft"}
    <div role="tabpanel" id="panel-minecraft" aria-labelledby="tab-minecraft" class="panel">
      {#if visible}<MinecraftOptions />{/if}
    </div>
  {:else if tab === "personal"}
    <div role="tabpanel" id="panel-personal" aria-labelledby="tab-personal" class="panel">
      <section class="group">
        <h2 class="section-label" style="--c: #5b8cff">{t("Skin del jugador")}</h2>
        <div class="card skin">
          <div class="viewer">
            {#if skin?.viewerUrl}
              <iframe
                src={skin.viewerUrl}
                title={t("Vista 3D de la skin")}
                sandbox="allow-scripts allow-same-origin"
                referrerpolicy="no-referrer"
              ></iframe>
            {:else}
              <div class="noskin">{skinLoading ? t("Cargando…") : t("Sin skin")}</div>
            {/if}
          </div>
          <div class="txt">
            <div class="t">{skin?.name || t("Sin nombre")}</div>
            <div class="d">
              {#if !skin || skin.account === "offline"}
                {t("Modo offline: se ve la skin pública de ese nombre.")}
              {:else if skin.account === "tecnistudio"}
                {t("La skin de tu cuenta TecniStudio. Se cambia en la web de TecniStudio.")}
              {:else}
                {t("La skin de tu cuenta Microsoft. Se cambia en minecraft.net.")}
              {/if}
            </div>
            {#if skinError}<p class="err" role="alert">{skinError}</p>{/if}
            <div class="btns">
              {#if skin?.account === "tecnistudio"}
                <button class="primary" onclick={() => openLink("skinTecnistudio")}>{t("Gestionar en TecniStudio ↗")}</button>
              {:else if skin?.account === "microsoft"}
                <button class="primary" onclick={() => openLink("skinMinecraft")}>{t("Abrir minecraft.net ↗")}</button>
              {/if}
              <button onclick={loadSkin} disabled={skinLoading}>{t("Recargar skin")}</button>
            </div>
          </div>
        </div>
      </section>
    </div>
  {:else}
    <div role="tabpanel" id="panel-account" aria-labelledby="tab-account" class="panel">
      <AccountsPanel />
      <section class="group">
        <h2 class="section-label" style="--c: #f5a524">{t("Modo offline")}</h2>
        <div class="card offline">
          {#if library}
            <OfflineName {library} {onSaved} idPrefix="acc" />
            {#if library.offlineUuid}
              <p class="d">
                {t("Identidad (UUID offline):")} <span class="mono">{library.offlineUuid}</span>
              </p>
            {/if}
            <p class="d">
              {t("Sirve para jugar solo y en servidores sin cuenta oficial.")}
            </p>
          {:else if libraryError}
            <p class="d">{t("No se pudo leer la carpeta de Jugar: {error}", { error: libraryError })}</p>
          {:else}
            <p class="d">{t("No se encontró la carpeta del launcher.")}</p>
          {/if}
        </div>
      </section>
      <p class="dim">{t("Tu sesión se guarda de forma segura en este equipo.")}</p>
    </div>
  {/if}
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 22px;
    max-width: 820px;
  }

  .rows {
    padding: 4px 18px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 20px;
    padding: 14px 0;
  }


  .txt {
    flex: 1;
    min-width: 0;
  }

  .t {
    font-weight: 600;
    font-size: 14px;
  }

  .d {
    color: var(--text-dim);
    font-size: 12px;
    margin-top: 3px;
  }

  label.row {
    cursor: pointer;
  }

  .row + .row {
    border-top: 1px solid var(--border);
  }

  .num {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-dim);
  }

  .num input {
    width: 80px;
  }


  .err {
    color: var(--danger, #e5534b);
    margin: 0;
  }

  .skin {
    display: flex;
    gap: 22px;
    padding: 16px 18px;
    align-items: flex-start;
  }

  .viewer {
    width: 210px;
    height: 280px;
    flex: none;
    border-radius: 10px;
    overflow: hidden;
    background: var(--bg-card-alt);
  }

  .viewer iframe {
    width: 100%;
    height: 100%;
    border: 0;
  }

  .noskin {
    display: grid;
    place-items: center;
    height: 100%;
    color: var(--text-dim);
    font-size: 13px;
  }

  .btns {
    display: flex;
    gap: 8px;
    margin-top: 14px;
    flex-wrap: wrap;
  }

  .link {
    background: none;
    border: 0;
    padding: 0;
    margin-top: 8px;
    color: var(--accent);
    cursor: pointer;
    font-size: 12px;
  }

  .offline {
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .offline .d {
    margin: 0;
  }

  .mono {
    font-family: ui-monospace, Consolas, monospace;
    overflow-wrap: anywhere;
  }
  .pol summary {
    cursor: pointer;
  }
  .pol ul {
    margin: 8px 0 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
</style>
