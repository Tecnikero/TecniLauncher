import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const root = new URL("../src-tauri/", import.meta.url);
const read = (f: string) => JSON.parse(readFileSync(new URL(f, root), "utf8"));

test("en Windows la ventana es la misma, solo sin marco (barra propia)", () => {
  const base = read("tauri.conf.json").app.windows;
  const win = read("tauri.windows.conf.json").app.windows;
  assert.equal(win.length, base.length);
  assert.deepEqual(win[0], { ...base[0], decorations: false, shadow: true });
});
