// Archivos de los canales Stable y Beta que publica GitHub Actions (scripts/canal.mjs).
import { test } from "node:test";
import assert from "node:assert/strict";
import { buildChannel, channelsFor, compare, keyId, notesOf, replaces, versionOf } from "../scripts/canal.mjs";

const assets = [
  { name: "KeroLauncher.Next_0.2.0_x64-setup.exe" },
  { name: "KeroLauncher.Next_0.2.0_x64_en-US.msi" },
  { name: "KeroLauncher.Next_0.2.0_amd64.AppImage" },
  { name: "KeroLauncher.Next_0.2.0_universal.dmg" },
];
const sigs = {
  "KeroLauncher.Next_0.2.0_x64-setup.exe.sig": "FIRMA-WIN\n",
  "KeroLauncher.Next_0.2.0_amd64.AppImage.sig": "FIRMA-LINUX\n",
  "KeroLauncher.Next_0.2.0_x64_en-US.msi.sig": "FIRMA-MSI\n",
};

test("la versión sale del tag y el sufijo decide el canal", () => {
  assert.equal(versionOf("next-v0.2.0"), "0.2.0");
  assert.equal(versionOf("next-v0.2.0-beta.1"), "0.2.0-beta.1");
  assert.throws(() => versionOf("next-v0.2"));
  assert.throws(() => versionOf("v1.6.3; rm -rf"));
  assert.deepEqual(channelsFor("0.2.0"), ["stable", "beta"]);
  assert.deepEqual(channelsFor("0.2.0-beta.1"), ["beta"]);
});

test("compara como semver y nunca publica hacia atrás", () => {
  assert.ok(compare("0.2.0", "0.1.9") > 0);
  assert.ok(compare("0.2.0-beta.2", "0.2.0-beta.10") < 0);
  assert.ok(compare("0.2.0-beta.3", "0.2.0") < 0);
  assert.ok(compare("1.0.0", "0.10.0") > 0);
  assert.equal(compare("0.2.0", "0.2.0"), 0);
  assert.ok(replaces(null, "0.2.0"));
  assert.ok(replaces("0.2.0-beta.3", "0.2.0"));
  // Una estable vieja no pisa una beta más nueva.
  assert.ok(!replaces("0.3.0-beta.1", "0.2.1"));
  assert.ok(!replaces("0.2.0", "0.2.0"));
});

test("solo Windows (-setup.exe) y el AppImage, con su firma", () => {
  const c = buildChannel({ tagName: "next-v0.2.0", body: "## Novedades\n- **Uno**\n* `dos`\ntexto", assets }, sigs, {
    now: new Date("2027-01-29T12:00:00.123Z"),
  });
  assert.equal(c.version, "0.2.0");
  assert.equal(c.notes, "- Uno\n- dos");
  assert.equal(c.pub_date, "2027-01-29T12:00:00Z");
  assert.deepEqual(Object.keys(c.platforms), ["windows-x86_64-nsis", "linux-x86_64-appimage"]);
  assert.equal(c.platforms["windows-x86_64-nsis"].signature, "FIRMA-WIN");
  assert.equal(
    c.platforms["linux-x86_64-appimage"].url,
    "https://github.com/Tecnikero/TecniLauncher/releases/download/next-v0.2.0/KeroLauncher.Next_0.2.0_amd64.AppImage",
  );
  assert.deepEqual(c.kero, { critical: false, page: "https://github.com/Tecnikero/TecniLauncher/releases/tag/next-v0.2.0" });
});

test("sin firma o sin instalador no se publica nada", () => {
  const release = { tagName: "next-v0.2.0", body: "", assets };
  assert.throws(() => buildChannel(release, { "KeroLauncher.Next_0.2.0_x64-setup.exe.sig": "x" }), /AppImage\.sig/);
  assert.throws(() => buildChannel({ ...release, assets: assets.slice(1) }, sigs), /Windows/);
});

test("reconoce si la firma es de la clave pública de Next", () => {
  // Par de PRUEBA, el mismo de src-tauri/src/tests.rs (no es la clave de Next).
  const pub = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDZCNzQ0RjNGN0RCRDAyRjEKUldUeEFyMTlQMDkwYTZxTFVtWldKOHpQaTdPSTlFK0V5d1N6QVZmR2hIaWRuSS9KZ2s0bEg0L2sK";
  const sig = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUeEFyMTlQMDkwYTJBOFc3K2ZnWUhSZEtnbXRUTUlCSWFJakJlQzlJQml2NWhqUGh0d3k4UjhEczJMbmJ1NXUvREJ3TUJxKzhuaDl4Y3dGMnpYSHdJMXFES2krTDhMQ3d3PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk3NDM3NzczCWZpbGU6cGFxdWV0ZS5iaW4JdmVyc2lvbjowLjkuMAp0NjJ6eGFaNnR0OXZXMDdwMjhJLzVFVHFWSFlkUXRpbU5NaFpuS3RhdTI0d3RpWlZ5dXN1bFVPQXJ5QXJuNkphUUJ1QmJCZjlhbTNiV3hodEgxeWdBZz09Cg==";
  assert.equal(keyId(pub), keyId(sig));
  assert.match(keyId(pub), /^[0-9a-f]{16}$/);
  assert.throws(() => keyId("bm8gZXMgdW5hIGNsYXZl"));
});

test("las notas son las viñetas del Release, como mucho 8", () => {
  assert.equal(notesOf(Array.from({ length: 12 }, (_, i) => `- n${i}`).join("\n")).split("\n").length, 8);
  assert.equal(notesOf(null), "");
});
