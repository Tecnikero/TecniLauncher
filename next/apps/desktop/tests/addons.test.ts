import { test } from "node:test";
import assert from "node:assert/strict";
import { installFrom, mergeHits, modKey } from "../src/lib/addons.ts";
import type { AddonHit } from "../src/lib/types.ts";

const hit = (projectId: string, title: string, downloads: number): AddonHit => ({
  projectId,
  slug: projectId,
  title,
  description: "",
  author: "a",
  iconUrl: null,
  downloads,
  categories: [],
});

test("el mismo mod de las dos fuentes sale en una sola tarjeta", () => {
  assert.equal(modKey("Sodium Extra!"), "sodiumextra");
  const list = mergeHits([], [hit("AANobbMI", "Sodium", 100), hit("x", "Solo MR", 5)], [hit("394468", "sodium", 300), hit("9", "Solo CF", 50)]);
  assert.equal(list.length, 3);
  const s = list.find((h) => h.key === "sodium")!;
  assert.equal(s.modrinth, "AANobbMI");
  assert.equal(s.curseforge, "394468");
  assert.equal(s.downloads, 300);
  // Página siguiente: no se repite lo ya mostrado.
  const more = mergeHits(list, [hit("AANobbMI", "Sodium", 100)], [hit("394468", "Sodium", 300)]);
  assert.equal(more.length, 3);
});

test("se instala desde la fuente preferida si está en las dos", () => {
  const [both] = mergeHits([], [hit("m", "Iris", 1)], [hit("c", "Iris", 1)]);
  assert.deepEqual(installFrom(both, "modrinth"), { source: "modrinth", projectId: "m" });
  assert.deepEqual(installFrom(both, "curseforge"), { source: "curseforge", projectId: "c" });
  const [onlyCf] = mergeHits([], [], [hit("c2", "Solo", 1)]);
  assert.deepEqual(installFrom(onlyCf, "modrinth"), { source: "curseforge", projectId: "c2" });
});
