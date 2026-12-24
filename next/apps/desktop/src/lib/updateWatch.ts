/** Comprueba al abrir y cada 30 minutos. Los fallos se reintentan sin solapar peticiones. */
export function watchUpdates<T>(check: () => Promise<T | null>, found: (update: T) => void) {
  let stopped = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let retry = 30_000;

  async function poll() {
    let delay = 30 * 60_000;
    try {
      const update = await check();
      if (stopped) return;
      if (update !== null) {
        // Conserva la actualización pendiente y no vuelve a abrir el aviso tras «Más tarde».
        stopped = true;
        found(update);
        return;
      }
      retry = 30_000;
    } catch {
      delay = retry;
      retry = Math.min(retry * 2, 5 * 60_000);
    }
    if (!stopped) timer = setTimeout(() => void poll(), delay);
  }

  void poll();
  return () => {
    stopped = true;
    if (timer !== undefined) clearTimeout(timer);
  };
}
