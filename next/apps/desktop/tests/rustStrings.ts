// Textos en español que el núcleo (Rust) puede mostrar al usuario, sacados del código fuente.
// Lo usa errors.test.ts para comprobar que todos tienen traducción.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const next = fileURLToPath(new URL("../../../", import.meta.url));

/** No llegan a la interfaz: herramientas, importador antiguo (avisos), Discord y pruebas.
 *  `close.rs` lleva sus tres idiomas dentro. */
const SKIP_FILES =
  /(tests|testing|report)\.rs$|src-tauri[\\/]src[\\/]close\.rs$|[\\/]bin[\\/]|kero-discord|kero-legacy[\\/]src[\\/](config|lib|profiles|read)\.rs$/;
const SKIP = new Set([
  "error al iniciar KeroLauncher Next",
  "fallo de prueba en {}",
  "validate exige versión al crear",
  // Título del selector de carpetas: sale antes de saber el idioma.
  "Elige la carpeta .TecniLauncher",
  // Comparación interna, no es un mensaje.
  "respondió 4",
  // Final de otro mensaje: la plantilla completa está en EXTRA.
  ". Copia más reciente: {}",
  // Presencia de Discord.
  "Versión {}",
  "En el Menú Principal",
]);

/** Textos entre comillas, sin comentarios, caracteres (`'"'`) ni textos crudos (`r"…"`). */
export function literals(src: string): string[] {
  const out: string[] = [];
  const token =
    /\/\/[^\n]*|\/\*[\s\S]*?\*\/|r(#*)"[\s\S]*?"\1|'(?:\\(?:u\{[^}]*\}|x..|.)|[^\\'\n])'|"((?:[^"\\]|\\[\s\S])*)"/g;
  for (const m of src.matchAll(token)) {
    if (m[2] === undefined) continue;
    out.push(
      m[2]
        .replace(/\\\r?\n\s*/g, "")
        .replace(/\\(["\\])/g, "$1")
        .replace(/\\n/g, "\n")
        .replace(/\{[^{}]*\}/g, "{}"),
    );
  }
  return out;
}

const SPANISH = /[áéíóúñ¿¡«]|\b(el|la|los|las|no|se|de|un|una|en|para|con|tu|por|al|del|sin|es)\b/i;

function sources(): string[] {
  const dirs = [join(next, "apps/desktop/src-tauri/src")];
  for (const c of readdirSync(join(next, "crates"))) dirs.push(join(next, "crates", c, "src"));
  return dirs.flatMap((d) =>
    readdirSync(d, { recursive: true, encoding: "utf8" })
      .filter((f) => f.endsWith(".rs"))
      .map((f) => join(d, f)),
  );
}

/** No los encuentra la búsqueda: una palabra, sin palabras típicas o escritos por partes. */
const EXTRA = [
  "ancho",
  "alto",
  "demasiadas redirecciones",
  "Demasiadas redirecciones.",
  "{} no se puede leer ({}); no se ha modificado. Copia más reciente: {}",
];

export function rustMessages(): string[] {
  const all = new Set<string>(EXTRA);
  for (const f of sources()) {
    if (SKIP_FILES.test(f)) continue;
    const src = readFileSync(f, "utf8").split(/\n#\[cfg\(test\)\]\r?\n(?:pub )?mod /)[0];
    for (const s of literals(src)) {
      if (s.trim().includes(" ") && SPANISH.test(s) && !SKIP.has(s)) all.add(s);
    }
  }
  return [...all].sort();
}
