// La app no es una página web: sin el menú del navegador (actualizar, guardar, imprimir) ni sus
// atajos. En los campos de texto se deja el menú, para copiar y pegar.

const TEXT = 'input:not([type="checkbox"]):not([type="radio"]):not([type="range"]), textarea, [contenteditable="true"]';

/** Atajos que recargan, guardan, imprimen, muestran el código o cambian de página. */
export function isBrowserShortcut(e: Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "altKey">): boolean {
  const key = e.key.toLowerCase();
  if (key === "f5" || key === "browserback" || key === "browserforward" || key === "browserrefresh") return true;
  if (e.altKey && (key === "arrowleft" || key === "arrowright")) return true;
  return (e.ctrlKey || e.metaKey) && !e.altKey && ["r", "s", "p", "u"].includes(key);
}

export function disableBrowserMenu(w: Window) {
  w.addEventListener("contextmenu", (e) => {
    if (!(e.target as Element | null)?.closest?.(TEXT)) e.preventDefault();
  });
  w.addEventListener("keydown", (e) => {
    if (isBrowserShortcut(e)) e.preventDefault();
  }, { capture: true });
}
