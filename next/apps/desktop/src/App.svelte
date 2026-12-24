<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { watchUpdates } from "./lib/updateWatch";
  import { i18n, setLang, t } from "./lib/i18n";
  import logo from "./assets/kero-logo.png";
  import Icon from "./components/Icon.svelte";
  import TitleBar from "./components/TitleBar.svelte";
  import { accounts, activeAccount, loadAccounts } from "./lib/accounts.svelte";
  import Addons from "./views/Addons.svelte";
  import Modpacks from "./views/Modpacks.svelte";
  import { openLink, windowState, type WindowState, optionsGet, reloadLibrary, updateCheck, updateInstall, onboardingGet, onboardingDone, statsSet, type UpdateInfo } from "./lib/api";
  import KeroClient from "./views/KeroClient.svelte";
  import Play from "./views/Play.svelte";
  import Settings from "./views/Settings.svelte";
  import Friends from "./views/Friends.svelte";
  import { social, pokeSocial, watchSocial, dismiss, unreadTotal } from "./lib/social.svelte";
  import { toast, toasts, closeToast } from "./lib/toast.svelte";

  const current = $derived.by(() => {
    void lang; // su texto se traduce al cambiar el idioma
    return activeAccount(accounts.view);
  });
  void loadAccounts();

  /** Barra propia (Windows) y sistema: en macOS Next es experimental. */
  let win = $state<WindowState | null>(null);
  void windowState().then((w) => (win = w)).catch(() => {});

  type Section = "play" | "client" | "addons" | "modpacks" | "friends" | "settings";

  /** Ajustes › «Consola de depuración»: muestra la consola en Jugar. */
  let consoleOn = $state(false);
  /** Idioma en uso: al cambiar, `{#key}` vuelve a dibujar toda la interfaz. */
  let lang = $state(i18n.lang);
  function refreshOptions() {
    void optionsGet()
      .then((o) => {
        consoleOn = o.debugConsole;
        setLang(o.language);
        lang = i18n.lang;
      })
      .catch(() => {});
  }
  // La carpeta se abre en Jugar después de arrancar: se vuelve a mirar al cambiar de sección.
  $effect(() => {
    void section;
    refreshOptions();
  });

  let section = $state<Section>("play");
  /** Perfil a abrir en Complementos (botón «Mods» de Jugar). */
  let addonsProfile = $state<string | null>(null);
  const inSettings = $derived(section === "settings");
  /** Veces que se pulsó Amigos: cada una actualiza la lista, aunque ya estuviera abierta. */
  let friendsOpened = $state(0);
  function openFriends() {
    section = "friends";
    friendsOpened++;
    pokeSocial();
  }

  // Amigos: «en línea» mientras el launcher está abierto con cuenta Microsoft o TecniStudio.
  // Una sola llamada periódica: avisa de que sigues en línea y trae los no leídos.
  const socialAccount = $derived.by(() => {
    const v = accounts.view;
    if (v?.active === "microsoft") return `microsoft:${v.microsoft?.name ?? ""}`;
    if (v?.active === "tecnistudio") return `tecnistudio:${v.tecnistudio?.name ?? ""}`;
    return null;
  });
  $effect(() => {
    if (socialAccount) return untrack(() => watchSocial());
  });
  let play = $state<ReturnType<typeof Play> | null>(null);

  // Avisa de cualquier actualización; si falla la consulta, vuelve a intentarlo.
  let update = $state<UpdateInfo | null>(null);
  let updateOpen = $state(false);
  let updating = $state(false);
  let updateError = $state<string | null>(null);
  onMount(() => watchUpdates(updateCheck, (u) => {
    update = u;
    updateOpen = true;
  }));
  // Al abrir: primero la bienvenida y luego, si toca, el consentimiento de estadísticas.
  let welcome = $state(false);
  let consent = $state(false);
  let askConsentNext = false;
  void onboardingGet()
    .then((o) => {
      welcome = o.showWelcome;
      askConsentNext = o.askConsent;
      if (!welcome) consent = askConsentNext;
    })
    .catch(() => {});
  function closeWelcome() {
    welcome = false;
    void onboardingDone(true, false).catch(() => {});
    consent = askConsentNext;
  }
  async function answerConsent(yes: boolean) {
    consent = false;
    void onboardingDone(false, true).catch(() => {});
    if (yes) await statsSet(true).catch(() => {});
  }

  async function runUpdate() {
    updating = true;
    updateError = null;
    try {
      if (await updateInstall()) {
        updating = false;
        updateOpen = false;
        toast.info(t("Se abrió la página de descarga en tu navegador. Baja ahí el instalador de tu sistema."));
      }
    } catch (e) {
      updateError = (e as { message?: string })?.message ?? String(e);
      updating = false;
    }
  }
