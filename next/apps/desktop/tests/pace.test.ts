// Ritmo de llamadas a Amigos, y que `load()` no vuelva a entrar en bucle.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { CHAT_MAX, CHAT_MIN, nextBeat, nextChat, OVERVIEW_EVERY, REFRESH_MIN } from "../src/lib/pace.ts";

test("el latido se espacia sin amigos en línea y cabe en los 5 minutos de «en línea»", () => {
  assert.equal(nextBeat(2), 90_000);
  assert.equal(nextBeat(0), 150_000);
  assert.ok(nextBeat(0) * 2 <= 5 * 60_000);
});

test("el chat se espacia hasta el tope y vuelve a ir rápido con mensajes", () => {
  let t = CHAT_MIN;
  for (let i = 0; i < 20; i++) t = nextChat(t, false);
  assert.equal(t, CHAT_MAX);
  assert.equal(nextChat(t, true), CHAT_MIN);
});

test("Amigos carga sin que el efecto dependa de `data` (bucle de 0.1.1 a 0.1.3)", () => {
  const src = readFileSync(new URL("../src/views/Friends.svelte", import.meta.url), "utf8");
  assert.match(src, /untrack\(\(\) => void load\(\)\)/);
  assert.doesNotMatch(src, /^ {6}void load\(\);$/m);
});

test("pulsar Amigos muchas veces no pasa de las 10 cargas por minuto del servidor", () => {
  assert.ok(60_000 / REFRESH_MIN < 9);
});

test("con la ventana oculta no se leen ni el chat ni la lista", () => {
  const src = readFileSync(new URL("../src/views/Friends.svelte", import.meta.url), "utf8");
  assert.match(src, /visible && online && page\.visible/);
  assert.match(src, /const on = visible && page\.visible;/);
  // La lista, como mucho cada 2 minutos; el chat, nunca más de 12 por minuto.
  assert.ok(OVERVIEW_EVERY >= 120_000);
  assert.ok(60_000 / CHAT_MIN <= 12);
});
