// PROPUESTA VISUAL. Dibuja la barra de la maqueta y la barra lateral, y cambia idioma, tamaño y
// notas. No hay red, cuentas, instalaciones ni escritura de datos: solo cambia lo que se ve.
(function () {
  "use strict";

  const ICONS = {
    play: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M8 5l11 7-11 7z"/></svg>',
    store: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"><path d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z"/></svg>',
    bolt: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"><path d="M13 2L4 14h8l-1 8 9-12h-8z"/></svg>',
    friends: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="9" cy="8" r="3.5"/><path d="M2.5 20c0-3.6 2.9-6 6.5-6s6.5 2.4 6.5 6"/><path d="M16 4.6a3.5 3.5 0 010 6.8M18 14.4c2 .7 3.5 2.7 3.5 5.6"/></svg>',
    settings: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M4 6h9M17 6h3M4 12h3M11 12h9M4 18h7M15 18h5M15 4v4M9 10v4M13 16v4"/></svg>',
    search: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="11" cy="11" r="7"/><path d="M16 16l4 4"/></svg>',
    plus: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>',
    download: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4v11M7 10l5 5 5-5M5 20h14"/></svg>',
    more: '<svg viewBox="0 0 24 24" fill="currentColor"><circle cx="5" cy="12" r="1.8"/><circle cx="12" cy="12" r="1.8"/><circle cx="19" cy="12" r="1.8"/></svg>',
    clock: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></svg>',
    folder: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"><path d="M3 7a2 2 0 012-2h4l2 2h8a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z"/></svg>',
    check: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>',
    warn: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l10 18H2z"/><path d="M12 10v5M12 18v.01"/></svg>',
    pack: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"><path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5M12 12v9"/></svg>',
    mods: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"><path d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z"/></svg>',
  };
  window.ICONS = ICONS;

  // Textos comunes en los tres idiomas del WPF (es-ES, en-US, pt-BR). Las páginas añaden los suyos.
  const T = {
    es: {
      "nav.play": "Jugar", "nav.addons": "Complementos", "nav.modpacks": "ModPacks", "nav.client": "KeroClient", "nav.friends": "Amigos",
      "nav.settings": "Ajustes", "soon": "Próximamente", "acc.type.offline": "Sin conexión",
      "acc.change": "Cuenta",
    },
    en: {
      "nav.play": "Play", "nav.addons": "Add-ons", "nav.modpacks": "ModPacks", "nav.client": "KeroClient", "nav.friends": "Friends",
      "nav.settings": "Settings", "soon": "Coming soon", "acc.type.offline": "Offline",
      "acc.change": "Account",
    },
    pt: {
      "nav.play": "Jogar", "nav.addons": "Complementos", "nav.modpacks": "ModPacks", "nav.client": "KeroClient", "nav.friends": "Amigos",
      "nav.settings": "Configurações", "soon": "Em breve", "acc.type.offline": "Offline",
      "acc.change": "Conta",
    },
  };
  window.KERO_T = T;

  function sidebar(active) {
    const item = (key, href, ico, color) =>
      `<a href="${href}" style="--c:${color}" ${active === key ? 'aria-current="page"' : ""} title="" data-tt="nav.${key}">
         <span class="ico">${ICONS[ico]}</span><span class="lbl" data-t="nav.${key}"></span></a>`;
    return `
      <aside class="sidebar" aria-label="Navegación principal">
        <div class="brand">
          <img src="assets/kero-logo.png" alt="KeroLauncher">
          <div><div class="word">Kero<b>Launcher</b></div><div class="sub">Next · by TecniStudio</div></div>
        </div>
        <nav class="nav">
          ${item("play", "jugar.html", "play", "var(--col-play)")}
          ${item("addons", "complementos.html", "mods", "var(--col-mods)")}
          ${item("modpacks", "modpacks.html", "pack", "var(--col-modpacks)")}
          ${item("client", "#", "bolt", "var(--col-client)")}
          <div class="soon" aria-disabled="true"><span class="ico">${ICONS.friends}</span>
            <span class="lbl" data-t="nav.friends"></span><span class="tag-soon" data-t="soon"></span></div>
          <hr>
          ${item("settings", "ajustes-launcher.html", "settings", "var(--col-settings)")}
        </nav>
        <div class="account">
          <img src="assets/steve.png" alt="">
          <div class="who"><div>Ñandú_07</div><div data-t="acc.type.offline"></div></div>
          <a class="btn small" href="ajustes-cuenta.html" data-t="acc.change"></a>
        </div>
        <div class="links" aria-hidden="true"><span>Discord</span><span>GitHub</span></div>
      </aside>`;
  }

  function bar(title) {
    return `
      <div class="proposal-bar" role="note">
        <strong>PROPUESTA VISUAL · NO ES LA APP</strong>
        <span>${title} · datos ficticios · sin red, cuentas ni escritura</span>
        <a href="index.html">Índice</a>
        <span class="spacer"></span>
        <label>Idioma <select id="mk-lang"><option value="es">Español</option><option value="en">English</option><option value="pt">Português (BR)</option></select></label>
        <label>Ventana <select id="mk-size"><option value="big">1180 × 760</option><option value="small">900 × 600 (mínima)</option></select></label>
        <button id="mk-notes" aria-pressed="false">Notas: qué existe hoy</button>
        <button id="mk-focus" aria-pressed="false">Foco de teclado</button>
      </div>`;
  }

  function applyLang(lang) {
    const dict = Object.assign({}, T.es, T[lang] || {});
    document.documentElement.lang = lang === "pt" ? "pt-BR" : lang === "en" ? "en" : "es";
    document.querySelectorAll("[data-t]").forEach((el) => {
      const v = dict[el.dataset.t];
      if (v !== undefined) el.textContent = v;
    });
    document.querySelectorAll("[data-tt]").forEach((el) => {
      const v = dict[el.dataset.tt];
      if (v !== undefined) el.title = v;
    });
  }

  window.kero = function (opts) {
    const params = new URLSearchParams(location.search);
    document.body.insertAdjacentHTML("afterbegin", bar(opts.title));
    const win = document.querySelector(".window");
    win.insertAdjacentHTML("afterbegin", sidebar(opts.active) + '<div class="titlebar" aria-hidden="true"><span>—</span><span>☐</span><span>✕</span></div>');

    const lang = params.get("lang") || "es";
    const size = params.get("size") || "big";
    const notes = params.get("notes") === "1";
    const focus = params.get("focus") === "1";

    const sel = document.getElementById("mk-lang");
    sel.value = lang; applyLang(lang);
    sel.onchange = () => applyLang(sel.value);

    const sz = document.getElementById("mk-size");
    sz.value = size; win.classList.toggle("small", size === "small");
    sz.onchange = () => win.classList.toggle("small", sz.value === "small");

    const toggle = (id, cls, on) => {
      const b = document.getElementById(id);
      const set = (v) => { document.body.classList.toggle(cls, v); b.setAttribute("aria-pressed", String(v)); };
      set(on); b.onclick = () => set(b.getAttribute("aria-pressed") !== "true");
    };
    toggle("mk-notes", "show-notes", notes);
    toggle("mk-focus", "show-focus", focus);

    // Interacciones de la maqueta (solo visuales).
    document.querySelectorAll("[data-show]").forEach((b) => {
      b.addEventListener("click", (e) => {
        e.preventDefault();
        const group = b.dataset.group;
        document.querySelectorAll(`[data-panel-group="${group}"]`).forEach((p) => { p.hidden = p.dataset.panel !== b.dataset.show; });
        document.querySelectorAll(`[data-group="${group}"]`).forEach((x) => x.classList.toggle("on", x.dataset.show === b.dataset.show));
      });
    });
    const step = params.get("step");
    if (step) document.querySelector(`[data-show="${step}"]`)?.click();
    const state = params.get("state");
    if (state) document.querySelector(`[data-show="${state}"]`)?.click();
  };
})();