</script>

{#key lang}
{#if win?.custom}<TitleBar />{/if}
<div class="shell" class:framed={win?.custom}>
  <aside class="sidebar">
    <div class="brand">
      <img src={logo} alt="" width="36" height="36" />
      <div class="brand-text">
        <div class="word">{t("Kero")}<b>{t("Launcher")}</b></div>
        <div class="sub">
          {t("by TecniStudio")}
          {#if win?.os === "macos"}<span class="exp" title={t("En Mac todavía se está probando: puede fallar.")}>{t("Experimental")}</span>{/if}
        </div>
      </div>
    </div>

    <nav class="nav" aria-label={t("Secciones")}>
      <button
        class="item play"
        aria-current={section === "play" ? "page" : undefined}
        title={t("Jugar")}
        onclick={() => (section = "play")}
      >
        <span class="ico"><Icon name="play" /></span><span class="lbl">{t("Jugar")}</span>
      </button>
      <button
        class="item addons"
        aria-current={section === "addons" ? "page" : undefined}
        title={t("Complementos")}
        onclick={() => (section = "addons")}
      >
        <span class="ico"><Icon name="mods" /></span><span class="lbl">{t("Complementos")}</span>
      </button>
      <button
        class="item modpacks"
        aria-current={section === "modpacks" ? "page" : undefined}
        title={t("Modpacks")}
        onclick={() => (section = "modpacks")}
      >
        <span class="ico"><Icon name="pack" /></span><span class="lbl">{t("Modpacks")}</span>
      </button>
      <button
        class="item client"
        aria-current={section === "client" ? "page" : undefined}
        title={t("KeroClient")}
        onclick={() => (section = "client")}
      >
        <span class="ico"><Icon name="bolt" /></span><span class="lbl">{t("KeroClient")}</span>
      </button>
      <button
        class="item friends"
        aria-current={section === "friends" ? "page" : undefined}
        title={t("Amigos")}
        onclick={openFriends}
      >
        <span class="ico"><Icon name="friends" /></span><span class="lbl">{t("Amigos")}</span>{#if unreadTotal() > 0}<span class="badge">{unreadTotal()}</span>{/if}
      </button>
      <hr />
      <button
        class="item settings"
        aria-current={inSettings ? "page" : undefined}
        title={t("Ajustes")}
        onclick={() => (section = "settings")}
      >
        <span class="ico"><Icon name="settings" /></span><span class="lbl">{t("Ajustes")}</span>
      </button>
    </nav>

    <div class="foot">
      <div class="links">
        <button class="link" title="Discord" aria-label="Discord" onclick={() => void openLink("discord").catch(() => {})}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M20.317 4.37a19.8 19.8 0 0 0-4.885-1.515.07.07 0 0 0-.079.037c-.21.375-.444.865-.608 1.25a18.3 18.3 0 0 0-5.487 0 12.6 12.6 0 0 0-.617-1.25.08.08 0 0 0-.079-.037A19.7 19.7 0 0 0 3.677 4.37a.07.07 0 0 0-.032.027C.533 9.046-.32 13.58.099 18.057a.08.08 0 0 0 .031.057 19.9 19.9 0 0 0 5.993 3.03.08.08 0 0 0 .084-.028c.462-.63.874-1.295 1.226-1.994a.076.076 0 0 0-.041-.106 13 13 0 0 1-1.872-.892.077.077 0 0 1-.008-.128c.126-.094.252-.192.372-.291a.07.07 0 0 1 .077-.01c3.928 1.793 8.18 1.793 12.062 0a.07.07 0 0 1 .078.009c.12.099.246.198.373.292a.077.077 0 0 1-.006.127 12.3 12.3 0 0 1-1.873.892.077.077 0 0 0-.041.107c.36.698.772 1.362 1.225 1.993a.08.08 0 0 0 .084.028 19.8 19.8 0 0 0 6.002-3.03.08.08 0 0 0 .032-.054c.5-5.177-.838-9.674-3.549-13.66a.06.06 0 0 0-.031-.03zM8.02 15.33c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.956-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.956 2.418-2.157 2.418m7.975 0c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.955-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.946 2.418-2.157 2.418"/></svg>
        </button>
        <button class="link" title="GitHub" aria-label="GitHub" onclick={() => void openLink("github").catch(() => {})}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12"/></svg>
        </button>
        {#if update}
          <button class="link upd" title={t("Actualizar a {v}", { v: update.version })} onclick={() => (updateOpen = true)}>
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12M6 9l6 6 6-6M5 21h14"/></svg>
            <span>{update.version}</span>
          </button>
        {/if}
      </div>
      <div class="account">
        <span class="avatar"><Icon name="user" size={16} /></span>
        {#if current}
          <span class="who"><span>{current.name}</span><span class="faint">{current.label}</span></span>
        {:else}
          <span class="who"><span>{t("Sin cuenta")}</span><span class="faint">{t("Modo offline")}</span></span>
        {/if}
      </div>
    </div>
  </aside>

  <main class="content">
    <!-- Las vistas se mantienen montadas para conservar lo cargado al cambiar de sección. -->
    <div class="view" hidden={section !== "play"}><Play bind:this={play} {consoleOn} shown={section === "play"} onMods={(id) => { addonsProfile = id; section = "addons"; }} /></div>
    <div class="view" hidden={section !== "client"}>
      <KeroClient visible={section === "client"} />
    </div>
    <div class="view" hidden={section !== "addons"}>
      <Addons visible={section === "addons"} wantProfile={addonsProfile} onWanted={() => (addonsProfile = null)} />
    </div>
    <div class="view" hidden={section !== "modpacks"}>
      <Modpacks
        visible={section === "modpacks"}
        onInstalled={() => void reloadLibrary().then((v) => v && play?.replaceLibrary(v))}
      />
    </div>
    <div class="view" hidden={section !== "friends"}>
      <Friends visible={section === "friends"} opened={friendsOpened} />
    </div>
    <div class="view" hidden={section !== "settings"}>
      <Settings
        onLibrary={(v) => {
          play?.replaceLibrary(v);
          refreshOptions();
        }}
        visible={section === "settings"}
      />
    </div>
  </main>
</div>
{#if social.notices.length || toasts.list.length}
  <div class="notices" aria-live="polite">
    {#each toasts.list as n (n.id)}
      <div class="notice toast {n.kind}" role={n.kind === "error" ? "alert" : "status"}>
        <span class="ti" aria-hidden="true">{n.kind === "ok" ? "✓" : n.kind === "error" ? "!" : "i"}</span>
        <span class="tt">{n.text}</span>
        <button class="x" aria-label={t("Cerrar")} onclick={() => closeToast(n.id)}>×</button>
      </div>
    {/each}
    {#each social.notices as n (n.key)}
      <div class="notice" class:invite={n.kind === "invite"}>
        <button class="x" aria-label={t("Cerrar")} onclick={() => dismiss(n.key)}>×</button>
        {#if n.kind === "invite"}
          <b>🌍 {t("{n} te invita a su mundo", { n: n.name })}</b>
          <span class="faint">Minecraft {n.version} · {n.loader}</span>
          <div class="row">
            <button class="primary" onclick={() => { social.join = { invite: n.body, name: n.name }; section = "friends"; dismiss(n.key); }}>{t("Unirse")}</button>
          </div>
        {:else}
          <b>{t("Mensaje de {n}", { n: n.name })}</b>
          <span class="msg">{n.body}</span>
          <div class="row">
            <button class="secondary" onclick={() => { social.openChat = n.friendId; section = "friends"; dismiss(n.key); }}>{t("Responder")}</button>
          </div>
        {/if}
      </div>
    {/each}
  </div>
{/if}
{#if welcome}
  <div class="u-overlay" role="presentation">
    <div class="u-modal" role="dialog" aria-modal="true" aria-label={t("Bienvenida")}>
      <div class="w-brand">{t("Kero")}<b>{t("Launcher")}</b></div>
      <h2>{t("Bienvenido a KeroLauncher")}</h2>
      <p class="faint">{t("El mismo KeroLauncher, más rápido y ligero. Con tus perfiles, mods y mundos.")}</p>
      <h3>{t("NOVEDADES")}</h3>
      <ul>
        <li>{t("Jugar y Perfiles juntos: crea, edita, comparte con código o borra desde el mismo sitio.")}</li>
        <li>{t("Complementos busca en Modrinth y CurseForge a la vez, con pestaña TecniStudio.")}</li>
        <li>{t("Actualiza los mods de un perfil con un clic.")}</li>
        <li>{t("Next avisa cuando hay una versión nueva y se actualiza solo.")}</li>
      </ul>
      <div class="u-row end">
        <button class="tinted" style="--c: var(--col-play)" onclick={closeWelcome}>{t("EMPEZAR")}</button>
      </div>
    </div>
  </div>
{:else if consent}
  <div class="u-overlay" role="presentation">
    <div class="u-modal" role="dialog" aria-modal="true" aria-label={t("¿Quieres ayudar a mejorar KeroLauncher?")}>
      <h2>{t("¿Quieres ayudar a mejorar KeroLauncher?")}</h2>
      <p class="faint">{t("Puedes enviar estadísticas de uso voluntarias para saber cuántas instalaciones están activas, qué versiones de Minecraft y loaders se usan y si los lanzamientos funcionan. Está desactivado salvo que lo aceptes.")}</p>
      <h3>{t("Qué se envía")}</h3>
      <p class="faint">{t("Un identificador aleatorio de esta instalación (seudónimo, no ligado a tu cuenta), la versión del launcher, el sistema, la versión de Minecraft y el loader al pulsar Jugar, si el juego arrancó o el tipo de error, y la duración de la sesión del launcher.")}</p>
      <h3>{t("Qué no se envía nunca")}</h3>
      <p class="faint">{t("Tu cuenta de Microsoft o TecniStudio, tokens, correo, nombre de usuario, UUID, nombres de perfiles, rutas de archivos, hardware ni logs. Tu IP no se guarda: solo se usa un hash temporal para limitar abusos.")}</p>
      <p class="faint">{t("Los datos se guardan como máximo 30 días. Puedes cambiar de opinión cuando quieras en Ajustes › Privacidad y estadísticas; al desactivarlo se pide el borrado de tus datos.")}</p>
      <button class="linkish" onclick={() => void openLink("privacy").catch(() => {})}>{t("Política de privacidad")}</button>
      <div class="u-row end">
        <button class="secondary" onclick={() => answerConsent(false)}>{t("No participar")}</button>
        <button class="secondary" onclick={() => answerConsent(true)}>{t("Aceptar estadísticas")}</button>
      </div>
    </div>
  </div>
{:else if updateOpen && update}
  <div class="u-overlay" role="presentation" onclick={(e) => { if (e.target === e.currentTarget && !updating) updateOpen = false; }}>
    <div class="u-modal" role="dialog" aria-modal="true" aria-label={t("Actualización disponible")}>
      <h2>{t("Actualización disponible")}</h2>
      <p class="faint">
        {t("Tienes la {a}. Se actualiza a la {b}.", { a: update.current, b: update.version })}
        {#if update.channel === "beta"}<span class="badge">{t("Beta")}</span>{/if}
      </p>
      {#if update.notes.length}
        <h3>{t("Cambios")}</h3>
        <ul>{#each update.notes as n, i (i)}<li>{n}</li>{/each}</ul>
      {/if}
      {#if updateError}<p class="u-err" role="alert">{updateError}</p>{/if}
      <div class="u-row">
        <button class="tinted" style="--c: var(--col-play)" onclick={runUpdate} disabled={updating}>
          {updating ? t("Descargando…") : t("Actualizar ahora")}
        </button>
        <button class="secondary" onclick={() => (updateOpen = false)} disabled={updating}>{t("Más tarde")}</button>
      </div>
    </div>
  </div>
{/if}
{/key}

<style>
  .shell {
    display: grid;
    grid-template-columns: 236px 1fr;
    height: 100%;
  }
  /* Debajo de la barra propia (37 px, borde incluido). */
  .shell.framed {
    height: calc(100% - 37px);
  }
  .exp {
    display: inline-block;
    margin-left: 4px;
    padding: 0 6px;
    border-radius: 999px;
    font-size: 10px;
    font-weight: 600;
    background: rgba(245, 165, 36, 0.18);
    color: #f5a524;
  }

  .sidebar {
    background: var(--bg-sidebar);
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 24px 20px 24px 24px;
  }

  /* Como el WPF: solo la marca en texto. El logo queda para la barra estrecha. */
  .brand img {
    display: none;
    border-radius: 9px;
    flex: none;
  }

  .word {
    font-weight: 700;
    font-size: 21px;
    line-height: 1.15;
  }

  .word b {
    color: var(--accent);
    font-weight: 700;
  }

  .sub {
    color: var(--text-faint);
    font-size: 11px;
    margin: 2px 0 0 1px;
  }

  .nav {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 0 12px;
  }

  .nav hr {
    border: 0;
    border-top: 1px solid var(--border);
    margin: 12px 8px;
  }

  /* MenuButtonStyle del WPF: el color de la sección llega en --c. */
  .item {
    justify-content: flex-start;
    gap: 12px;
    min-height: 42px;
    padding: 0 12px;
    border-radius: 9px;
    background: transparent;
    color: var(--text-dim);
    font-weight: 400;
    position: relative;
    text-align: left;
  }

  .item:hover:not([aria-current="page"]) {
    background: var(--bg-hover);
    color: var(--text);
  }

  .item .ico {
    width: 28px;
    height: 28px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    flex: none;
    color: var(--c);
    background: color-mix(in srgb, var(--c) 14%, transparent);
  }

  .item .ico :global(svg) {
    width: 16px;
    height: 16px;
  }

  .item .lbl {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .play { --c: var(--col-play); }
  .addons { --c: var(--col-mods); }
  .modpacks { --c: var(--col-modpacks); }
  .client { --c: var(--col-client); }
  .friends { --c: #22c55e; }
  .settings { --c: var(--col-settings); }

  .item[aria-current="page"],
  .item[aria-current="page"]:hover {
    background: color-mix(in srgb, var(--c) 13%, transparent);
    color: var(--text);
    font-weight: 600;
  }

  .item[aria-current="page"] .ico {
    background: color-mix(in srgb, var(--c) 25%, transparent);
  }

  .item[aria-current="page"]::before {
    content: "";
    position: absolute;
    left: 0;
    top: 12px;
    bottom: 12px;
    width: 3px;
    border-radius: 1.5px;
    background: var(--c);
  }

  .foot {
    margin-top: auto;
    padding: 12px;
  }

  .account {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px;
    border-radius: 12px;
    background: var(--bg-card);
    border: 1px solid var(--border);
  }

  .avatar {
    width: 34px;
    height: 34px;
    border-radius: 50%;
    background: var(--bg-card-alt);
    color: var(--text-faint);
    display: grid;
    place-items: center;
    flex: none;
  }

  .who {
    display: flex;
    flex-direction: column;
    font-weight: 600;
    min-width: 0;
  }

  .who .faint {
    font-weight: 400;
    font-size: 11px;
  }

  .content {
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  /* D14: si la ventana es más pequeña que el contenido, se desplaza en vez de reducirse. */
  .view {
    height: 100%;
    overflow-y: auto;
  }

  .view[hidden] {
    display: none;
  }

  /* Ventana estrecha: barra lateral solo con iconos (el nombre queda en la descripción). */
  @media (max-width: 999px) {
    .shell {
      grid-template-columns: 72px 1fr;
    }

    .brand {
      justify-content: center;
      padding: 18px 0 14px;
    }

    .brand img {
      display: block;
    }

    .brand-text,
    .lbl,
    .who {
      display: none;
    }

    .nav {
      padding: 4px 10px;
    }

    .item {
      justify-content: center;
      padding: 0;
    }


    .foot {
      padding: 10px;
    }

    .account {
      justify-content: center;
      padding: 8px 0;
    }
  }

  @media (max-height: 600px) {
    .brand {
      padding-top: 12px;
      padding-bottom: 8px;
    }

    .item {
      min-height: 38px;
    }
  }
  .links {
    display: flex;
    gap: 6px;
    margin-bottom: 8px;
  }
  .link {
    min-height: 30px;
    width: 30px;
    padding: 0;
    display: grid;
    place-items: center;
    color: var(--text-dim);
  }
  .link:hover {
    color: var(--text);
  }
  .link.upd {
    width: auto;
    padding: 0 8px;
    gap: 5px;
    display: flex;
    align-items: center;
    color: #fff;
    background: #2ec46d;
    font-size: 11px;
    font-weight: 700;
  }
  .link.upd:hover {
    color: #fff;
    filter: brightness(1.1);
  }
  .u-overlay {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.7);
    display: grid;
    place-items: center;
    z-index: 100;
  }
  .u-modal {
    width: min(460px, calc(100vw - 40px));
    max-height: calc(100vh - 80px);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 20px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-strong);
    border-radius: 16px;
  }
  .u-modal h2 {
    margin: 0;
    font-size: 17px;
  }
  .u-modal h3 {
    margin: 4px 0 0;
    font-size: 13px;
  }
  .u-modal ul {
    margin: 0;
    padding-left: 18px;
    font-size: 13px;
  }
  .u-err {
    color: var(--danger, #f87171);
    font-size: 12px;
  }
  .u-row {
    display: flex;
    gap: 8px;
  }
  .u-row.end {
    justify-content: flex-end;
  }
  .w-brand {
    font-size: 20px;
    font-weight: 800;
  }
  .w-brand b {
    color: #5b8cff;
  }
  .linkish {
    align-self: flex-start;
    min-height: 0;
    padding: 0;
    background: none;
    border: 0;
    color: #5b8cff;
    text-decoration: underline;
    font-size: 12px;
  }
  .badge {
    background: var(--col-client);
    color: #fff;
    border-radius: 10px;
    padding: 0 6px;
    font-size: 11px;
    line-height: 18px;
    flex: none;
  }
  .notices {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: 50;
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 300px;
  }
  .notice {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px 14px;
    border-radius: 12px;
    background: var(--bg-2, #161a22);
    border: 1px solid color-mix(in srgb, var(--col-client) 35%, transparent);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.4);
    animation: pop 0.18s ease-out;
  }
  .notice.invite {
    border-color: color-mix(in srgb, var(--col-play) 60%, transparent);
  }
  .notice .msg {
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    word-break: break-word;
  }
  .notice .row {
    display: flex;
    justify-content: flex-end;
    margin-top: 4px;
  }
  .notice .x {
    position: absolute;
    top: 4px;
    right: 6px;
    background: none;
    border: 0;
    color: inherit;
    opacity: 0.6;
    font-size: 16px;
    cursor: pointer;
  }
  .notice.toast {
    flex-direction: row;
    align-items: center;
    gap: 10px;
    padding: 10px 30px 10px 12px;
    border-color: var(--border-strong);
  }
  .toast .ti {
    flex: none;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-size: 12px;
    font-weight: 700;
    color: #fff;
    background: var(--col-play);
  }
  .toast.ok .ti { background: #22c55e; }
  .toast.error { border-color: color-mix(in srgb, var(--danger) 55%, transparent); }
  .toast.error .ti { background: var(--danger); }
  .toast .tt {
    font-size: 13px;
    word-break: break-word;
  }
  @keyframes pop {
    from { transform: translateY(8px); opacity: 0; }
  }
</style>
