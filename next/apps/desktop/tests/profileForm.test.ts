// Formulario de perfiles: entrada para Rust, errores por campo y un solo envío. Datos ficticios.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  emptyForm,
  fieldErrors,
  formFromProfile,
  generalError,
  isDirty,
  loaderFromLabel,
  memoryOptions,
  memorySteps,
  modeFor,
  once,
  toInput,
  toProfileError,
} from "../src/lib/profileForm.ts";
import type { LibraryProfile } from "../src/lib/types.ts";

const nextProfile: LibraryProfile = {
  id: "11111111-1111-4111-8111-111111111111",
  name: "Supervivencia",
  minecraftVersion: "1.21.1",
  loader: "NeoForge",
  loaderVersion: "21.1.77",
  gameDir: "C:\\Ejemplo\\Next\\instances\\11111111",
  gameDirStatus: { group: "pending", label: "se creará al instalar el juego" },
  memoryMb: 4096,
  secondsPlayed: 0,
  icon: { kind: "builtin", index: 3 },
  imported: false,
  playBlock: null,
};

const imported: LibraryProfile = {
  ...nextProfile,
  id: "22222222-2222-3222-8222-222222222222",
  name: "Mundo viejo",
  loader: "Forge",
  gameDir: "C:\\Ejemplo\\TecniLauncher\\instances\\Mundo viejo",
  gameDirStatus: { group: "usable", label: "existe" },
  memoryMb: 3000,
  icon: { kind: "remote" },
  imported: true,
  playBlock: null,
};

test("crear: el formulario vacío arma una entrada completa sin rutas", () => {
  const f = { ...emptyForm(), name: "  Creativo  ", minecraftVersion: " 1.20.4 " };
  const input = toInput(f, { kind: "create" });
  assert.deepEqual(input, {
    name: "Creativo",
    game: { minecraftVersion: "1.20.4", loader: "vanilla", loaderVersion: null },
    memoryMb: null,
    icon: { kind: "default" },
  });
  assert.ok(!JSON.stringify(input).includes("\\"), "no se envía ninguna ruta");
});

test("Vanilla nunca envía versión de loader; un loader con versión vacía envía null", () => {
  const f = { ...emptyForm(), name: "A", minecraftVersion: "1.21", loaderVersion: "0.16.0" };
  assert.equal(toInput(f, { kind: "create" }).game?.loaderVersion, null);
  const fabric = { ...f, loader: "fabric" as const, loaderVersion: "  " };
  assert.equal(toInput(fabric, { kind: "create" }).game?.loaderVersion, null);
  const fabric2 = { ...f, loader: "fabric" as const, loaderVersion: " 0.16.0 " };
  assert.equal(toInput(fabric2, { kind: "create" }).game?.loaderVersion, "0.16.0");
});

test("editar un perfil: parte de sus valores, nunca envía versión ni loader", () => {
  const f = formFromProfile(nextProfile);
  assert.deepEqual(f, {
    name: "Supervivencia",
    minecraftVersion: "1.21.1",
    loader: "neoforge",
    loaderVersion: "21.1.77",
    memory: "4096",
    icon: 3,
  });
  const input = toInput(f, modeFor(nextProfile));
  // Como en el WPF: versión y loader de un perfil existente no se cambian.
  assert.equal(input.game, null);
  assert.equal(input.memoryMb, 4096);
  assert.deepEqual(input.icon, { kind: "builtin", index: 3 });
  assert.equal(isDirty(f, formFromProfile(nextProfile)), false);
  assert.equal(isDirty({ ...f, name: "Otro" }, formFromProfile(nextProfile)), true);
});

test("editar un perfil importado: nunca envía versión ni loader y conserva el icono remoto", () => {
  const mode = modeFor(imported);
  assert.deepEqual(mode, { kind: "edit", id: imported.id, imported: true, remoteIcon: true });
  const f = { ...formFromProfile(imported), minecraftVersion: "9.9", loader: "quilt" as const };
  const input = toInput(f, mode);
  assert.equal(input.game, null);
  assert.deepEqual(input.icon, { kind: "keep" });
  // La memoria rara del launcher anterior se conserva tal cual.
  assert.equal(input.memoryMb, 3000);
});

