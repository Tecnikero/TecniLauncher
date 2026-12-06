// Permisos de la ventana: solo los comandos propios de la app, sin escritura genérica.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const root = new URL("../src-tauri/", import.meta.url);
const commands = [
  "startup_library",
  "choose_library_folder",
  "reload_library",
  "profile_create",
  "profile_update",
  "import_reset",
  "import_cancel",
  "import_choose_source",
  "import_choose_dest",
  "import_prepare",
  "import_apply",
  "import_open_in_play",
  "play_start",
  "play_cancel",
  "play_status",
];

test("la ventana solo tiene permiso para los comandos de la app", () => {
  const cap = JSON.parse(readFileSync(new URL("capabilities/main.json", root), "utf8"));
  assert.deepEqual(cap.windows, ["main"]);
  const expected = commands.map((c) => `allow-${c.replaceAll("_", "-")}`);
  assert.deepEqual([...cap.permissions].sort(), [...expected].sort());
  // Nada de sistema de archivos, shell, diálogo desde el frontend ni permisos de core.
  for (const p of cap.permissions as string[]) {
    assert.ok(!p.includes(":"), `permiso de plugin no esperado: ${p}`);
  }
});

test("build.rs declara exactamente los mismos comandos", () => {
  const build = readFileSync(new URL("build.rs", root), "utf8");
  const declared = [...build.matchAll(/"([a-z_]+)"/g)].map((m) => m[1]);
  assert.deepEqual([...declared].sort(), [...commands].sort());
});
