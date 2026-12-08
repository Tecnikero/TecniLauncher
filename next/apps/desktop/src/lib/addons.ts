// Búsqueda de Complementos como el WPF: se busca en Modrinth y CurseForge a la vez y el mismo
// mod (mismo nombre, sin contar mayúsculas, espacios ni signos) sale en una sola tarjeta con el
// logo de cada sitio. Se instala desde la fuente preferida (Ajustes) si está en las dos.

import type { AddonHit, AddonSource } from "./types.ts";

export interface MergedHit {
  key: string;
  title: string;
  description: string;
  author: string;
  iconUrl: string | null;
  downloads: number;
  /** projectId en Modrinth, si está allí. */
  modrinth: string | null;
  /** projectId en CurseForge, si está allí. */
  curseforge: string | null;
}

/** `ClaveMod` del WPF: solo letras y números, en minúsculas. */
export function modKey(title: string): string {
  return Array.from(title.toLowerCase())
    .filter((c) => /[\p{L}\p{N}]/u.test(c))
    .join("");
}

/** Añade una página de cada fuente a la lista, sin repetir mods ya mostrados. */
export function mergeHits(list: MergedHit[], mr: AddonHit[], cf: AddonHit[]): MergedHit[] {
  const out = [...list];
  const fresh: MergedHit[] = [];
  const byKey = (k: string) => fresh.find((x) => x.key === k) ?? out.find((x) => x.key === k);
  for (const h of mr) {
    if (!h.projectId || out.some((x) => x.modrinth === h.projectId) || fresh.some((x) => x.modrinth === h.projectId)) continue;
    fresh.push({ ...pick(h), key: modKey(h.title), modrinth: h.projectId, curseforge: null });
  }
  for (const h of cf) {
    if (!h.projectId || out.some((x) => x.curseforge === h.projectId) || fresh.some((x) => x.curseforge === h.projectId)) continue;
    const same = byKey(modKey(h.title));
    if (same && !same.curseforge) {
      same.curseforge = h.projectId;
      same.downloads = Math.max(same.downloads, h.downloads);
      same.iconUrl ??= h.iconUrl;
      continue;
    }
    fresh.push({ ...pick(h), key: modKey(h.title), modrinth: null, curseforge: h.projectId });
  }
  fresh.sort((a, b) => b.downloads - a.downloads);
  return [...out, ...fresh];
}

function pick(h: AddonHit) {
  return {
    title: h.title,
    description: h.description,
    author: h.author,
    iconUrl: h.iconUrl,
    downloads: h.downloads,
  };
}

/** Fuente desde la que se instala: la preferida si el mod está allí; si no, la otra. */
export function installFrom(h: MergedHit, preferred: AddonSource): { source: AddonSource; projectId: string } {
  if (h.curseforge && (preferred === "curseforge" || !h.modrinth)) {
    return { source: "curseforge", projectId: h.curseforge };
  }
  return { source: "modrinth", projectId: h.modrinth ?? "" };
}

/** Mods hechos por TecniStudio (pestaña «TecniStudio» de Complementos). */
export const TECNISTUDIO_MODS: { title: string; curseforge: string }[] = [
  { title: "SenseLock", curseforge: "1850273" },
];

/** Categorías de Modrinth del filtro (las del WPF; ver `Kind::categories` en el núcleo). */
export const CATEGORIES: Record<"mod" | "resourcepack" | "shader", string[]> = {
  mod: ["adventure", "cursed", "decoration", "economy", "equipment", "food", "game-mechanics", "library", "magic", "management", "minigame", "mobs", "optimization", "social", "storage", "technology", "transportation", "utility", "worldgen"],
  resourcepack: ["vanilla-like", "realistic", "simplistic", "themed", "cursed", "decoration", "combat", "tweaks", "utility", "16x", "32x", "64x", "128x", "256x", "512x+"],
  shader: ["vanilla-like", "realistic", "semi-realistic", "cartoon", "fantasy", "cursed", "atmosphere", "bloom", "colored-lighting", "foliage", "path-tracing", "pbr", "reflections", "shadows"],
};
