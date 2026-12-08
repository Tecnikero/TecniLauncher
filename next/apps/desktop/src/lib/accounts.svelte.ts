import { t } from "./i18n.ts";
// Estado compartido de las cuentas (Ajustes › Cuenta, barra de Jugar y barra lateral).
// Los tokens nunca llegan aquí: Rust solo devuelve nombres y con qué cuenta se juega.
import {
  accountMicrosoftCancel,
  accountMicrosoftStart,
  accountMicrosoftWait,
  accountLoginTecnistudio,
  accountLogout,
  accountStatus,
  accountUse,
} from "./api";
import type { AccountKind, AccountsView, ActiveAccount, DeviceCode } from "./types";

export const accounts = $state<{
  view: AccountsView | null;
  busy: AccountKind | null;
  error: string | null;
  /** Código de Microsoft mientras se espera al navegador. */
  device: DeviceCode | null;
}>({
  view: null,
  busy: null,
  error: null,
  device: null,
});

function message(e: unknown): string {
  return (e as { message?: string })?.message ?? String(e);
}

async function run(kind: AccountKind | null, action: () => Promise<AccountsView>) {
  accounts.busy = kind;
  accounts.error = null;
  try {
    accounts.view = await action();
  } catch (e) {
    accounts.error = message(e);
  } finally {
    accounts.busy = null;
  }
}

export const loadAccounts = () => run(null, accountStatus);
export const useAccount = (active: ActiveAccount) => run(null, () => accountUse(active));
export const logout = (kind: AccountKind) => run(kind, () => accountLogout(kind));
/** Pide el código, abre el navegador y espera a que el usuario termine. */
export const loginMicrosoft = () =>
  run("microsoft", async () => {
    try {
      accounts.device = await accountMicrosoftStart();
      return await accountMicrosoftWait();
    } finally {
      accounts.device = null;
    }
  });
export const cancelMicrosoft = () => void accountMicrosoftCancel().catch(() => {});
export const loginTecnistudio = (email: string, password: string) =>
  run("tecnistudio", () => accountLoginTecnistudio(email, password));

/** Nombre y tipo con el que se juega ahora, o `null` si es offline. */
export function activeAccount(v: AccountsView | null): { name: string; label: string } | null {
  if (!v) return null;
  if (v.active === "microsoft" && v.microsoft) return { name: v.microsoft.name, label: t("Cuenta Microsoft") };
  if (v.active === "tecnistudio" && v.tecnistudio)
    return { name: v.tecnistudio.name, label: t("Cuenta TecniStudio") };
  return null;
}