test("memoria: «por defecto» primero y el valor actual raro se añade a la lista", () => {
  const plain = memoryOptions(null);
  assert.equal(plain[0].value, "");
  assert.ok(plain.some((o) => o.value === "4096" && o.label === "4 GB"));
  const odd = memoryOptions(3000);
  const opt = odd.find((o) => o.value === "3000");
  assert.ok(opt && opt.label.includes("actual"));
  assert.equal(memoryOptions(4096).filter((o) => o.value === "4096").length, 1);
});

test("memoria: pasos de 0,5 GB desde 1 GB hasta la RAM del equipo", () => {
  assert.deepEqual(memorySteps(3500), [1024, 1536, 2048, 2560, 3072]);
  assert.equal(memorySteps(null).at(-1), 16384);
  assert.equal(memorySteps(256)[0], 1024);
  assert.ok(memoryOptions(null, 8192).some((o) => o.value === "1536" && o.label === "1,5 GB"));
  assert.ok(!memoryOptions(null, 8192).some((o) => o.value === "8704"));
});

test("loader desde la etiqueta del núcleo", () => {
  assert.equal(loaderFromLabel("NeoForge"), "neoforge");
  assert.equal(loaderFromLabel("Fabric"), "fabric");
  assert.equal(loaderFromLabel("Desconocido"), "vanilla");
});

test("errores de Rust: por campo junto al campo; los demás en el aviso general", () => {
  const invalid = toProfileError({
    code: "invalid",
    message: "Hay campos que revisar.",
    fields: [
      { field: "name", message: "Escribe un nombre." },
      { field: "memoryMb", message: "La memoria debe estar entre 0,5 y 64 GB." },
      { field: "name", message: "segundo mensaje del mismo campo" },
    ],
    recovery: [],
  });
  assert.deepEqual(fieldErrors(invalid), {
    name: "Escribe un nombre.",
    memoryMb: "La memoria debe estar entre 0,5 y 64 GB.",
  });
  assert.equal(generalError(invalid), null);

  const conflict = toProfileError({
    code: "name_in_use",
    message: "Ya hay un perfil llamado «Creativo».",
    fields: [{ field: "name", message: "Ya hay un perfil llamado «Creativo»." }],
    recovery: [],
  });
  assert.equal(fieldErrors(conflict).name, "Ya hay un perfil llamado «Creativo».");

  const changed = toProfileError({
    code: "changed",
    message: "los datos de Next cambiaron",
    fields: [],
    recovery: ["No se ha guardado nada."],
  });
  assert.deepEqual(fieldErrors(changed), {});
  assert.equal(generalError(changed)?.code, "changed");

  // Algo que no es un error del núcleo (p. ej. el puente de Tauri) se muestra igual.
  const odd = toProfileError("fallo raro");
  assert.equal(odd.code, "io");
  assert.deepEqual(odd.fields, []);
});

test("guardar dos veces seguidas solo llama a Rust una vez", async () => {
  let calls = 0;
  let release!: () => void;
  const gate = new Promise<void>((r) => (release = r));
  const save = once(async () => {
    calls++;
    await gate;
    return "ok";
  });
  const first = save.run();
  assert.equal(save.pending, true);
  assert.equal(await save.run(), null, "el segundo envío se ignora");
  release();
  assert.equal(await first, "ok");
  assert.equal(calls, 1);
  assert.equal(save.pending, false);
  // Tras terminar (bien o mal) se puede volver a guardar.
  await save.run();
  assert.equal(calls, 2);
});

test("un guardado que falla libera el botón para reintentar", async () => {
  const save = once(async () => {
    throw new Error("disco lleno");
  });
  await assert.rejects(save.run());
  assert.equal(save.pending, false);
});

test("cambiar un campo quita solo su error viejo", async () => {
  const { withoutField } = await import("../src/lib/profileForm.ts");
  const err = toProfileError({
    code: "invalid",
    message: "Hay campos que revisar.",
    fields: [
      { field: "name", message: "Escribe un nombre." },
      { field: "minecraftVersion", message: "Elige la versión de Minecraft." },
    ],
    recovery: [],
  });
  const left = withoutField(err, "name");
  assert.deepEqual(fieldErrors(left), { minecraftVersion: "Elige la versión de Minecraft." });
  assert.equal(withoutField(left, "minecraftVersion"), null);
  const changed = toProfileError({ code: "changed", message: "x", fields: [], recovery: [] });
  assert.equal(withoutField(changed, "name"), changed, "un error general se queda");
});
