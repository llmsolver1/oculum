// Checks that every crate depends only on layers below it. `bun scripts/layers.ts`
// Each layer can be reused without the ones above it; tests and tools never end up in the app.
import { readdirSync, readFileSync, existsSync } from "node:fs";

/** From the bottom up. A crate may use its own layer and the ones listed in `uses`. */
export const LAYERS: Record<string, { crates: string[]; uses: string[] }> = {
  // What is true: numbers, texts and laws. No pictures, no files, no interface.
  facts: { crates: ["content", "core", "optics", "physiology", "vision", "pathways"], uses: [] },
  // What a thing is made of and how it moves: formats, materials, time line.
  parts: { crates: ["mesh", "scene", "material"], uses: [] },
  // Makes parts from open data, ahead of time.
  makers: { crates: ["bake", "import", "first", "unpack"], uses: ["facts", "parts"] },
  // Turns parts into pictures.
  drawers: { crates: ["soft", "stage"], uses: ["parts"] },
  // Finds flaws in parts and pictures. Nothing may depend on a judge.
  judges: { crates: ["inspect", "look", "preview", "wgslcheck"], uses: ["facts", "parts", "drawers"] },
  // What people use.
  app: { crates: [""], uses: ["facts", "parts", "drawers"] },
  // Tools stand above everything: nothing depends on them.
  tools: { crates: ["serve", "ajika", "lists"], uses: ["facts", "parts", "drawers"] },
};

const short = (name: string) => name.replace(/^oculum-?/, "");
const layerOf = (name: string) => Object.keys(LAYERS).find(l => LAYERS[l]!.crates.includes(short(name)));

/** The crates of ours that a manifest uses in the finished program (not only for tests). */
export function uses(manifest: string): string[] {
  const found = new Set<string>();
  let section = "";
  for (const line of manifest.split("\n")) {
    const head = line.match(/^\s*\[(.+?)\]/);
    if (head) {
      section = head[1]!;
      const table = section.match(/(?:^|\.)dependencies\.(oculum[\w-]*)$/);
      if (table) found.add(table[1]!);
      continue;
    }
    const name = line.match(/^\s*(oculum[\w-]*)\s*(?:\.|=)/);
    if (name && /(?:^|\.)dependencies$/.test(section)) found.add(name[1]!);
  }
  return [...found].sort();
}

/** What is wrong with a set of crates, as sentences. */
export function problems(crates: Record<string, string>): string[] {
  const out: string[] = [];
  for (const [name, manifest] of Object.entries(crates)) {
    const layer = layerOf(name);
    if (!layer) {
      out.push(`${name} has no layer: add it to LAYERS in scripts/layers.ts`);
      continue;
    }
    for (const used of uses(manifest)) {
      const below = layerOf(used);
      if (below && below !== layer && !LAYERS[layer]!.uses.includes(below))
        out.push(`${name} (${layer}) must not use ${used} (${below})`);
    }
  }
  return out;
}

export function read(root: string): Record<string, string> {
  const dir = `${root}/crates`;
  return Object.fromEntries(
    readdirSync(dir)
      .filter(c => c.startsWith("oculum") && existsSync(`${dir}/${c}/Cargo.toml`))
      .map(c => [c, readFileSync(`${dir}/${c}/Cargo.toml`, "utf8")]),
  );
}

if (import.meta.main) {
  const wrong = problems(read(process.argv[2] ?? `${import.meta.dir}/..`));
  wrong.forEach(w => console.error(w));
  console.log(wrong.length ? `${wrong.length} problems` : "layers are in order");
  process.exit(wrong.length ? 1 : 0);
}
