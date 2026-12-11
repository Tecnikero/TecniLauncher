// Barra de Jugar: nombre offline guardado, por qué JUGAR está desactivado, qué se cuenta del
// estado y cuándo volver a leer la carpeta (último jugado y tiempo de juego).
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  needsReload,
  playDisabledReason,
  playerNameError,
  progressFraction,
  progressText,
  sessionText,
  statusView,
  toPlayError,
  usableName,
} from "../src/lib/play.ts";
import type { GameExit, LibraryProfile, PlayStatus } from "../src/lib/types.ts";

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

const running = (started: boolean, recordError: string | null = null): PlayStatus => ({
  state: "running",
  profileId: "a",
  pid: 9,
  playerName: "Kero",
  downloadedFiles: 0,
  javaVersion: "21.0.7",
  started,
  recordError,
});

const exited = (exit: GameExit, started: boolean, secondsPlayed = 0): PlayStatus => ({
  state: "exited",
  profileId: "a",
  exit,
  logFile: "/x/logs/kero-launch-output.log",
  started,
  secondsPlayed,
  recordError: null,
  stopped: false,
});

test("el nombre offline sigue las reglas de Minecraft", () => {
  assert.equal(playerNameError(" Kero_01 "), null);
  for (const bad of ["", "ab", "con espacio", "Ñandú", "a".repeat(17), "x-y"]) {
    assert.ok(playerNameError(bad), bad);
  }
  assert.equal(usableName(" Steve "), "Steve");
  assert.equal(usableName("Ñandú_07"), null, "un nombre importado no válido hay que cambiarlo");
  assert.equal(usableName(null), null);
});

test("JUGAR necesita perfil jugable, nombre guardado y ninguna otra partida", () => {
  const idle: PlayStatus = { state: "idle" };
  assert.equal(playDisabledReason(vanilla, idle, "Kero"), null);
  assert.match(playDisabledReason(vanilla, idle, null) ?? "", /nombre/);
  assert.match(playDisabledReason(vanilla, idle, "a b") ?? "", /nombre/);
  // Con cuenta Microsoft o TecniStudio no hace falta nombre offline.
  assert.equal(playDisabledReason(vanilla, idle, null, true), null);
  const fabric = { ...vanilla, playBlock: { code: "loader" as const, message: "Next todavía no instala este loader." } };
  assert.equal(playDisabledReason(fabric, idle, "Kero"), "Next todavía no instala este loader.");
  const other: PlayStatus = { ...running(true), profileId: "b" } as PlayStatus;
  assert.match(playDisabledReason(vanilla, other, "Kero") ?? "", /otra/);
});

test("se vuelve a leer la carpeta al confirmar el arranque y al cerrar", () => {
  const idle: PlayStatus = { state: "idle" };
  assert.equal(needsReload(idle, running(false)), false, "abrir el proceso no basta");
  assert.equal(needsReload(running(false), running(true)), true);
  assert.equal(needsReload(running(true), running(true)), false);
  const ok = exited({ code: 0, success: true, lastLines: [] }, true, 120);
  assert.equal(needsReload(running(true), ok), true);
  assert.equal(needsReload(ok, ok), false);
});

test("el avance y el tiempo se cuentan en palabras", () => {
  assert.equal(progressFraction(null), null);
  assert.match(progressText(null), /versión/);
  const dl = { stage: "downloading" as const, filesDone: 3, filesTotal: 10, bytesDone: 52_428_800, bytesTotal: 104_857_600, current: null };
  assert.equal(progressFraction(dl), 0.5);
  assert.match(progressText(dl), /3 de 10 archivos · 50 MB de 100 MB/);
  assert.equal(sessionText(30), "menos de 1 min");
  assert.equal(sessionText(600), "10 min");
  assert.equal(sessionText(3900), "1 h 5 min");
});

test("fallo de arranque, cierre, cuelgue y errores de guardado se distinguen", () => {
  const notStarted = statusView(exited({ code: 1, success: false, lastLines: ["Exception"] }, false), "a")!;
  assert.equal(notStarted.tone, "error");
  assert.match(notStarted.title, /no pudo abrirse \(código 1\)/);
  assert.deepEqual(notStarted.lines, ["Exception"]);

  const ok = statusView(exited({ code: 0, success: true, lastLines: [] }, true, 600), "a")!;
  assert.equal(ok.tone, "ok");
  assert.match(ok.detail ?? "", /10 min/);

  const crash = statusView(exited({ code: 1, success: false, lastLines: ["boom"] }, true, 90), "a")!;
  assert.match(crash.title, /código 1/);
  assert.match(crash.detail ?? "", /1 min/);

  assert.match(statusView(running(false), "a")!.title, /Abriendo/);
  assert.equal(statusView(running(false), "a")!.detail, null, "mensajes cortos");
  assert.match(statusView(running(true), "a")!.title, /Jugando como Kero/);
  const stopped = statusView({ ...(exited({ code: 1, success: false, lastLines: ["x"] }, true, 120) as object), stopped: true } as PlayStatus, "a")!;
  assert.equal(stopped.tone, "info", "cerrar desde Next no es un error");
  assert.match(stopped.title, /Cerraste/);
  assert.deepEqual(stopped.lines, []);
  assert.equal(statusView(running(true, "bloqueado"), "a")!.tone, "warn");
  assert.equal(statusView(exited({ code: 0, success: true, lastLines: [] }, true), "otro"), null);

  const failed: PlayStatus = {
    state: "failed",
    profileId: "a",
    error: { code: "java_unavailable", message: "Falta Java", recovery: ["no se instala nada en el sistema"] },
  };
  assert.deepEqual(statusView(failed, "a")!.steps, ["no se instala nada en el sistema"]);
  assert.equal(statusView({ state: "cancelled", profileId: "a" }, "a")!.tone, "warn");
  assert.equal(statusView({ state: "idle" }, "a"), null);
  assert.deepEqual(toPlayError("boom"), { code: "io", message: "boom", recovery: [] });
});
