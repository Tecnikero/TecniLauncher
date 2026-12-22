// Arma la lista de KeroClient (tecniclients.json) a partir de las recetas (recetas.json).
//
//   node armar.mjs <recetas.json> <tecniclients.json>
//
// tecniclients.json se lee (lo publicado) y se vuelve a escribir. En la receta, «Archivos» dice qué
// mods lleva cada cliente, uno por línea:
//
//   "modrinth:sodium"                        la última versión para ese Minecraft y loader
//   "modrinth:sodium@mc26.3-0.9.2-fabric"    esa versión (número o id)
//   "curseforge:238222"                      la última (hace falta KERO_CURSEFORGE_API_KEY)
//   "curseforge:238222@5101366"              ese archivo
//   "r2:tecniclient-mc26.3-1.0.4.jar"        un .jar subido suelto a R2
//
// «Version» no se pone en la receta: se conserva la publicada y sube sola (v1.0.3 -> v1.0.4) cuando
// cambian los mods, el loader o Minecraft. Cada archivo se descarga para calcular su sha256.
import { createHash } from "node:crypto";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

export const R2 = "https://pub-1f134b235eba49c2a2a60d16a2f41550.r2.dev/";
/** Los mismos servidores que admite el launcher (kero-minecraft/src/net.rs). */
const HOSTS = [new URL(R2).host, "cdn.modrinth.com", "edge.forgecdn.net", "mediafilez.forgecdn.net"];
const CF_LOADERS = { forge: 1, fabric: 4, quilt: 5, neoforge: 6 };
const UA = { "User-Agent": "modpack-tool/1.0" };

const hash = (algo, bytes) => createHash(algo).update(bytes).digest("hex");

async function get(io, url, headers = {}) {
  for (let n = 1; ; n++) {
    let r;
    try {
      r = await io.fetch(url, { headers: { ...UA, ...headers } });
    } catch (e) {
      if (n < 3) continue;
      throw new Error(`Sin conexión con ${new URL(url).host}: ${e.message}`);
    }
    if (r.ok) return r;
    if (n < 3 && (r.status === 429 || r.status >= 500)) {
      await new Promise((s) => setTimeout(s, io.wait ?? 2000 * n));
      continue;
    }
    throw new Error(r.status === 404 ? `No existe: ${url}` : `${new URL(url).host} respondió ${r.status}`);
  }
}

async function modrinth(io, c, slug, want) {
  const loader = c.Loader.toLowerCase();
  const all = await (await get(io, `https://api.modrinth.com/v2/project/${encodeURIComponent(slug)}/version`)).json();
  const mine = all.filter((v) => v.loaders.includes(loader));
  const fits = (v) => v.game_versions.includes(c.MinecraftVersion);
  let v;
  if (want) {
    const same = all.filter((x) => x.id === want).concat(mine.filter((x) => x.version_number === want));
    const best = same.filter(fits);
    const pick = best.length ? best : same;
    if (pick.length > 1 && new Set(pick.map((x) => x.id)).size > 1) {
      throw new Error(`hay varias versiones «${want}»; usa el id: ${pick.map((x) => x.id).join(", ")}`);
    }
    v = pick[0];
    if (!v) throw new Error(`no existe la versión «${want}» para ${c.Loader}`);
  } else {
    const list = mine.filter(fits).sort((a, b) => b.date_published.localeCompare(a.date_published));
    v = list.find((x) => x.version_type === "release") ?? list[0];
    if (!v) throw new Error(`no tiene versión para Minecraft ${c.MinecraftVersion} y ${c.Loader}`);
  }
  const f = v.files.find((x) => x.primary) ?? v.files[0];
  const needs = v.dependencies.filter((d) => d.dependency_type === "required" && d.project_id).map((d) => d.project_id);
  return { Nombre: f.filename, Url: f.url, sha1: f.hashes.sha1, project: v.project_id, needs };
}

async function curseforge(io, c, id, want) {
  if (!io.cfKey) throw new Error("falta la variable KERO_CURSEFORGE_API_KEY");
  const base = `https://api.curseforge.com/v1/mods/${encodeURIComponent(id)}/files`;
  const h = { "x-api-key": io.cfKey };
  let f;
  if (want) {
    f = (await (await get(io, `${base}/${encodeURIComponent(want)}`, h)).json()).data;
  } else {
    const type = CF_LOADERS[c.Loader.toLowerCase()] ?? 0;
    const url = `${base}?gameVersion=${encodeURIComponent(c.MinecraftVersion)}&modLoaderType=${type}`;
    const list = (await (await get(io, url, h)).json()).data.sort((a, b) => b.fileDate.localeCompare(a.fileDate));
    f = list.find((x) => x.releaseType === 1) ?? list[0];
    if (!f) throw new Error(`no tiene versión para Minecraft ${c.MinecraftVersion} y ${c.Loader}`);
  }
  if (!f.downloadUrl) throw new Error("su autor no permite descargarlo desde otros programas");
  return { Nombre: f.fileName, Url: f.downloadUrl, sha1: f.hashes.find((x) => x.algo === 1)?.value, needs: [] };
}

