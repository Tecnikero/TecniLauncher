// Cómo va la conexión de un mundo con amigos (sin Tauri: se prueba con node).
// Ver docs/architecture/kero-next-mundos-p2p.md, §6d.

/** Texto (clave en español) para la ruta que da Rust: direct | relay | unknown. */
export function pathLabel(path: string): string {
  if (path === "direct") return "Conexión directa";
  if (path === "relay") return "Por el servidor de respaldo (puede ir más lento)";
  return "Buscando la mejor ruta…";
}

/** Ping para mostrar (`85 ms`), o vacío si no se sabe. */
export function pingText(rttMs: number | null | undefined): string {
  if (typeof rttMs !== "number" || !Number.isFinite(rttMs) || rttMs <= 0) return "";
  return `${Math.round(rttMs)} ms`;
}
