<script lang="ts">
  import { toast } from "../lib/toast.svelte";
  // Amigos v1: con la cuenta activa (Microsoft o TecniStudio). Buscar por nombre exacto,
  // solicitudes, lista con en línea / última vez, bloqueo y privacidad. Se refresca cada 60 s
  // mientras la sección está abierta.
  import { onDestroy, untrack } from "svelte";
  import { CHAT_MIN, nextChat, OVERVIEW_EVERY, REFRESH_MIN } from "../lib/pace";
  import { page } from "../lib/page.svelte";
  import { t } from "../lib/i18n";
  import {
    friendsBlock,
    friendsCancel,
    friendsFind,
    friendsOverview,
    friendsRemove,
    friendsRespond,
    friendsSend,
    friendsSettings,
    friendsUnblock,
    chatList,
    chatSend,
    friendsReport,
  } from "../lib/api";
  import { toPlayError } from "../lib/play";
  import { accounts } from "../lib/accounts.svelte";
  import type { ChatMessage, ReportReason, SocialFriend, SocialOverview, SocialUser } from "../lib/types";
  import Icon from "../components/Icon.svelte";
  import WorldShare from "../components/WorldShare.svelte";
  import { canJoinWorld, isInside, parseWorldInvite } from "../lib/invite";
  import { social, markSeen, rememberNames, unreadOf } from "../lib/social.svelte";
  import { worlds, inviteToWorld } from "../lib/worlds.svelte";

  let {
    visible,
    opened,
  }: {
    visible: boolean;
    /** Sube cada vez que se pulsa Amigos en la barra. */
    opened: number;
  } = $props();

  let data = $state<SocialOverview | null>(null);
  let error = $state<string | null>(null);
  let note = $state<string | null>(null);
  let loading = $state(false);
  let tab = $state<"friends" | "requests" | "blocked" | "privacy">("friends");
  let query = $state("");
  let found = $state<SocialUser[] | null>(null);
  let busy = $state<string | null>(null);
  let confirm = $state<string | null>(null);
  let timer: ReturnType<typeof setInterval> | null = null;
  let joinRequest = $state<{ invite: string; name: string } | null>(null);

  // Avisos del launcher: «Unirse» y «Responder» traen aquí la invitación o el chat.
  $effect(() => {
    if (social.join) {
      joinRequest = social.join;
      social.join = null;
      closeChat();
    }
  });
  $effect(() => {
    const id = social.openChat;
    const f = id && data?.friends.find((x) => x.id === id);
    if (f) {
      social.openChat = null;
      openChat(f);
    }
  });
  $effect(() => {
    social.chatOpen = visible ? (chatWith?.id ?? null) : null;
  });

  // Chat: solo texto, solo con amigos. Los mensajes se muestran con {m.body}, que Svelte escapa:
  // nunca se interpreta HTML ni se abre nada.
  // No leídos: los vigila el launcher entero (lib/social.svelte.ts); aquí solo se muestran.
  const count = (id: string) => unreadOf(id);
  const totalUnread = $derived(
    (data?.friends ?? []).reduce((a, f) => a + count(f.id), 0),
  );
  let chatWith = $state<SocialFriend | null>(null);
  let messages = $state<ChatMessage[]>([]);
  let draft = $state("");
  let chatNote = $state<string | null>(null);
  let sending = $state(false);
  let reporting = $state(false);
  let chatTimer: ReturnType<typeof setTimeout> | null = null;
  let chatWait = CHAT_MIN;
  let gotNew = false;

  /** Programa la siguiente lectura del chat; `active` la vuelve a poner rápida. */
  function schedulePull(active: boolean) {
    if (chatTimer) clearTimeout(chatTimer);
    chatWait = nextChat(chatWait, active);
    const id = chatWith?.id;
    chatTimer = setTimeout(async () => {
      gotNew = false;
      await pull();
      if (id && chatWith?.id === id) schedulePull(gotNew);
    }, chatWait);
  }
  let scroller = $state<HTMLDivElement | null>(null);

  async function pull(first = false) {
    const f = chatWith;
    if (!f) return;
    try {
      const after = first ? 0 : (messages.at(-1)?.id ?? 0);
      const got = await chatList(f.id, after);
      if (chatWith?.id !== f.id) return;
      gotNew = got.length > 0;
      if (first) messages = got;
      else if (got.length) messages = [...messages, ...got.filter((m) => !messages.some((x) => x.id === m.id))];
      if (got.length) queueMicrotask(() => scroller && (scroller.scrollTop = scroller.scrollHeight));
      markSeen(f.id);
    } catch (e) {
      chatNote = toPlayError(e).message;
    }
  }

  function openChat(f: SocialFriend) {
    chatWith = f;
    markSeen(f.id);
    messages = [];
    draft = "";
    chatNote = null;
    reporting = false;
    void pull(true);
    // Lleva el chat arriba para que se vea entero, con la caja de escribir.
    setTimeout(() => scroller?.closest(".chat")?.scrollIntoView({ block: "start", behavior: "smooth" }), 50);
    schedulePull(true);
  }

  function closeChat() {
    chatWith = null;
    if (chatTimer) clearTimeout(chatTimer);
    chatTimer = null;
  }

  async function sendMsg(e: Event) {
    e.preventDefault();
    const f = chatWith;
    const text = draft.trim();
    if (!f || !text || sending) return;
    sending = true;
    chatNote = null;
    try {
      const m = await chatSend(f.id, text);
      draft = "";
      if (chatWith?.id === f.id) schedulePull(true);
      if (!messages.some((x) => x.id === m.id)) messages = [...messages, m];
      queueMicrotask(() => scroller && (scroller.scrollTop = scroller.scrollHeight));
    } catch (err) {
      chatNote = toPlayError(err).message;
    } finally {
      sending = false;
    }
  }

  async function report(reason: ReportReason) {
    const f = chatWith;
    if (!f) return;
    try {
      await friendsReport(f.id, reason);
      toast.ok(t("Reporte enviado. Gracias por avisar."));
    } catch (e) {
      chatNote = toPlayError(e).message;
    } finally {
      reporting = false;
    }
  }

  const time = (iso: string) => new Date(iso).toLocaleString([], { dateStyle: "short", timeStyle: "short" });

  const online = $derived(accounts.view?.active === "microsoft" || accounts.view?.active === "tecnistudio");
  const kindLabel = (k: string) => (k === "microsoft" ? "Microsoft" : "TecniStudio");
  // Avatar sin imágenes externas: inicial con un color fijo por nombre.
  const hue = (name: string) => [...name].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7);

  let lastLoad = 0;
  let loadTurn = 0;
  /** Sin `force`, no repite si se acaba de cargar (el servidor admite 10 por minuto). */
  async function load(force = false) {
    if (!online || (!force && data && Date.now() - lastLoad < REFRESH_MIN)) return;
    const turn = ++loadTurn;
    lastLoad = Date.now();
    loading = !data;
    try {
      const got = await friendsOverview();
      // Llegó tarde: hay otra carga más nueva o se cambió de cuenta.
      if (turn !== loadTurn) return;
      data = got;
      rememberNames(got.friends);
      error = null;
      if (chatWith && !data.friends.some((f) => f.id === chatWith?.id)) closeChat();
    } catch (e) {
      if (turn === loadTurn) error = toPlayError(e).message;
    } finally {
      if (turn === loadTurn) loading = false;
    }
  }

  // Pulsar Amigos con un chat abierto también lo pone al día.
  $effect(() => {
    void opened;
    untrack(() => {
      if (!visible || !chatWith) return;
      void pull();
      schedulePull(true);
    });
  });

  /** Cuenta con la que se comparte (o se compartiría) el mundo. */
  const hostAccount = $derived(
    (worlds.host && parseWorldInvite(worlds.host.invite)?.account) || (accounts.view?.active ?? ""),
  );
  async function invite(f: SocialFriend) {
    await inviteToWorld(f);
    if (chatWith?.id === f.id) await pull();
  }

  let lastAccount = "";
  $effect(() => {
    const acc = (accounts.view?.active ?? "") + (accounts.view?.microsoft?.name ?? "") + (accounts.view?.tecnistudio?.name ?? "");
    if (acc !== lastAccount) {
      lastAccount = acc;
      loadTurn++;
      loading = false;
      error = null;
      data = null;
      found = null;
    }
    void opened;
    if (visible && online && page.visible) {
      // Sin `untrack`, `load()` lee y cambia `data` y el efecto se relanzaría sin parar.
      untrack(() => void load());
      timer ??= setInterval(() => void load(), OVERVIEW_EVERY);
    } else {
      if (timer) clearInterval(timer);
      timer = null;
      if (!visible || !online) untrack(closeChat);
    }
  });
  // Con la ventana oculta o minimizada no se lee el chat; al volver, se pone al día.
  $effect(() => {
    const on = visible && page.visible;
    untrack(() => {
      if (!chatWith) return;
      if (on) {
        void pull();
        schedulePull(true);
      } else if (chatTimer) {
        clearTimeout(chatTimer);
        chatTimer = null;
      }
    });
  });
  onDestroy(() => {
    if (timer) clearInterval(timer);
    closeChat();
  });

  async function act(key: string, f: () => Promise<unknown>, ok?: string) {
    busy = key;
    note = null;
    try {
      await f();
      if (ok) toast.ok(ok);
      await load(true);
    } catch (e) {
      toast.error(toPlayError(e).message);
    } finally {
      busy = null;
      confirm = null;
    }
  }

  async function search(e: Event) {
    e.preventDefault();
    const q = query.trim();
    if (!q) return;
    busy = "find";
    note = null;
    try {
      found = await friendsFind(q);
    } catch (err) {
      note = toPlayError(err).message;
    } finally {
      busy = null;
    }
  }

  async function send(u: SocialUser) {
    await act("send" + u.id, async () => {
      const r = await friendsSend(u.id);
      toast.ok(r.result === "friends" ? t("¡Ahora son amigos!") : t("Solicitud enviada."));
      found = null;
      query = "";
    });
  }

  function lastSeen(iso: string | null): string {
    if (!iso) return t("Desconectado");
    const min = (Date.now() - new Date(iso).getTime()) / 60000;
    if (min < 15) return t("Visto hace unos minutos");
    if (min < 60) return t("Visto hace menos de 1 h");
    if (min < 60 * 24) return t("Visto hace {n} h").replace("{n}", String(Math.floor(min / 60)));
    if (min < 60 * 24 * 30) return t("Visto hace {n} días").replace("{n}", String(Math.floor(min / 1440)));
    return t("Visto hace más de un mes");
  }

  const isFriend = (id: string) => data?.friends.some((f) => f.id === id) ?? false;
  const sent = (id: string) => data?.outgoing.some((f) => f.id === id) ?? false;
