// Invitaciones a mundos en el chat: formato de 0.1.2 (con cuenta) y de 0.1.1 (sin cuenta).
import { test } from "node:test";
import assert from "node:assert/strict";
import { parseWorldInvite, isInside, joinChoices } from "../src/lib/invite.ts";

const base = "kero-world:1;4e1443d5704f95f042e6;7dRZGBL0DNdklzFhosrm8A;26.3;fabric;192.168.100.139:57070";

test("reconoce la invitación de 0.1.2 con la cuenta del anfitrión", () => {
  assert.deepEqual(parseWorldInvite(`${base};tecnistudio`), { version: "26.3", loader: "fabric", account: "tecnistudio" });
});

test("sigue reconociendo la de 0.1.1, sin cuenta", () => {
  assert.deepEqual(parseWorldInvite(base), { version: "26.3", loader: "fabric", account: "" });
});

test("reconoce la de 0.1.3 con relay, aunque no lleve direcciones", () => {
  assert.deepEqual(parseWorldInvite(`${base};microsoft;use1-1`), { version: "26.3", loader: "fabric", account: "microsoft" });
  assert.deepEqual(parseWorldInvite(`${base};offline;`), { version: "26.3", loader: "fabric", account: "offline" });
  const noAddrs = base.replace("192.168.100.139:57070", "");
  assert.equal(parseWorldInvite(`${noAddrs};microsoft;euc1-1`)?.account, "microsoft");
  assert.equal(parseWorldInvite(`${noAddrs};microsoft;`), null);
  assert.equal(parseWorldInvite(noAddrs), null);
});

test("rechaza lo que no es una invitación", () => {
  assert.equal(parseWorldInvite("hola"), null);
  assert.equal(parseWorldInvite(`${base};tecnistudio;use1-1;extra`), null);
  assert.equal(parseWorldInvite(`${base};<b>`), null);
});

test("sabe si un amigo ya está dentro de tu mundo", () => {
  const guests = [{ name: "Pepe_01" }, { name: "?" }];
  assert.ok(isInside(guests, "pepe_01"));
  assert.ok(isInside(guests, "Pepe_01-"));
  assert.ok(!isInside(guests, "Pepe"));
  assert.ok(!isInside(guests, "??"));
  assert.ok(!isInside([], "Pepe_01"));
});

test("al unirse se puede elegir un cliente de KeroClient de la misma versión", () => {
  const profiles = [
    { id: "p1", name: "Mi 1.8.9", minecraftVersion: "1.8.9", loader: "Vanilla", playBlock: null },
    { id: "p2", name: "Forge viejo", minecraftVersion: "1.8.9", loader: "Forge", playBlock: null },
    { id: "p3", name: "Externo", minecraftVersion: "1.8.9", loader: "Forge", playBlock: { code: "external_folder" } },
    { id: "p4", name: "Otra versión", minecraftVersion: "1.21.1", loader: "Fabric", playBlock: null },
  ];
  const clients = [
    { id: "kero-pvp-189", name: "KeroPvP 1.8.9", minecraftVersion: "1.8.9", loader: "forge" },
    { id: "kero-pvp-121", name: "KeroPvP 1.21", minecraftVersion: "1.21.1", loader: "fabric" },
  ];
  const got = joinChoices("1.8.9", "forge", profiles, clients);
  assert.deepEqual(got.map((c) => c.id), ["keroclient:kero-pvp-189", "p2", "p1"]);
  assert.deepEqual(got[0], { id: "keroclient:kero-pvp-189", name: "KeroPvP 1.8.9", loader: "forge", keroclient: true });
});

test("un cliente de otro loader va después de los perfiles del loader del anfitrión", () => {
  const profiles = [{ id: "p", name: "Fabric", minecraftVersion: "1.21.1", loader: "Fabric", playBlock: null }];
  const clients = [{ id: "c", name: "Evento", minecraftVersion: "1.21.1", loader: "NeoForge" }];
  assert.deepEqual(joinChoices("1.21.1", "fabric", profiles, clients).map((c) => c.id), ["p", "keroclient:c"]);
  assert.deepEqual(joinChoices("1.21.1", "", [], [{ ...clients[0], loader: "" }])[0].loader, "vanilla");
  assert.deepEqual(joinChoices("1.20.1", "forge", profiles, clients), []);
});
