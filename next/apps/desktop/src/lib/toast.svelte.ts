// Alertas cortas del launcher (abajo a la derecha): «Guardado», «Perfil creado», errores…
// Se van solas; los errores duran más.

export type ToastKind = "ok" | "info" | "error";
export interface Toast {
  id: number;
  kind: ToastKind;
  text: string;
}

export const toasts = $state({ list: [] as Toast[] });
let next = 1;

export function closeToast(id: number) {
  toasts.list = toasts.list.filter((x) => x.id !== id);
}

function push(kind: ToastKind, text: string) {
  const clean = text.trim();
  if (!clean) return;
  // El mismo texto seguido no se repite: se renueva.
  toasts.list = toasts.list.filter((x) => x.text !== clean);
  const id = next++;
  toasts.list = [...toasts.list, { id, kind, text: clean }].slice(-4);
  setTimeout(() => closeToast(id), kind === "error" ? 8000 : 3500);
}

export const toast = {
  ok: (text: string) => push("ok", text),
  info: (text: string) => push("info", text),
  error: (text: string) => push("error", text),
};
