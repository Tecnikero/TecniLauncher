// Pruebas de las ayudas de Jugar: `node --test tests/` (Node 22.18+ ejecuta TypeScript sin compilar).
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  formatMemory,
  formatPlayed,
  initialSelection,
  loaderClass,
  matchesQuery,
} from "../src/lib/profiles.ts";
import type { LibraryProfile, LibraryView } from "../src/lib/types.ts";

function profile(id: string, name = id, extra: Partial<LibraryProfile> = {}): LibraryProfile {
  return {
    id,
    name,
    minecraftVersion: "1.20.4",
    loader: "Fabric",
    loaderVersion: null,
    gameDir: "",
    gameDirStatus: { group: "pending", label: "" },
    memoryMb: null,
    secondsPlayed: 0,
    icon: { kind: "default" },
    imported: false,
    playBlock: null,
    ...extra,
  };
}

function view(ids: string[], lastPlayedId: string | null = null): LibraryView {
  return { folder: "x", hasData: true, revision: 1, profiles: ids.map((i) => profile(i)), lastPlayedId, offlineName: null, offlineUuid: null };
}

test("al abrir se selecciona el último jugado si existe", () => {
  assert.equal(initialSelection(view(["c", "a", "b"], "c"), null), "c");
});

test("sin último jugado, o si ya no existe, se selecciona el primero", () => {
  assert.equal(initialSelection(view(["a", "b"]), null), "a");
  assert.equal(initialSelection(view(["a", "b"], "borrado"), null), "a");
});

test("al volver a leer se conserva la selección si el perfil sigue", () => {
  assert.equal(initialSelection(view(["c", "a", "b"], "c"), "b"), "b");
  assert.equal(initialSelection(view(["c", "a"], "c"), "b"), "c");
});

test("sin perfiles no hay selección", () => {
  assert.equal(initialSelection(view([]), null), null);
});

test("la búsqueda ignora mayúsculas y acentos y mira versión y loader", () => {
  const p = profile("1", "Pack Ñandú", { minecraftVersion: "1.20.1", loader: "Forge" });
  assert.ok(matchesQuery(p, "nandu"));
  assert.ok(matchesQuery(p, "  PACK "));
  assert.ok(matchesQuery(p, "1.20.1"));
  assert.ok(matchesQuery(p, "forge"));
  assert.ok(matchesQuery(p, ""));
  assert.ok(!matchesQuery(p, "fabric"));
});

test("formatos de tiempo, memoria y loader", () => {
  assert.equal(formatPlayed(0), "Sin registrar");
  assert.equal(formatPlayed(30), "Menos de 1 min");
  assert.equal(formatPlayed(59 * 60), "59 min");
  assert.equal(formatPlayed(3600), "1 h");
  assert.equal(formatPlayed(12 * 3600 + 40 * 60 + 5), "12 h 40 min");
  assert.equal(formatMemory(null), "Por defecto");
  assert.equal(formatMemory(6144), "6 GB");
  assert.equal(formatMemory(3000), "3000 MB");
  assert.equal(loaderClass("NeoForge"), "l-neoforge");
  assert.equal(loaderClass("Desconocido (X)"), "neutral");
});
