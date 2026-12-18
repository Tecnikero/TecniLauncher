// Ruta y ping de los mundos con amigos.
import { test } from "node:test";
import assert from "node:assert/strict";
import { pathLabel, pingText } from "../src/lib/connection.ts";
import en from "../src/lib/lang/en.ts";
import pt from "../src/lib/lang/pt.ts";

test("cada ruta de Rust tiene su texto, y lo desconocido no se da por directo", () => {
  assert.equal(pathLabel("direct"), "Conexión directa");
  assert.equal(pathLabel("relay"), "Por el servidor de respaldo (puede ir más lento)");
  assert.equal(pathLabel("unknown"), "Buscando la mejor ruta…");
  assert.equal(pathLabel("otra"), "Buscando la mejor ruta…");
});

test("los textos de la ruta están traducidos", () => {
  const keys = ["direct", "relay", "unknown"].map(pathLabel);
  keys.push(
    "Solo pueden entrar amigos de tu misma red: tu Next aún no conecta con el servidor de respaldo. Revisa tu internet; las invitaciones que envíes cuando vuelva sí servirán desde otra red.",
  );
  for (const k of keys) {
    assert.ok(Object.hasOwn(en, k), `en: ${k}`);
    assert.ok(Object.hasOwn(pt, k), `pt: ${k}`);
  }
});

test("el ping solo sale si se sabe", () => {
  assert.equal(pingText(84.6), "85 ms");
  assert.equal(pingText(null), "");
  assert.equal(pingText(undefined), "");
  assert.equal(pingText(0), "");
  assert.equal(pingText(Number.NaN), "");
});
