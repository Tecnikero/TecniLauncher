// Archivos de los canales del actualizador (`LauncherUpdate/next/stable.json` y `beta.json` en
// TecniLauncher-Data), en el formato del plugin oficial de Tauri más un bloque `kero` propio.
//
// Lo usa `.github/workflows/kero-next-canales.yml` al publicar un Release:
//   node scripts/canal.mjs <release.json> <carpeta-con-los-.sig> <salida> [critica]
// `release.json` es `gh release view <tag> --json tagName,body,assets`. Escribe en <salida> el
// archivo del canal (`canal.json`) y `canales.txt` con los canales a los que va.
//
// Canal según la versión del tag: con sufijo (`next-v0.2.0-beta.1`) solo Beta; sin sufijo
// (`next-v0.2.0`) Stable y también Beta (quien está en Beta recibe las estables nuevas).
// Solo Windows (`-setup.exe`) y Linux (AppImage). macOS queda fuera hasta tener cuenta de Apple:
// allí Next abre la página de la versión.

import { readFileSync, readdirSync, writeFileSync, existsSync } from "node:fs";
import { join } from "node:path";

const REPO = "https://github.com/Tecnikero/TecniLauncher";

/** `next-v0.2.0-beta.1` → `0.2.0-beta.1`. Lanza si no es una versión válida. */
export function versionOf(tag) {
  const v = String(tag).replace(/^next-v/, "");
  if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(v)) throw new Error(`Tag no válido: ${tag}`);
  return v;
}

/** Compara versiones semver (sin metadatos `+`). Negativo si a < b. */
export function compare(a, b) {
  const split = (v) => {
    const [core, pre] = v.split("-", 2).length === 1 ? [v, null] : [v.slice(0, v.indexOf("-")), v.slice(v.indexOf("-") + 1)];
    return { nums: core.split(".").map(Number), pre: pre === null ? null : pre.split(".") };
  };
  const x = split(a);
  const y = split(b);
  for (let i = 0; i < 3; i++) if (x.nums[i] !== y.nums[i]) return x.nums[i] - y.nums[i];
  if (x.pre === null || y.pre === null) return (x.pre === null ? 1 : 0) - (y.pre === null ? 1 : 0);
  for (let i = 0; i < Math.max(x.pre.length, y.pre.length); i++) {
    const p = x.pre[i];
    const q = y.pre[i];
    if (p === undefined) return -1;
    if (q === undefined) return 1;
    const pn = /^\d+$/.test(p);
    const qn = /^\d+$/.test(q);
    if (pn && qn && Number(p) !== Number(q)) return Number(p) - Number(q);
    if (pn !== qn) return pn ? -1 : 1;
    if (p !== q) return p < q ? -1 : 1;
  }
  return 0;
}

/** Id de la clave (8 bytes, en hex) de una clave pública o una firma minisign en base64. */
export function keyId(b64) {
  const text = Buffer.from(String(b64).trim(), "base64").toString("utf8");
  const line = text.split(/\r?\n/)[1];
  if (!line) throw new Error("No es una clave ni una firma de minisign.");
  return Buffer.from(line, "base64").subarray(2, 10).toString("hex");
}

/** Canales a los que va una versión. */
export function channelsFor(version) {
  return version.includes("-") ? ["beta"] : ["stable", "beta"];
}

/** ¿Se sustituye el canal que ya publica `current` (o nada) por `next`? Nunca hacia atrás. */
export function replaces(current, next) {
  return !current || compare(next, current) > 0;
}

/** Notas: las líneas con viñeta del texto del Release (como mucho 8). */
export function notesOf(body) {
  return String(body ?? "")
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => /^[-*] /.test(l))
    .map((l) => "- " + l.slice(2).replace(/\*\*/g, "").replace(/`/g, "").trim())
    .slice(0, 8)
    .join("\n");
}

/**
 * Archivo del canal. `sigs` es `{ nombreDelAsset: contenidoDel.sig }`.
 * Lanza si falta el instalador de Windows o el AppImage, o su firma.
 */
export function buildChannel({ tagName, body, assets }, sigs, { critical = false, now = new Date() } = {}) {
  const version = versionOf(tagName);
  const names = assets.map((a) => a.name);
  const pick = (re, what) => {
    const name = names.find((n) => re.test(n));
    if (!name) throw new Error(`Falta ${what} en el Release ${tagName}.`);
    const sig = sigs[`${name}.sig`];
    if (!sig) throw new Error(`Falta la firma ${name}.sig: ¿está TAURI_SIGNING_PRIVATE_KEY en los secretos?`);
    return { url: `${REPO}/releases/download/${encodeURIComponent(tagName)}/${encodeURIComponent(name)}`, signature: sig.trim() };
  };
  const windows = pick(/_x64-setup\.exe$/, "el instalador de Windows (-setup.exe)");
  const linux = pick(/_amd64\.AppImage$/, "el AppImage de Linux");
  return {
    version,
    notes: notesOf(body),
    pub_date: now.toISOString().replace(/\.\d{3}Z$/, "Z"),
    platforms: {
      "windows-x86_64-nsis": windows,
      "linux-x86_64-appimage": linux,
    },
    kero: { critical: Boolean(critical), page: `${REPO}/releases/tag/${encodeURIComponent(tagName)}` },
  };
}

function main([releaseFile, sigDir, outDir, critical]) {
  const release = JSON.parse(readFileSync(releaseFile, "utf8"));
  const sigs = {};
  for (const f of existsSync(sigDir) ? readdirSync(sigDir) : []) {
    if (f.endsWith(".sig")) sigs[f] = readFileSync(join(sigDir, f), "utf8");
  }
  const file = buildChannel(release, sigs, {
    critical: critical === "true" || /<!--\s*critica\s*-->/i.test(release.body ?? ""),
  });
  // Firmado con otra clave: Next lo rechazaría. Mejor no publicarlo.
  const pubkey = process.env.KERO_UPDATER_PUBKEY;
  if (!pubkey) throw new Error("Falta la variable KERO_UPDATER_PUBKEY (clave pública del actualizador).");
  for (const p of Object.values(file.platforms)) {
    if (keyId(p.signature) !== keyId(pubkey)) {
      throw new Error("La firma no es de la clave KERO_UPDATER_PUBKEY: revisa que el secreto y la variable sean del mismo par.");
    }
  }
  writeFileSync(join(outDir, "canal.json"), JSON.stringify(file, null, 2) + "\n");
  writeFileSync(join(outDir, "canales.txt"), channelsFor(file.version).join("\n") + "\n");
  console.log(`Versión ${file.version} → ${channelsFor(file.version).join(", ")}`);
}

if (process.argv[1] && process.argv[1].endsWith("canal.mjs")) main(process.argv.slice(2));
