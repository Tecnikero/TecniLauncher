// Jugar al iniciar: carpeta recordada, primer inicio y errores.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fromStartup, rememberNote } from "../src/lib/library.ts";
import type { LibraryView } from "../src/lib/types.ts";

const library: LibraryView = {
  folder: "C:\\Ejemplo\\Next",
  hasData: true,
  revision: 2,
  profiles: [],
  lastPlayedId: null,
  offlineName: null,
  offlineUuid: null,
};

test("primer inicio: sin carpeta recordada se pide elegir", () => {
  const s = fromStartup({ folder: null, library: null, error: null });
  assert.equal(s.view.kind, "idle");
  assert.equal(s.chosen, false);
  assert.equal(s.failedFolder, null);
});

test("reinicio: la carpeta recordada se abre sin preguntar", () => {
  const s = fromStartup({ folder: library.folder, library, error: null });
  assert.deepEqual(s.view, { kind: "ready", data: library });
  assert.equal(s.chosen, true);
});

test("carpeta recordada que falla: error claro, se puede reintentar o cambiar", () => {
  const error = { code: "folder_not_found" as const, message: "no existe" };
  const s = fromStartup({ folder: "C:\\Borrada", library: null, error });
  assert.deepEqual(s.view, { kind: "error", error });
  assert.equal(s.chosen, true, "aparece «Volver a leer»");
  assert.equal(s.failedFolder, "C:\\Borrada");
});

test("preferencias ilegibles: error sin carpeta y sin «Volver a leer»", () => {
  const error = { code: "prefs_unreadable" as const, message: "dañadas" };
  const s = fromStartup({ folder: null, library: null, error });
  assert.equal(s.view.kind, "error");
  assert.equal(s.chosen, false);
});

test("aviso solo si no se pudo recordar", () => {
  assert.equal(rememberNote({ library, rememberError: null }), null);
  assert.match(rememberNote({ library, rememberError: "sin permiso" })!, /no se recordará/);
});
