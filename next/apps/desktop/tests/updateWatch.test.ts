import { test } from "node:test";
import assert from "node:assert/strict";
import { watchUpdates } from "../src/lib/updateWatch.ts";

const settle = async () => { await Promise.resolve(); await Promise.resolve(); };

test("reintenta fallos con espera creciente y avisa de una actualización no crítica", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  let calls = 0;
  const notices: string[] = [];
  const stop = watchUpdates(async () => {
    if (++calls < 3) throw new Error("sin conexión");
    return { version: "0.1.9", critical: false };
  }, (u) => notices.push(u.version));
  t.after(stop);
  await settle();
  t.mock.timers.tick(29_999);
  assert.equal(calls, 1);
  t.mock.timers.tick(1);
  await settle();
  assert.equal(calls, 2);
  t.mock.timers.tick(59_999);
  assert.equal(calls, 2);
  t.mock.timers.tick(1);
  await settle();
  assert.deepEqual(notices, ["0.1.9"]);
  t.mock.timers.tick(3_600_000);
  assert.equal(calls, 3);
});

test("sin actualización comprueba a los 30 minutos y reinicia la espera tras recuperarse", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  let calls = 0;
  const stop = watchUpdates(async () => {
    calls++;
    if (calls === 2 || calls === 4) return null;
    throw new Error("red");
  }, () => assert.fail("no hay actualización"));
  t.after(stop);
  await settle();
  t.mock.timers.tick(30_000);
  await settle();
  t.mock.timers.tick(1_799_999);
  assert.equal(calls, 2);
  t.mock.timers.tick(1);
  await settle();
  assert.equal(calls, 3);
  t.mock.timers.tick(30_000);
  await settle();
  assert.equal(calls, 4);
  stop();
  t.mock.timers.tick(3_600_000);
  assert.equal(calls, 4);
});

test("limita la espera a cinco minutos durante una caída prolongada", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  let calls = 0;
  const stop = watchUpdates(async () => { calls++; throw new Error("red"); }, () => {});
  t.after(stop);
  await settle();
  for (const delay of [30_000, 60_000, 120_000, 240_000, 300_000, 300_000]) {
    const before = calls;
    t.mock.timers.tick(delay - 1);
    assert.equal(calls, before);
    t.mock.timers.tick(1);
    await settle();
    assert.equal(calls, before + 1);
  }
});

test("no solapa consultas ni muestra resultados después de desmontar", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  let resolve!: (v: string) => void;
  let calls = 0;
  const stop = watchUpdates(() => {
    calls++;
    return new Promise<string>((done) => { resolve = done; });
  }, () => assert.fail("aviso después de desmontar"));
  t.mock.timers.tick(3_600_000);
  assert.equal(calls, 1);
  stop();
  resolve("0.1.9");
  await settle();
  t.mock.timers.tick(3_600_000);
  assert.equal(calls, 1);
});