async function resolve(io, c, ref, known) {
  const m = /^(modrinth|curseforge|r2):([^@]+?)(?:@(.+))?$/.exec(ref);
  if (!m) throw new Error("no se entiende; usa modrinth:, curseforge: o r2:");
  const [, from, id, want] = m;
  let f;
  if (from === "r2") f = { Nombre: id, Url: R2 + encodeURIComponent(id), needs: [] };
  else f = await (from === "modrinth" ? modrinth : curseforge)(io, c, id, want);
  if (!/^[^./\\:*?"<>|][^/\\:*?"<>|]*\.jar$/i.test(f.Nombre)) throw new Error(`no es un .jar: ${f.Nombre}`);
  if (!HOSTS.includes(new URL(f.Url).host)) throw new Error(`el launcher no descarga de ${new URL(f.Url).host}`);
  // En Modrinth y CurseForge un archivo publicado no cambia. En R2 se puede pisar: se mira siempre.
  const old = from === "r2" ? null : known.get(f.Url);
  if (old) return { ...f, Sha256: old.Sha256, Tamano: old.Tamano };
  const bytes = Buffer.from(await (await get(io, f.Url)).arrayBuffer());
  if (f.sha1 && hash("sha1", bytes) !== f.sha1.toLowerCase()) throw new Error("la descarga llegó dañada");
  return { ...f, Sha256: hash("sha256", bytes), Tamano: bytes.length };
}

/** v1.0.3 -> v1.0.4 */
export function bump(v) {
  const m = /^(.*?)(\d+)(\D*)$/.exec(v ?? "");
  return m ? `${m[1]}${Number(m[2]) + 1}${m[3]}` : "v1.0.0";
}

const parts = (c) =>
  JSON.stringify([c.MinecraftVersion, c.Loader, c.LoaderVersion ?? "", (c.Archivos ?? []).map((f) => f.Nombre + f.Sha256).sort()]);

/** Devuelve la lista nueva y las líneas del informe. Lanza con todos los problemas juntos. */
export async function build(recipes, published, io) {
  const known = new Map(published.flatMap((c) => c.Archivos ?? []).map((f) => [f.Url, f]));
  const problems = [];
  const report = [];
  const out = [];
  for (const c of recipes) {
    if (!c.Archivos?.length) {
      out.push(c);
      continue;
    }
    const files = [];
    // De cuatro en cuatro para no saturar a Modrinth.
    for (let i = 0; i < c.Archivos.length; i += 4) {
      files.push(
        ...(await Promise.all(
          c.Archivos.slice(i, i + 4).map((ref) =>
            resolve(io, c, ref, known).catch((e) => void problems.push(`${c.Id}: ${ref}: ${e.message}`)),
          ),
        )),
      );
    }
    const ok = files.filter(Boolean);
    const names = ok.map((f) => f.Nombre.toLowerCase());
    for (const n of new Set(names.filter((n, i) => names.indexOf(n) !== i))) problems.push(`${c.Id}: ${n} está repetido`);
    const have = new Set(ok.map((f) => f.project));
    for (const f of ok) for (const d of f.needs) if (!have.has(d)) report.push(`  aviso: ${c.Id}: ${f.Nombre} pide otro mod que no está: modrinth:${d}`);
    const { Version: _, ...rest } = c;
    const made = { ...rest, Archivos: ok.map(({ Nombre, Url, Sha256, Tamano }) => ({ Nombre, Url, Sha256, Tamano })) };
    const old = published.find((p) => p.Id === c.Id);
    // La primera vez con lista de mods (antes iba en zip) no hay con qué comparar: también sube.
    made.Version = !old ? "v1.0.0" : parts(old) === parts(made) ? old.Version : bump(old.Version);
    const before = new Set((old?.Archivos ?? []).map((f) => f.Nombre));
    const now = new Set(made.Archivos.map((f) => f.Nombre));
    if (made.Version === old?.Version) report.push(`= ${c.Id} ${made.Version}: sin cambios`);
    else {
      report.push(`* ${c.Id} ${old?.Version ?? "(nuevo)"} -> ${made.Version}`);
      for (const n of now) if (!before.has(n)) report.push(`    + ${n}`);
      for (const n of before) if (!now.has(n)) report.push(`    - ${n}`);
    }
    out.push(made);
  }
  if (problems.length) throw new Error(`No se cambió nada:\n  ${problems.join("\n  ")}`);
  return { list: out, report };
}

async function main([recipes, target]) {
  if (!recipes || !target) throw new Error("Uso: node armar.mjs <recetas.json> <tecniclients.json>");
  const read = (p) => JSON.parse(readFileSync(p, "utf8").replace(/^\uFEFF/, ""));
  const { list, report } = await build(read(recipes), existsSync(target) ? read(target) : [], {
    fetch,
    cfKey: process.env.KERO_CURSEFORGE_API_KEY,
  });
  writeFileSync(target, JSON.stringify(list, null, 2) + "\n");
  console.log(report.join("\n"));
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  main(process.argv.slice(2)).catch((e) => {
    console.error(e.message);
    process.exitCode = 1;
  });
}
