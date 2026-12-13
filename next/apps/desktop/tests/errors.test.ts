// Los mensajes de error del núcleo salen en el idioma elegido.
import { afterEach, test } from "node:test";
import assert from "node:assert/strict";
import core from "../src/lib/lang/core.ts";
import { setLang, tCore } from "../src/lib/i18n.ts";
import { toPlayError } from "../src/lib/play.ts";
import { errorTitle } from "../src/lib/errors.ts";
import { rustMessages } from "./rustStrings.ts";

afterEach(() => setLang("es-ES"));

test("todos los mensajes de Rust tienen traducción, y no sobra ninguna", () => {
  const rust = rustMessages();
  assert.ok(rust.length > 300);
  assert.deepEqual(rust.filter((m) => !Object.hasOwn(core, m)), [], "sin traducir");
  const known = new Set(rust);
  assert.deepEqual(Object.keys(core).filter((m) => !known.has(m)), [], "ya no existen en Rust");
});

test("las traducciones conservan los datos", () => {
  for (const [es, langs] of Object.entries(core)) {
    const n = es.split("{}").length;
    for (const text of langs) assert.equal(text.split("{}").length, n, text);
  }
});

test("cada plantilla se reconoce a sí misma y no a otra más general", () => {
  for (const [lang, at] of [["en-US", 0], ["pt-BR", 1]] as const) {
    setLang(lang);
    for (const [es, texts] of Object.entries(core)) {
      let a = 0;
      let b = 0;
      const said = es.replaceAll("{}", () => `X${a++}`);
      assert.equal(tCore(said), texts[at].replaceAll("{}", () => `X${b++}`));
    }
  }
});

test("mensajes con datos, anidados y con el error del sistema", () => {
  setLang("en-US");
  const cases = [
    ["No se pudo descargar a.jar: el servidor respondió 404", "Couldn't download a.jar: the server responded 404"],
    ["No se pudo crear la carpeta: Acceso denegado. (os error 5)", "Couldn't create the folder: Acceso denegado. (os error 5)"],
    ["AANobbMI (Modrinth no respondió bien: respondió 404.)", "AANobbMI (Modrinth didn't respond correctly: responded 404.)"],
    [
      "No se pudo usar tu cuenta: Correo o contraseña incorrectos. Puedes elegir otra en Ajustes › Cuenta.",
      "Couldn't use your account: Wrong email or password. You can choose another in Settings › Account.",
    ],
    ["El ancho de la ventana debe estar entre 1 y 16384.", "The window's width must be between 1 and 16384."],
    ["texto que no se conoce", "texto que no se conoce"],
  ];
  for (const [es, en] of cases) assert.equal(tCore(es), en);
  const e = toPlayError({ code: "network", message: "No se pudo iniciar sesión.", recovery: ["No se ha guardado nada."] });
  assert.deepEqual([e.message, e.recovery], ["Couldn't sign in.", ["Nothing was saved."]]);
});

test("el título del error sigue al idioma aunque cambie después de cargar", () => {
  const es = errorTitle("folder_not_found");
  setLang("en-US");
  assert.notEqual(errorTitle("folder_not_found"), es);
});

test("en español no se toca nada", () => {
  assert.equal(tCore("No se pudo iniciar sesión."), "No se pudo iniciar sesión.");
});
