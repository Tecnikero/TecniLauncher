// Falla si algún componente interpreta HTML: nombres, rutas y advertencias vienen de datos del
// usuario y se deben mostrar siempre como texto.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

const forbidden = [/\{@html\b/, /\binnerHTML\b/, /\bouterHTML\b/, /insertAdjacentHTML/];
const bad = [];

function walk(dir) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path);
    else if (/\.(svelte|ts|js)$/.test(name)) {
      const text = readFileSync(path, "utf8");
      for (const re of forbidden) if (re.test(text)) bad.push(`${path}: ${re}`);
    }
  }
}

walk("src");
if (bad.length) {
  console.error("HTML sin escapar no permitido:\n" + bad.join("\n"));
  process.exit(1);
}
console.log("check-no-raw-html: ok");
