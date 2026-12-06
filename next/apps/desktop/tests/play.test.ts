// Barra de Jugar: nombre offline, por qué JUGAR está desactivado y qué se cuenta del estado.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  initialPlayerName,
  playDisabledReason,
  playerNameError,
  progressFraction,
  progressText,
  statusView,
  toPlayError,
} from "../src/lib/play.ts";
import type { LibraryProfile, PlayStatus } from "../src/lib/types.ts";

const vanilla: LibraryProfile = {
  id: "a",
  name: "Mundo",
  minecraftVersion: "1.21.1",
  loader: "Vanilla",
  loaderVersion: null,
  gameDir: "/datos/instances/a",
  gameDirStatus: { group: "pending", label: "" },
  memoryMb: null,
  secondsPlayed: 0,
  icon: { kind: "default" },
  imported: false,
  playBlock: null,
};

test("el nombre offline sigue las reglas de Minecraft", () => {
  assert.equal(playerNameError(" Kero_01 "), null);
  for (const bad of ["", "ab", "con espacio", "Ñandú", "a".repeat(17), "x-y"]) {
    assert.ok(playerNameError(bad), bad);
  }
  assert.equal(initialPlayerName("Steve"), "Steve");
  assert.equal(initialPlayerName("Ñandú_07"), "", "un nombre guardado no válido no se propone");
  assert.equal(initialPlayerName(null), "");
});

test("JUGAR solo se activa para perfiles jugables, con nombre válido y sin otra partida", () => {
  const idle: PlayStatus = { state: "idle" };
  assert.equal(playDisabledReason(vanilla, idle, "Kero"), null);
  assert.ok(playDisabledReason(vanilla, idle, "a b"));
  const fabric = { ...vanilla, playBlock: { code: "loader" as const, message: "Next todavía no instala este loader." } };
  assert.equal(playDisabledReason(fabric, idle, "Kero"), "Next todavía no instala este loader.");
  const other: PlayStatus = { state: "running", profileId: "b", pid: 1, playerName: "K", downloadedFiles: 0, javaVersion: "21" };
  assert.match(playDisabledReason(vanilla, other, "Kero") ?? "", /otra/);
});

test("el avance se cuenta por etapas", () => {
  assert.equal(progressFraction(null), null);
  assert.match(progressText(null), /Mojang/);
  const dl = { stage: "downloading" as const, filesDone: 3, filesTotal: 10, bytesDone: 52_428_800, bytesTotal: 104_857_600, current: null };
  assert.equal(progressFraction(dl), 0.5);
  assert.match(progressText(dl), /3 de 10 archivos · 50 MB de 100 MB/);
  assert.equal(progressFraction({ ...dl, stage: "checking", filesDone: 5 }), 0.5);
});

test("errores, cierres y cancelación se explican", () => {
  const failed: PlayStatus = {
    state: "failed",
    profileId: "a",
    error: { code: "java_unavailable", message: "Falta Java", recovery: ["no se instala nada en el sistema"] },
  };
  const v = statusView(failed, "a")!;
  assert.equal(v.tone, "error");
  assert.deepEqual(v.steps, ["no se instala nada en el sistema"]);

  const crash: PlayStatus = {
    state: "exited",
    profileId: "a",
    exit: { code: 1, success: false, lastLines: ["Exception"] },
    logFile: "/x/logs/kero-launch-output.log",
  };
  const c = statusView(crash, "a")!;
  assert.match(c.title, /código 1/);
  assert.deepEqual(c.lines, ["Exception"]);
  assert.equal(statusView(crash, "otro"), null, "un cierre de otro perfil no se muestra aquí");

  const running: PlayStatus = { state: "running", profileId: "a", pid: 9, playerName: "Kero", downloadedFiles: 0, javaVersion: "21.0.7" };
  assert.match(statusView(running, "a")!.title, /offline/);
  assert.equal(statusView({ state: "cancelled", profileId: "a" }, "a")!.tone, "warn");
  assert.equal(statusView({ state: "idle" }, "a"), null);

  assert.deepEqual(toPlayError("boom"), { code: "io", message: "boom", recovery: [] });
  assert.deepEqual(toPlayError({ code: "busy", message: "m" }), { code: "busy", message: "m", recovery: [] });
});