</script>

{#snippet inviteButton(f: SocialFriend)}
  {#if worlds.lan}
    {#if isInside(worlds.host?.guests ?? [], f.name)}
      <span class="badge success">🌍 {t("En tu mundo")}</span>
    {:else if !canJoinWorld(hostAccount, f.kind)}
      <span class="d" title={t("Solo pueden entrar amigos con cuenta Microsoft.")}>{t("Necesita cuenta Microsoft")}</span>
    {:else}
      <button
        class="invite-btn"
        class:done={worlds.invited[f.id] === "sent"}
        disabled={worlds.invited[f.id] === "sent" || worlds.inviting !== null}
        title={worlds.lan.port ? t("Invitar a tu mundo") : t("Primero abre tu mundo en LAN")}
        onclick={() => void invite(f)}
      >
        {#if worlds.inviting === f.id}{t("Invitando…")}{:else if worlds.invited[f.id] === "sent"}✓ {t("Invitado")}{:else if worlds.invited[f.id]}🌍 {t("Volver a invitar")}{:else}🌍 {t("Invitar al mundo")}{/if}
      </button>
    {/if}
  {/if}
{/snippet}

<div class="page">
  <header class="page-header">
    <div class="page-icon friends"><Icon name="friends" size={20} /></div>
    <div class="page-title">
      <h1>{t("Amigos")}</h1>
      <p class="sub">{t("Agrega amigos con tu cuenta Microsoft o TecniStudio y mira quién está en línea.")}</p>
    </div>
  </header>

  {#if !online}
    <p class="d">{t("Para usar Amigos elige una cuenta Microsoft o TecniStudio arriba a la izquierda.")}</p>
  {:else if loading}
    <p class="d">{t("Cargando…")}</p>
  {:else if error && !data}
    <p class="d">{error}</p>
    <button onclick={() => void load(true)}>{t("Reintentar")}</button>
  {:else if data}
    {#if error}<p class="note" role="status">{t("No se pudo actualizar:")} {error}</p>{/if}
    <div class="card me">
      <span class="av big" style="--h: {hue(data.me.name)}">{data.me.name[0]}</span>
      <div class="who">
        <span class="name">{data.me.name}</span>
        <span class="d">{t("Así te ven tus amigos")}</span>
      </div>
      <span class="badge neutral">{kindLabel(data.me.kind)}</span>
      <span class="sp"></span>
      <span class="badge success">● {t("En línea")}</span>
    </div>

    <form class="find" onsubmit={search}>
      <div class="searchbox">
        <Icon name="search" size={16} />
        <input
          type="search"
          bind:value={query}
          maxlength="16"
          placeholder={t("Nombre exacto de tu amigo")}
          aria-label={t("Nombre exacto de tu amigo")}
        />
      </div>
      <button class="primary go" disabled={busy === "find" || !query.trim()}>
        <Icon name="plus" size={16} />{t("Buscar")}
      </button>
    </form>
    {#if found}
      <div class="list">
        {#each found as u (u.id)}
          <div class="row">
            <span class="av" style="--h: {hue(u.name)}">{u.name[0]}</span><span class="name">{u.name}</span><span class="badge neutral">{kindLabel(u.kind)}</span>
            <span class="sp"></span>
            {#if isFriend(u.id)}
              <span class="d">{t("Ya es tu amigo")}</span>
            {:else if sent(u.id)}
              <span class="d">{t("Solicitud enviada")}</span>
            {:else}
              <button class="primary" disabled={busy !== null} onclick={() => void send(u)}>{t("Agregar")}</button>
            {/if}
          </div>
        {:else}
          <p class="d">{t("No se encontró a nadie con ese nombre.")}</p>
        {/each}
      </div>
    {/if}
    {#if note}<p class="note" role="status">{note}</p>{/if}

    <WorldShare {visible} {opened} bind:joinRequest />

    <div class="utabs" role="tablist">
      <button role="tab" aria-selected={tab === "friends"} onclick={() => (tab = "friends")}>
        {t("Amigos")} ({data.friends.length}){#if totalUnread > 0} <span class="dot">{totalUnread}</span>{/if}
      </button>
      <button role="tab" aria-selected={tab === "requests"} onclick={() => (tab = "requests")}>
        {t("Solicitudes")}{#if data.incoming.length} <span class="dot">{data.incoming.length}</span>{/if}
      </button>
      <button role="tab" aria-selected={tab === "blocked"} onclick={() => (tab = "blocked")}>{t("Bloqueados")}</button>
      <button role="tab" aria-selected={tab === "privacy"} onclick={() => (tab = "privacy")}>{t("Privacidad")}</button>
    </div>

    {#if tab === "friends" && chatWith}
      <div class="chat">
        <div class="chead">
          <button class="ghost" onclick={closeChat}>← {t("Volver")}</button>
                    <span class="av" style="--h: {hue(chatWith.name)}">{chatWith.name[0]}</span><span class="name">{chatWith.name}</span><span class="badge neutral">{kindLabel(chatWith.kind)}</span>
          {@render inviteButton(chatWith)}
          <span class="sp"></span>
          {#if reporting}
            <select aria-label={t("Motivo")} onchange={(e) => void report(e.currentTarget.value as ReportReason)}>
              <option value="" selected disabled>{t("Motivo…")}</option>
              <option value="spam">{t("Spam")}</option>
              <option value="acoso">{t("Acoso")}</option>
              <option value="inapropiado">{t("Contenido inapropiado")}</option>
              <option value="otro">{t("Otro")}</option>
            </select>
            <button class="ghost" onclick={() => (reporting = false)}>{t("Cancelar")}</button>
          {:else}
            <button class="ghost" onclick={() => (reporting = true)}>{t("Reportar")}</button>
            <button class="danger" onclick={() => { const id = chatWith!.id; closeChat(); void act("bl" + id, () => friendsBlock(id)); }}>{t("Bloquear")}</button>
          {/if}
        </div>
        <div class="msgs" bind:this={scroller}>
          {#each messages as m (m.id)}
            <div class="msg" class:mine={m.mine}>
              {#if parseWorldInvite(m.body)}
                {@const w = parseWorldInvite(m.body)!}
                <div class="bubble invite">
                  <b>🌍 {m.mine ? t("Invitaste a tu mundo") : t("Te invita a su mundo")}</b>
                  <span>Minecraft {w.version} · {w.loader}</span>
                  {#if !m.mine}
                    <button class="primary" onclick={() => { joinRequest = { invite: m.body, name: chatWith?.name ?? "" }; closeChat(); }}>{t("Unirse")}</button>
                  {/if}
                </div>
              {:else}
                <div class="bubble">{m.body}</div>
              {/if}
              <div class="at">{time(m.at)}</div>
            </div>
          {:else}
            <p class="d empty">{t("Aún no hay mensajes. Los mensajes se borran a los 30 días.")}</p>
          {/each}
        </div>
        {#if chatNote}<p class="note" role="status">{chatNote}</p>{/if}
        <form class="find" onsubmit={sendMsg}>
          <input type="text" bind:value={draft} maxlength="500" placeholder={t("Escribe un mensaje")} aria-label={t("Escribe un mensaje")} />
          <button class="primary" disabled={sending || !draft.trim()}>{t("Enviar")}</button>
        </form>
      </div>
    {:else if tab === "friends"}
      <div class="list">
        {#each data.friends as f (f.id)}
          <div class="row">
                        <span class="av" style="--h: {hue(f.name)}">{f.name[0]}</span><span class="name">{f.name}</span><span class="badge neutral">{kindLabel(f.kind)}</span>
            {#if f.online}<span class="badge success">{t("En línea")}</span>{:else}<span class="d">{lastSeen(f.lastSeen)}</span>{/if}
            {@render inviteButton(f)}
            <span class="sp"></span>
            {#if confirm === "rm" + f.id}
              <button class="danger" disabled={busy !== null} onclick={() => void act("rm" + f.id, () => friendsRemove(f.id))}>{t("Sí, eliminar")}</button>
              <button class="danger" disabled={busy !== null} onclick={() => void act("bl" + f.id, () => friendsBlock(f.id))}>{t("Bloquear")}</button>
              <button class="ghost" onclick={() => (confirm = null)}>{t("Cancelar")}</button>
            {:else}
              <button class="primary" onclick={() => openChat(f)}>
                {t("Chat")}{#if count(f.id)} <span class="dot">{count(f.id)}</span>{/if}
              </button>
              <button class="ghost" onclick={() => (confirm = "rm" + f.id)}>{t("Eliminar")}</button>
            {/if}
          </div>
        {:else}
          <p class="d empty">{t("Aún no tienes amigos. Busca a alguien por su nombre.")}</p>
        {/each}
      </div>
    {:else if tab === "requests"}
      <h2 class="section-label" style="--c: #22c55e">{t("Recibidas")}</h2>
      <div class="list">
        {#each data.incoming as r (r.requestId)}
          <div class="row">
            <span class="av" style="--h: {hue(r.name)}">{r.name[0]}</span><span class="name">{r.name}</span><span class="badge neutral">{kindLabel(r.kind)}</span>
            <span class="sp"></span>
            <button class="primary" disabled={busy !== null} onclick={() => void act("ac" + r.requestId, () => friendsRespond(r.requestId, true))}>{t("Aceptar")}</button>
            <button class="ghost" disabled={busy !== null} onclick={() => void act("de" + r.requestId, () => friendsRespond(r.requestId, false))}>{t("Rechazar")}</button>
            <button class="ghost" disabled={busy !== null} onclick={() => void act("bl" + r.id, () => friendsBlock(r.id))}>{t("Bloquear")}</button>
          </div>
        {:else}
          <p class="d">{t("No tienes solicitudes.")}</p>
        {/each}
      </div>
      <h2 class="section-label" style="--c: #5b8cff">{t("Enviadas")}</h2>
      <div class="list">
        {#each data.outgoing as r (r.requestId)}
          <div class="row">
            <span class="av" style="--h: {hue(r.name)}">{r.name[0]}</span><span class="name">{r.name}</span><span class="badge neutral">{kindLabel(r.kind)}</span>
            <span class="sp"></span>
            <button class="ghost" disabled={busy !== null} onclick={() => void act("ca" + r.requestId, () => friendsCancel(r.requestId))}>{t("Cancelar")}</button>
          </div>
        {:else}
          <p class="d">{t("No enviaste solicitudes.")}</p>
        {/each}
      </div>
    {:else if tab === "blocked"}
      <div class="list">
        {#each data.blocked as b (b.id)}
          <div class="row">
            <span class="av" style="--h: {hue(b.name)}">{b.name[0]}</span><span class="name">{b.name}</span><span class="badge neutral">{kindLabel(b.kind)}</span>
            <span class="sp"></span>
            <button class="ghost" disabled={busy !== null} onclick={() => void act("ub" + b.id, () => friendsUnblock(b.id))}>{t("Desbloquear")}</button>
          </div>
        {:else}
          <p class="d">{t("No bloqueaste a nadie.")}</p>
        {/each}
      </div>
    {:else}
      <div class="card privacy">
        <label>
          <span class="field-label">{t("Quién puede enviarme solicitudes")}</span>
          <select value={data.me.allowRequests} onchange={(e) => void act("pv", () => friendsSettings({ allowRequests: e.currentTarget.value as "everyone" | "nobody" }))}>
            <option value="everyone">{t("Todos")}</option>
            <option value="nobody">{t("Nadie")}</option>
          </select>
        </label>
        <label>
          <span class="field-label">{t("Mostrar si estoy en línea")}</span>
          <select value={data.me.presenceVisible} onchange={(e) => void act("pv", () => friendsSettings({ presenceVisible: e.currentTarget.value as "friends" | "nobody" }))}>
            <option value="friends">{t("Amigos")}</option>
            <option value="nobody">{t("Nadie")}</option>
          </select>
        </label>
        <label>
          <span class="field-label">{t("Mostrar mi última conexión")}</span>
          <select value={data.me.lastSeenVisible} onchange={(e) => void act("pv", () => friendsSettings({ lastSeenVisible: e.currentTarget.value as "friends" | "nobody" }))}>
            <option value="friends">{t("Amigos")}</option>
            <option value="nobody">{t("Nadie")}</option>
          </select>
        </label>
      </div>
    {/if}
  {/if}
</div>

<style>
  .page {
    max-width: 900px;
  }
  .d {
    color: var(--text-dim);
    font-size: 13px;
    margin: 0;
  }
  .empty {
    text-align: center;
    padding: 30px 0;
  }
  .me {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 14px;
  }
  .who {
    display: flex;
    flex-direction: column;
  }
  .find {
    display: flex;
    gap: 10px;
    align-items: center;
    margin-bottom: 10px;
  }
  .go {
    min-height: 44px;
    min-width: 130px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
  }
  .note {
    font-size: 13px;
    color: var(--col-play);
  }
  .utabs {
    margin: 16px 0 12px;
  }
  .dot {
    background: var(--col-client);
    color: #fff;
    border-radius: 10px;
    padding: 0 6px;
    font-size: 11px;
    margin-left: 4px;
  }
  .section-label {
    margin: 16px 0 8px;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 14px;
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    transition: border-color 0.15s;
  }
  .row:hover {
    border-color: color-mix(in srgb, #22c55e 40%, var(--border));
  }
  .av {
    width: 32px;
    height: 32px;
    flex: none;
    display: grid;
    place-items: center;
    border-radius: 8px;
    font-weight: 700;
    text-transform: uppercase;
    color: hsl(var(--h) 80% 75%);
    background: hsl(var(--h) 45% 22%);
  }
  .av.big {
    width: 42px;
    height: 42px;
    font-size: 18px;
  }
  .name {
    font-weight: 600;
  }
  .sp {
    flex: 1;
  }
  .privacy {
    display: flex;
    flex-direction: column;
    gap: 14px;
    max-width: 420px;
  }
  .privacy label {
    display: flex;
    flex-direction: column;
  }
  .chat {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .chead {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .msgs {
    /* Cabecera + mensajes + caja de texto caben en la ventana. */
    height: clamp(220px, calc(100vh - 300px), 560px);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px;
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .msg {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    max-width: 75%;
  }
  .msg.mine {
    align-self: flex-end;
    align-items: flex-end;
  }
  .bubble {
    padding: 8px 12px;
    border-radius: 12px 12px 12px 4px;
    background: var(--bg-card-alt);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }
  .mine .bubble {
    border-radius: 12px 12px 4px 12px;
    background: var(--col-play);
    color: #fff;
  }
  .at {
    font-size: 10px;
    color: var(--text-dim);
    margin-top: 2px;
  }
  .chat .find input {
    min-height: 44px;
    flex: 1;
  }
  .invite-btn {
    padding: 4px 12px;
    min-height: 0;
    height: 30px;
    border-radius: 15px;
    font-size: 12px;
    font-weight: 600;
    color: #22c55e;
    background: color-mix(in srgb, #22c55e 14%, transparent);
    border: 1px solid color-mix(in srgb, #22c55e 40%, transparent);
  }
  .invite-btn:hover:not(:disabled) {
    background: color-mix(in srgb, #22c55e 24%, transparent);
  }
  .invite-btn.done {
    opacity: 0.7;
  }
  .bubble.invite {
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: flex-start;
  }
</style>
