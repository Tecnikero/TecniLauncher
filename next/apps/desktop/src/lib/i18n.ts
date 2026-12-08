// Idioma de la interfaz (`IdiomaActual` de Data/config.json, como el WPF: es-ES, en-US, pt-BR).
// Al cambiar de idioma, App vuelve a dibujar toda la interfaz (`{#key}`), así que `t()` es una
// función normal (sin runas) y se puede usar también en `lib/` y en las pruebas.
// Al cambiar de idioma, App vuelve a dibujar toda la interfaz (`{#key}`), así que `t()` es una
// función normal (sin runas) y se puede usar también en `lib/` y en las pruebas.
// El texto en español es la clave: `t("Jugar")`. Si falta una traducción, se ve en español.
// Variables: `t("Instalado: {list}.", { list })`.
import en from "./lang/en.ts";
import pt from "./lang/pt.ts";

export type Lang = "es-ES" | "en-US" | "pt-BR";

export const LANGS: { id: Lang; label: string }[] = [
  { id: "es-ES", label: "Español" },
  { id: "en-US", label: "English" },
  { id: "pt-BR", label: "Português (Brasil)" },
];

const DICTS: Record<Lang, Record<string, string> | null> = { "es-ES": null, "en-US": en, "pt-BR": pt };

export const i18n: { lang: Lang } = { lang: "es-ES" };

export function setLang(tag: string) {
  i18n.lang = (LANGS.some((l) => l.id === tag) ? tag : "es-ES") as Lang;
  if (typeof document !== "undefined") document.documentElement.lang = i18n.lang.slice(0, 2);
}

export function t(es: string, vars?: Record<string, string | number>): string {
  const text = DICTS[i18n.lang]?.[es] ?? es;
  if (!vars) return text;
  return text.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m));
}
