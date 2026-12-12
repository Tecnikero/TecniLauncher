import { test } from "node:test";
import assert from "node:assert/strict";
import { isBrowserShortcut } from "../src/lib/nativeMenu.ts";

const k = (key: string, m: { ctrl?: boolean; alt?: boolean; meta?: boolean } = {}) =>
  isBrowserShortcut({ key, ctrlKey: !!m.ctrl, altKey: !!m.alt, metaKey: !!m.meta });

test("se bloquean los atajos del navegador y no los de escribir", () => {
  for (const key of ["r", "R", "s", "p", "u"]) assert.ok(k(key, { ctrl: true }), key);
  assert.ok(k("F5"));
  assert.ok(k("F5", { ctrl: true }));
  assert.ok(k("r", { meta: true }));
  assert.ok(k("ArrowLeft", { alt: true }));
  for (const key of ["c", "v", "x", "a", "z"]) assert.ok(!k(key, { ctrl: true }), key);
  assert.ok(!k("s"));
  assert.ok(!k("ArrowLeft"));
  // AltGr en Windows llega como Ctrl+Alt.
  assert.ok(!k("s", { ctrl: true, alt: true }));
});
