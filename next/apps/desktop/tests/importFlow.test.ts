// Pruebas del flujo del asistente de importación con una API falsa (sin Tauri ni disco).
import { test } from "node:test";
import assert from "node:assert/strict";
import { ImportFlow, type ImportApi } from "../src/lib/importFlow.ts";
import type {
  ApplyResultView,
  DestView,
  LegacyPreviewView,
  LibraryChoice,
  LibraryView,
  PlanView,
  WizardError,
} from "../src/lib/types.ts";

const status = { group: "pending" as const, label: "" };

const source: LegacyPreviewView = {
  folder: "C:\\Users\\Ejemplo\\.TecniLauncher",
  profiles: ["a", "b", "c"].map((id) => ({
    id,
    name: `Perfil ${id}`,
    minecraftVersion: "1.21.1",
    loader: "Fabric",
    loaderVersion: null,
    gameDir: "",
    gameDirStatus: status,
    memoryMb: null,
    secondsPlayed: 0,
    icon: { kind: "default" as const },
  })),
  settings: {
    offlineName: "Prueba",
    language: "es-ES",
    gameWidth: 1280,
    gameHeight: 720,
    fullscreen: false,
    showSnapshots: false,
    discordRpc: true,
    preferredSource: "Modrinth",
    preferLatestVersion: false,
  },
  lastProfile: null,
  warnings: [],
  skipped: [],
};

const dest: DestView = { folder: "C:\\Users\\Ejemplo\\Next", hasData: false, revision: 0, profileCount: 0 };

function plan(token: string, ids: string[], settings: boolean): PlanView {
  return {
    token,
    sourceFolder: source.folder,
    destFolder: dest.folder,
    destHasState: false,
    destRevision: 0,
    profiles: source.profiles.map((p) => ({
      ...p,
      selected: ids.includes(p.id),
      status: ids.includes(p.id) ? "new" : "not_selected",
      willCreate: ids.includes(p.id),
      reason: null,
    })),
    settings: { status: settings ? "apply" : "not_selected", reason: null, values: null },
    warnings: [],
    skipped: [],
    summary: {
      create: ids.length,
      alreadyImported: 0,
      conflicts: 0,
      notSelected: 3 - ids.length,
      skippedEntries: 0,
      warnings: 0,
    },
    hasChanges: ids.length > 0 || settings,
    writes: [],
  };
}

const err = (code: WizardError["code"]): WizardError => ({
  code,
  message: code,
  checkedState: "Comprobado tras el fallo: state.json no ha cambiado.",
  recovery: ["Vuelve a revisar el plan."],
});

/** API falsa que registra cada llamada. `applyImpl` decide qué devuelve `apply`. */
function fakeApi(applyImpl?: (token: string) => Promise<ApplyResultView>) {
  const calls: string[] = [];
  let n = 0;
  const library: LibraryView = {
    folder: dest.folder,
    hasData: true,
    revision: 1,
    profiles: [],
    lastPlayedId: null,
    offlineName: null,
  };
  const choice: LibraryChoice = { library, rememberError: null };
  const api: ImportApi = {
    reset: async () => void calls.push("reset"),
    cancel: async () => void calls.push("cancel"),
    chooseSource: async () => (calls.push("source"), source),
    chooseDest: async () => (calls.push("dest"), dest),
    prepare: async (ids, settings) => {
      n += 1;
      calls.push(`prepare:${ids.join(",")}:${settings}`);
      return plan(`t${n}`, ids, settings);
    },
    apply:
      applyImpl ??
      (async (token) => {
        calls.push(`apply:${token}`);
        return {
          revision: 1,
          destFolder: dest.folder,
          stateFile: `${dest.folder}\\state.json`,
          backup: null,
          created: [{ id: "a", name: "Perfil a" }],
          settingsApplied: true,
          verified: true,
        };
      }),
    openInPlay: async () => (calls.push("open"), choice),
  };
  return { api, calls };
}

async function toConfirm(flow: ImportFlow) {
  await flow.start();
  await flow.chooseSource();
  await flow.chooseDest();
  await flow.next(); // perfiles
  await flow.next(); // revisión (prepara)
  await flow.next(); // confirmar
}

test("cambiar la selección anula el plan y vuelve a prepararlo con la nueva", async () => {
  const { api, calls } = fakeApi();
  const flow = new ImportFlow(api);
  await toConfirm(flow);
  assert.equal(flow.state.step, "confirm");
  const first = flow.state.plan!.token;

  flow.back(); // revisión
  flow.back(); // perfiles
  flow.toggle("b");
  assert.equal(flow.state.plan, null, "la selección anula el plan");
  await flow.next();
  assert.deepEqual(calls.filter((c) => c.startsWith("prepare")), [
    "prepare:a,b,c:true",
    "prepare:a,c:true",
  ]);
  assert.notEqual(flow.state.plan!.token, first);

  // Cambiar el destino o el origen también lo anula.
  await flow.chooseDest();
  assert.equal(flow.state.plan, null);
  await flow.next();
  await flow.chooseSource();
  assert.equal(flow.state.plan, null);
});

