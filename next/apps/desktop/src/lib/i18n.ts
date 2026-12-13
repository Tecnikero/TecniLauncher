// Idioma de la interfaz (`IdiomaActual` de Data/config.json, como el WPF: es-ES, en-US, pt-BR).
// Al cambiar de idioma, App vuelve a dibujar toda la interfaz (`{#key}`), así que `t()` es una
// función normal (sin runas) y se puede usar también en `lib/` y en las pruebas.
// El texto en español es la clave: `t("Jugar")`. Si falta una traducción, se ve en español.
// Variables: `t("Instalado: {list}.", { list })`.
import core from "./lang/core.ts";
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

// --- Mensajes del núcleo -------------------------------------------------------------------------

const fixedLength = (key: string) => key.replaceAll("{}", "").length;
const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** Plantillas con datos, de más a menos texto fijo: gana la más concreta. */
const templates = Object.entries(core)
  .filter(([key]) => key.includes("{}"))
  .sort(([a], [b]) => fixedLength(b) - fixedLength(a))
  .map(([key, to]) => ({ re: new RegExp(`^${key.split("{}").map(escape).join("([\\s\\S]*?)")}$`), to }));

/**
 * Traduce un mensaje que llega ya escrito de Rust (en español): «No se pudo descargar x.jar: el
 * servidor respondió 404». Los datos que lleva dentro también se traducen si son un mensaje.
 * Lo que no se conoce (textos del sistema, nombres) se deja igual.
 */
export function tCore(text: string): string {
  if (i18n.lang === "es-ES" || !text) return text;
  const at = i18n.lang === "en-US" ? 0 : 1;
  if (Object.hasOwn(core, text)) return core[text][at];
  const ui = t(text);
  if (ui !== text) return ui;
  // «No se pudo crear la carpeta: <error del sistema>».
  for (let i = text.indexOf(": "); i > 0; i = text.indexOf(": ", i + 1)) {
    const what = text.slice(0, i);
    if (Object.hasOwn(core, what)) return `${core[what][at]}: ${tCore(text.slice(i + 2))}`;
  }
  for (const { re, to } of templates) {
    const m = re.exec(text);
    if (!m) continue;
    let n = 0;
    return to[at].replace(/\{\}/g, () => tCore(m[++n]));
  }
  // «<nombre> (<mensaje>)» y «<nombre o ruta>: <mensaje>».
  const paren = /^(.+?) \(([\s\S]+)\)$/.exec(text);
  if (paren) {
    const said = tCore(paren[2]);
    if (said !== paren[2]) return `${paren[1]} (${said})`;
  }
  const colon = text.indexOf(": ");
  if (colon > 0) {
    const rest = text.slice(colon + 2);
    const said = tCore(rest);
    if (said !== rest) return `${text.slice(0, colon)}: ${said}`;
  }
  return text;
}
