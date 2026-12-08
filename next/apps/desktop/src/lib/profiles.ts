import { t } from "./i18n.ts";
// Ayudas de presentación de perfiles para Jugar. Sin efectos: solo transforman datos.
import type { LibraryProfile, LibraryView } from "./types";

/**
 * Perfil que se selecciona tras leer la carpeta.
 * - Si se pide conservar uno (recarga) y sigue existiendo, ese.
 * - Si no, el último jugado (si el núcleo lo conoce y existe).
 * - Si no, el primero de la lista.
 */
export function initialSelection(view: LibraryView, keep: string | null): string | null {
  const ids = new Set(view.profiles.map((p) => p.id));
  if (keep && ids.has(keep)) return keep;
  if (view.lastPlayedId && ids.has(view.lastPlayedId)) return view.lastPlayedId;
  return view.profiles[0]?.id ?? null;
}

/** Minúsculas y sin acentos, para buscar «nandu» y encontrar «Ñandú». */
function fold(s: string): string {
  return s
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLocaleLowerCase();
}

/** Coincide por nombre, versión de Minecraft o loader. Una búsqueda vacía coincide con todo. */
export function matchesQuery(p: LibraryProfile, query: string): boolean {
  const q = fold(query.trim());
  if (!q) return true;
  return [p.name, p.minecraftVersion, p.loader].some((field) => fold(field).includes(q));
}

export function formatPlayed(seconds: number): string {
  if (seconds <= 0) return t("Sin registrar");
  if (seconds < 60) return t("Menos de 1 min");
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  if (h === 0) return `${m} min`;
  return m === 0 ? `${h} h` : `${h} h ${m} min`;
}

export function formatMemory(mb: number | null): string {
  if (mb === null) return t("Por defecto");
  if (mb % 1024 === 0) return `${mb / 1024} GB`;
  return `${mb} MB`;
}

/** Clase de color del loader (colores del WPF). */
export function loaderClass(loader: string): string {
  switch (loader) {
    case "Fabric":
      return "l-fabric";
    case "Forge":
      return "l-forge";
    case "NeoForge":
      return "l-neoforge";
    case "Quilt":
      return "l-quilt";
    case "Vanilla":
      return "l-vanilla";
    default:
      return "neutral";
  }
}
