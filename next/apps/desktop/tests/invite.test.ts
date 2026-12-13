// Invitaciones a mundos en el chat: formato de 0.1.2 (con cuenta) y de 0.1.1 (sin cuenta).
import { test } from "node:test";
import assert from "node:assert/strict";
import { parseWorldInvite, isInside } from "../src/lib/invite.ts";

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
