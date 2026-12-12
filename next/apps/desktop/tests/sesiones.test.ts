// Quién entra a un mundo: la regla de la interfaz y la función `sesiones` de Supabase.
import { test } from "node:test";
import assert from "node:assert/strict";
import { canJoinWorld } from "../src/lib/invite.ts";
import { createVerify } from "node:crypto";
import { handle, type Deps } from "../../../supabase/functions/sesiones/handler.ts";
import { signer } from "../../../supabase/functions/yggdrasil/firma.ts";

const ID = "11111111-2222-3333-4444-555555555555";
const PLAIN = ID.replaceAll("-", "");
const S = "http://x/sesiones/sessionserver/session/minecraft/";

function world() {
  const saved = new Map<string, string>();
  const asked: string[] = [];
  const passes = new Map<string, string>();
  const deps: Deps = {
    userOf: async (t) => (t === "bueno" ? ID : null),
    savePass: async (u, h) => void passes.set(h, u),
    passUser: async (h) => passes.get(h) ?? null,
    save: async (u, s) => void saved.set(s, u),
    take: async (n, s) => {
      const u = n === "Kero" ? saved.get(s) : undefined;
      if (u) saved.delete(s);
      return u ?? null;
    },
    skins: async (p) => (asked.push("skins" + p), Response.json({ de: "tecnistudio" })),
    mojang: async (n) => {
      asked.push("mojang " + n);
      return n === "Premium" ? Response.json({ de: "mojang" }) : new Response(null, { status: 204 });
    },
  };
  const join = (accessToken: string, selectedProfile = PLAIN, serverId = "-ab") =>
    handle(new Request(S + "join", { method: "POST", body: JSON.stringify({ accessToken, selectedProfile, serverId }) }), deps);
  const joined = (name: string, serverId = "-ab") =>
    handle(new Request(`${S}hasJoined?username=${name}&serverId=${serverId}`), deps);
  const pass = (token: string) =>
    handle(new Request("http://x/sesiones/pase", { method: "POST", headers: { Authorization: `Bearer ${token}` } }), deps);
  return { deps, asked, passes, pass, join, joined };
}

test("anfitrión TecniStudio: todos con cuenta; anfitrión Microsoft: solo Microsoft", () => {
  assert.ok(canJoinWorld("tecnistudio", "tecnistudio"));
  assert.ok(canJoinWorld("tecnistudio", "microsoft"));
  assert.ok(!canJoinWorld("tecnistudio", "offline"));
  assert.ok(canJoinWorld("microsoft", "microsoft"));
  assert.ok(!canJoinWorld("microsoft", "tecnistudio"));
  assert.ok(!canJoinWorld("microsoft", "offline"));
  assert.ok(canJoinWorld("", "microsoft"));
});

test("una cuenta TecniStudio entra una vez, con su pase y su perfil", async () => {
  const w = world();
  assert.equal((await w.joined("Kero")).status, 204);
  assert.equal((await w.pass("malo")).status, 403);
  const { pase } = await (await w.pass("bueno")).json();
  assert.match(pase, /^kp_[A-Za-z0-9_-]{43}$/);
  // En la base solo queda el hash.
  assert.match([...w.passes.keys()].join(), /^[0-9a-f]{64}$/);
  assert.equal((await w.join("malo")).status, 403);
  assert.equal((await w.join("bueno")).status, 403, "el token de la cuenta no entra a mundos");
  assert.equal((await w.join("kp_" + "a".repeat(43))).status, 403);
  assert.equal((await w.join(pase, "0".repeat(32))).status, 403);
  assert.equal((await w.join(pase, PLAIN, "../x")).status, 400);
  assert.equal((await w.join(pase)).status, 204);
  const r = await w.joined("Kero");
  assert.deepEqual(await r.json(), { de: "tecnistudio" });
  assert.equal((await w.joined("Kero")).status, 204);
});

test("una cuenta Microsoft se comprueba con Mojang", async () => {
  const w = world();
  assert.deepEqual(await (await w.joined("Premium")).json(), { de: "mojang" });
  assert.equal((await w.joined("Pirata")).status, 204);
  w.asked.length = 0;
  assert.equal((await w.joined("mal%20nombre")).status, 204);
  assert.equal((await w.joined("Premium", "zz")).status, 204);
  assert.deepEqual(w.asked, []);
});

test("el resto: datos del servidor, perfiles y nada más", async () => {
  const w = world();
  const status = async (u: string, method = "GET") => (await handle(new Request(u, { method }), w.deps)).status;
  assert.equal(await status("http://x/sesiones"), 200);
  assert.equal(await status(`${S}profile/${PLAIN}?unsigned=false`), 200);
  assert.deepEqual(w.asked, ["skins", `skins/sessionserver/session/minecraft/profile/${PLAIN}`]);
  assert.equal(await status("http://x/otra"), 404);
  assert.equal(await status(S + "join"), 404);
});

test("la firma de las skins se crea una vez, se comparte y Minecraft la acepta", async () => {
  let saved: string | null = null;
  let down = true;
  const store = {
    read: async () => {
      if (down) throw new Error("sin base de datos");
      return saved;
    },
    create: async (key: string) => (saved ??= key),
  };
  const a = signer(store);
  await assert.rejects(a());
  down = false;
  // Dos instancias a la vez acaban con la misma clave, y una nueva la reutiliza.
  const [one, two] = await Promise.all([a(), signer(store)()]);
  const later = await signer(store)();
  assert.equal(one.publicKey, two.publicKey);
  assert.equal(one.publicKey, later.publicKey);
  const ok = (text: string, sign: string) => createVerify("RSA-SHA1").update(text).verify(one.publicKey, sign, "base64");
  assert.ok(ok("texturas", await two.sign("texturas")));
  assert.ok(!ok("otras", await two.sign("texturas")));
  assert.ok(!one.publicKey.includes("PRIVATE"));
});