test("doble clic en importar solo envía una vez", async () => {
  let release!: () => void;
  const gate = new Promise<void>((r) => (release = r));
  const applied: string[] = [];
  const { api } = fakeApi(async (token) => {
    applied.push(token);
    await gate;
    return {
      revision: 1,
      destFolder: dest.folder,
      stateFile: "state.json",
      backup: null,
      created: [],
      settingsApplied: true,
      verified: true,
    };
  });
  const flow = new ImportFlow(api);
  await toConfirm(flow);
  const a = flow.confirm();
  const b = flow.confirm();
  assert.equal(flow.applying, true);
  assert.equal(flow.canCancel, false, "no se puede cancelar mientras se guarda");
  assert.equal(await flow.close(), false);
  release();
  await Promise.all([a, b]);
  assert.equal(applied.length, 1);
  assert.equal(flow.state.step, "result");
  assert.ok(flow.state.result);
});

test("un fallo de guardado no muestra éxito y explica la recuperación", async () => {
  const { api } = fakeApi(async () => {
    throw err("write_failed");
  });
  const flow = new ImportFlow(api);
  await toConfirm(flow);
  await flow.confirm();
  assert.equal(flow.state.result, null);
  assert.equal(flow.state.step, "result");
  assert.equal(flow.state.applyError?.code, "write_failed");
  assert.ok(flow.state.applyError?.checkedState);
  assert.ok(flow.state.applyError?.recovery.length);
  assert.equal(await flow.openInPlay(), null, "sin éxito no se abre Jugar");
});

test("un plan caducado vuelve a revisión y no se reenvía solo", async () => {
  let applies = 0;
  const { api, calls } = fakeApi(async () => {
    applies += 1;
    throw err("plan_stale");
  });
  const flow = new ImportFlow(api);
  await toConfirm(flow);
  const prepares = calls.filter((c) => c.startsWith("prepare")).length;
  await flow.confirm();
  assert.equal(flow.state.step, "review");
  assert.equal(flow.state.plan, null);
  assert.equal(flow.state.planError?.code, "plan_stale");
  assert.equal(applies, 1);
  assert.equal(calls.filter((c) => c.startsWith("prepare")).length, prepares, "no prepara solo");
  assert.equal(flow.canNext, false, "hay que revisar otra vez antes de seguir");
  await flow.prepare();
  assert.ok(flow.state.plan);
});

test("cancelar antes de aplicar no envía nada", async () => {
  const { api, calls } = fakeApi();
  const flow = new ImportFlow(api);
  await toConfirm(flow);
  assert.equal(await flow.close(), true);
  assert.ok(!calls.some((c) => c.startsWith("apply")));
  assert.equal(calls.at(-1), "reset");
  assert.equal(flow.state.step, "origin");
  assert.equal(flow.state.plan, null);
});

test("el diálogo cancelado conserva la carpeta elegida", async () => {
  const { api } = fakeApi();
  const flow = new ImportFlow(api);
  await flow.start();
  await flow.chooseSource();
  api.chooseSource = async () => null;
  await flow.chooseSource();
  assert.equal(flow.state.source?.folder, source.folder);
  assert.equal(flow.state.selected.length, 3);
});

test("el éxito permite abrir el destino en Jugar", async () => {
  const { api, calls } = fakeApi();
  const flow = new ImportFlow(api);
  await toConfirm(flow);
  assert.equal(await flow.openInPlay(), null, "antes de importar no hay nada que abrir");
  await flow.confirm();
  assert.equal(flow.state.result?.verified, true);
  const lib = await flow.openInPlay();
  assert.equal(lib?.library.folder, dest.folder);
  assert.ok(calls.includes("open"));
});

test("sin nada marcado no se puede avanzar ni confirmar", async () => {
  const { api, calls } = fakeApi();
  const flow = new ImportFlow(api);
  await flow.start();
  assert.equal(flow.canNext, false, "faltan origen y destino");
  await flow.chooseSource();
  assert.equal(flow.canNext, false, "falta el destino");
  await flow.chooseDest();
  await flow.next();
  flow.setAll(false);
  flow.setSettings(false);
  assert.equal(flow.canNext, false);
  await flow.confirm();
  assert.ok(!calls.some((c) => c.startsWith("apply")));
});

test("la interfaz deriva los botones del estado reactivo, no de la clase", async () => {
  // Regresión: `flow.canNext` en la plantilla no se actualizaba (Svelte no observa la clase).
  const { readFileSync } = await import("node:fs");
  const src = readFileSync(new URL("../src/components/ImportWizard.svelte", import.meta.url), "utf8");
  assert.ok(!/flow\.can(Next|Cancel)/.test(src));
  const { canNext, initialState } = await import("../src/lib/importFlow.ts");
  const s = { ...initialState(), source, dest };
  assert.equal(canNext(s), true);
  assert.equal(canNext({ ...s, busy: "source" }), false);
});
