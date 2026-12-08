<script lang="ts">
  import { t } from "../lib/i18n";
  // Ajustes › Cuenta: iniciar o cerrar sesión con Microsoft (solo Windows por ahora) y
  // TecniStudio, y elegir con qué se juega. La contraseña va directa a Rust → TecniStudio; no se
  // guarda en ningún sitio. Los tokens se quedan en Rust (almacén de credenciales del sistema).
  import {
    accounts,
    loadAccounts,
    cancelMicrosoft,
    loginMicrosoft,
    loginTecnistudio,
    logout,
    useAccount,
  } from "../lib/accounts.svelte";
  import type { ActiveAccount } from "../lib/types";

  let email = $state("");
  let password = $state("");

  $effect(() => {
    if (!accounts.view) void loadAccounts();
  });

  const v = $derived(accounts.view);

  async function submitTecni(e: SubmitEvent) {
    e.preventDefault();
    await loginTecnistudio(email, password);
    if (!accounts.error) password = "";
  }

  function choose(a: ActiveAccount) {
    void useAccount(a);
  }
</script>

{#if v}
  <section class="group">
    <h2 class="label">{t("Jugar con")}</h2>
    <div class="card choose" role="radiogroup" aria-label={t("Cuenta para jugar")}>
      <label>
        <input type="radio" name="acc" checked={v.active === "offline"} onchange={() => choose("offline")} />
        {t("Modo offline")}
      </label>
      {#if v.microsoft}
        <label>
          <input type="radio" name="acc" checked={v.active === "microsoft"} onchange={() => choose("microsoft")} />
          Microsoft · {v.microsoft.name}
        </label>
      {/if}
      {#if v.tecnistudio}
        <label>
          <input
            type="radio"
            name="acc"
            checked={v.active === "tecnistudio"}
            onchange={() => choose("tecnistudio")}
          />
          TecniStudio · {v.tecnistudio.name}
        </label>
      {/if}
    </div>
  </section>

  <section class="group">
    <h2 class="label">{t("Microsoft")}</h2>
    <div class="card acc">
      {#if !v.microsoftAvailable}
        <p class="d">{t("La cuenta Microsoft solo se puede usar en Windows por ahora.")}</p>
      {:else if v.microsoft}
        <div class="row">
          <div><b>{v.microsoft.name}</b><div class="d">{t("Cuenta premium de Minecraft")}</div></div>
          <button onclick={() => logout("microsoft")} disabled={accounts.busy !== null}>{t("Cerrar sesión")}</button>
        </div>
      {:else if accounts.device}
        <div class="device">
          <p class="d">
            {t("Se abrió")} <b>{accounts.device.verificationUri}</b> {t("en tu navegador. Escribe este código e inicia sesión con tu cuenta de Microsoft:")}
          </p>
          <div class="code" aria-label={t("Código")}>{accounts.device.userCode}</div>
          <p class="d">{t("Esperando a que termines en el navegador…")}</p>
          <button onclick={cancelMicrosoft}>{t("Cancelar")}</button>
        </div>
      {:else}
        <div class="row">
          <div class="d">{t("Inicia sesión con la cuenta de Microsoft que tiene Minecraft: Java Edition. Se abrirá tu navegador.")}</div>
          <button class="primary" onclick={loginMicrosoft} disabled={accounts.busy !== null}>
            {accounts.busy === "microsoft" ? t("Pidiendo código…") : t("Iniciar sesión con Microsoft")}
          </button>
        </div>
      {/if}
    </div>
  </section>

  <section class="group">
    <h2 class="label">{t("TecniStudio")}</h2>
    <div class="card acc">
      {#if !v.tecnistudioAvailable}
        <p class="d">{t("Esta compilación de Next no incluye la conexión con TecniStudio.")}</p>
      {:else if v.tecnistudio}
        <div class="row">
          <div><b>{v.tecnistudio.name}</b><div class="d">{t("Cuenta de TecniStudio")}</div></div>
          <button onclick={() => logout("tecnistudio")} disabled={accounts.busy !== null}>{t("Cerrar sesión")}</button>
        </div>
      {:else}
        <form class="tecni" onsubmit={submitTecni}>
          <label for="ts-email">{t("Correo")}</label>
          <input id="ts-email" type="email" autocomplete="username" bind:value={email} required />
          <label for="ts-pass">{t("Contraseña")}</label>
          <input id="ts-pass" type="password" autocomplete="current-password" bind:value={password} required />
          <button class="primary" type="submit" disabled={accounts.busy !== null}>
            {accounts.busy === "tecnistudio" ? t("Entrando…") : t("Iniciar sesión")}
          </button>
        </form>
      {/if}
    </div>
  </section>

  {#if accounts.error}
    <p class="err" role="alert">{accounts.error}</p>
  {/if}
{:else if accounts.error}
  <p class="err" role="alert">{accounts.error}</p>
{/if}

<style>
  .group {
    margin-bottom: 18px;
  }
  .card {
    padding: 14px 16px;
  }
  .choose {
    display: flex;
    flex-wrap: wrap;
    gap: 18px;
  }
  .choose label {
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .d {
    color: var(--text-dim);
    font-size: 13px;
    margin: 0;
  }
  .tecni {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 8px 12px;
    align-items: center;
    max-width: 420px;
  }
  .tecni button {
    grid-column: 2;
    justify-self: start;
  }
  .device {
    display: grid;
    gap: 10px;
    justify-items: start;
  }
  .code {
    font-family: var(--mono, monospace);
    font-size: 26px;
    font-weight: 700;
    letter-spacing: 4px;
    user-select: all;
  }
  .err {
    color: var(--danger, #e5534b);
  }
</style>
