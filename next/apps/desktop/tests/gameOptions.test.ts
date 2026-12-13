// Ajustes › Minecraft: valores de options.txt, teclas y traducciones.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import en from "../src/lib/lang/en.ts";
import pt from "../src/lib/lang/pt.ts";
import * as g from "../src/lib/gameOptions.ts";

const sliders = [...g.SOUND, ...g.VIDEO, g.SENSITIVITY];
const choices = [g.LANGUAGE, g.GUI_SCALE, ...g.VIDEO_CHOICES, ...g.CONTROL_CHOICES];

test("las barras escriben y leen el mismo valor", () => {
  for (const s of sliders) {
    for (let n = s.min; n <= s.max; n += s.step) assert.equal(s.fromFile(s.toFile(n)), n, `${s.key} ${n}`);
    assert.ok(s.initial >= s.min && s.initial <= s.max, s.key);
  }
  const fov = g.VIDEO.find((s) => s.key === "fov")!;
  assert.deepEqual([fov.toFile(30), fov.toFile(70), fov.toFile(90), fov.toFile(110)], ["-1", "0", "0.5", "1"]);
  assert.equal(g.SENSITIVITY.toFile(100), "0.5");
});

test("el núcleo acepta las mismas opciones", () => {
  const rust = readFileSync(new URL("../../../crates/kero-play/src/game_options.rs", import.meta.url), "utf8");
  for (const { key } of [...sliders, ...choices, ...g.BINDINGS]) {
    const name = key.replace(/^soundCategory_|^key_key\./, "");
    assert.ok(rust.includes(`"${name}"`), key);
  }
});

test("teclas por posición y botones del ratón", () => {
  for (const [code, key] of [
    ["KeyW", "w"], ["Digit5", "5"], ["F11", "f11"], ["Numpad0", "keypad.0"], ["ShiftLeft", "left.shift"],
    ["Semicolon", "semicolon"],
  ]) {
    assert.equal(g.keyFromCode(code), `key.keyboard.${key}`);
  }
  assert.equal(g.keyFromCode("AudioVolumeUp"), null);
  assert.equal(g.keyFromButton(2), "key.mouse.right");
  assert.equal(g.keyFromButton(3), "key.mouse.4");
  assert.equal(g.keyFromButton(9), null);
  assert.deepEqual(g.keyName("key.keyboard.semicolon", new Map([["Semicolon", "ñ"]])), { raw: "Ñ" });
  assert.deepEqual(g.keyName("key.keyboard.semicolon"), { raw: ";" });
  assert.deepEqual(g.keyName("key.keyboard.w"), { raw: "W" });
});

test("avisa de teclas repetidas, también con las de Minecraft", () => {
  assert.equal(g.repeatedKeys({}).size, 0);
  assert.deepEqual(
    [...g.repeatedKeys({ "key_key.jump": "key.keyboard.e" })].sort(),
    ["key_key.inventory", "key_key.jump"],
  );
  const none = { "key_key.jump": "key.keyboard.unknown", "key_key.drop": "key.keyboard.unknown" };
  assert.equal(g.repeatedKeys(none).size, 0);
});

test("quitar una opción la deja como Minecraft", () => {
  const o = { guiScale: "3" };
  assert.deepEqual(g.withOption(o, "guiScale", null), {});
  assert.deepEqual(g.withOption(o, "maxFps", "60"), { guiScale: "3", maxFps: "60" });
  assert.deepEqual(o, { guiScale: "3" });
});

test("todos los textos tienen inglés y portugués", () => {
  const texts = new Set<string>();
  for (const s of sliders) {
    texts.add(s.label);
    for (const n of [s.min, s.max]) texts.add(s.show(n).text);
  }
  for (const c of choices) {
    texts.add(c.label);
    if (c.hint) texts.add(c.hint);
    for (const v of c.values) if (!v.raw) texts.add(v.text);
  }
  for (const b of g.BINDINGS) {
    texts.add(b.label);
    const name = g.keyName(b.initial).text;
    if (name) texts.add(name);
  }
  // Los textos fijos de la pestaña.
  const tab = readFileSync(new URL("../src/components/MinecraftOptions.svelte", import.meta.url), "utf8");
  for (const m of tab.matchAll(/\bt\("([^"]+)"/g)) texts.add(m[1]);
  // Estos se escriben igual en los tres idiomas.
  const same = new Set(["{n}%", "{n}°", "{n} FPS", "{n} chunks", "Tab"]);
  for (const [lang, dict] of [["en", en], ["pt", pt]] as const) {
    assert.deepEqual([...texts].filter((x) => !same.has(x) && !Object.hasOwn(dict, x)), [], lang);
  }
});
