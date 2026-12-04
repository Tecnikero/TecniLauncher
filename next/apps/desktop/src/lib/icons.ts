// Iconos incluidos (los mismos 10 del launcher WPF). Nunca se cargan iconos remotos.
const files = import.meta.glob<string>("../assets/icons/icon*.png", {
  eager: true,
  import: "default",
  query: "?url",
});

const byIndex = new Map<number, string>();
for (const [path, url] of Object.entries(files)) {
  const m = /icon(\d+)\.png$/.exec(path);
  if (m) byIndex.set(Number(m[1]), url);
}

export function builtinIcon(index: number): string | undefined {
  return byIndex.get(index);
}
