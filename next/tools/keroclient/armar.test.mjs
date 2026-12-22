// node --test next/tools/keroclient
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { test } from "node:test";
import { build, bump, R2 } from "./armar.mjs";

const sha = (a, b) => createHash(a).update(b).digest("hex");
const mr = (id, number, date, body, extra = {}) => ({
  id, project_id: "PSOD", version_number: number, version_type: "release", date_published: date,
  loaders: ["fabric"], game_versions: ["26.3"], dependencies: [],
  files: [{ primary: true, filename: `sodium-${number}.jar`, url: `https://cdn.modrinth.com/${id}.jar`, hashes: { sha1: sha("sha1", body) } }],
  ...extra,
});

function fake(web) {
  const calls = [];
  return {
    calls, wait: 0, cfKey: "clave-de-prueba",
    fetch: async (url) => {
      calls.push(url);
      const b = web[url];
      return b === undefined ? new Response("", { status: 404 }) : new Response(typeof b === "string" ? b : JSON.stringify(b));
    },
  };
}
const SODIUM = "https://api.modrinth.com/v2/project/sodium/version";
const web = () => ({
  [SODIUM]: [
    mr("v3", "0.9.3", "2026-12-03", "beta", { version_type: "beta" }),
    mr("v1", "0.9.1", "2026-12-01", "uno"),
    mr("v2", "0.9.2", "2026-12-02", "dos"),
    mr("vx", "0.9.9", "2026-12-09", "forge", { loaders: ["forge"] }),
  ],
  "https://cdn.modrinth.com/v1.jar": "uno",
  "https://cdn.modrinth.com/v2.jar": "dos",
  [`${R2}kero-1.jar`]: "kero1",
  [`${R2}kero-2.jar`]: "kero2",
});
const receta = (...a) => [{ Id: "pvp", Name: "KeroPvP", Loader: "Fabric", MinecraftVersion: "26.3", ModpackUrl: "zip-viejo", Sha256: "x", Archivos: a }];
const publicado = [{ Id: "pvp", Version: "v1.0.3", Loader: "Fabric", MinecraftVersion: "26.3" }];

test("elige la última estable y sube la versión solo si algo cambia", async () => {
  const a = await build(receta("modrinth:sodium", "r2:kero-1.jar"), publicado, fake(web()));
  assert.equal(a.list[0].Version, "v1.0.4");
  assert.equal(a.list[0].ModpackUrl, "zip-viejo", "los launchers viejos siguen teniendo su zip");
  assert.deepEqual(a.list[0].Archivos[0], { Nombre: "sodium-0.9.2.jar", Url: "https://cdn.modrinth.com/v2.jar", Sha256: sha("sha256", "dos"), Tamano: 3 });
  const io = fake(web());
  const b = await build(receta("modrinth:sodium", "r2:kero-1.jar"), a.list, io);
  assert.equal(b.list[0].Version, "v1.0.4");
  assert.ok(!io.calls.includes("https://cdn.modrinth.com/v2.jar"), "lo ya publicado no se vuelve a bajar");
  const c = await build(receta("modrinth:sodium", "r2:kero-2.jar"), a.list, fake(web()));
  assert.equal(c.list[0].Version, "v1.0.5");
  assert.match(c.report.join("\n"), /\+ kero-2\.jar[\s\S]*- kero-1\.jar/);
});

test("versión fija por número o por id", async () => {
  for (const v of ["0.9.1", "v1"]) {
    const { list } = await build(receta(`modrinth:sodium@${v}`), publicado, fake(web()));
    assert.equal(list[0].Archivos[0].Nombre, "sodium-0.9.1.jar");
  }
});

test("CurseForge: usa el archivo y avisa si está bloqueado", async () => {
  const f = { fileName: "x.jar", downloadUrl: "https://edge.forgecdn.net/x.jar", hashes: [{ algo: 1, value: sha("sha1", "cf") }] };
  const w = { "https://api.curseforge.com/v1/mods/1/files/2": { data: f }, "https://edge.forgecdn.net/x.jar": "cf" };
  assert.equal((await build(receta("curseforge:1@2"), publicado, fake(w))).list[0].Archivos[0].Sha256, sha("sha256", "cf"));
  w["https://api.curseforge.com/v1/mods/1/files/2"] = { data: { ...f, downloadUrl: null } };
  await assert.rejects(build(receta("curseforge:1@2"), publicado, fake(w)), /no permite descargarlo/);
});

test("junta todos los problemas y no publica a medias", async () => {
  const w = web();
  w["https://cdn.modrinth.com/v2.jar"] = "dañado";
  await assert.rejects(
    build(receta("modrinth:sodium", "r2:no-esta.jar", "sodium", "r2:../x.jar"), publicado, fake(w)),
    (e) => /dañada/.test(e.message) && /No existe/.test(e.message) && /no se entiende/.test(e.message) && /no es un \.jar/.test(e.message),
  );
});

test("avisa si falta una dependencia", async () => {
  const w = web();
  w[SODIUM] = [mr("v1", "0.9.1", "2026-12-01", "uno", { dependencies: [{ dependency_type: "required", project_id: "PFAB" }] })];
  assert.match((await build(receta("modrinth:sodium"), publicado, fake(w))).report.join("\n"), /modrinth:PFAB/);
});

test("subir el número", () => {
  assert.equal(bump("v1.0.3"), "v1.0.4");
  assert.equal(bump("v1.0.9"), "v1.0.10");
});
