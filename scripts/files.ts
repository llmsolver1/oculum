// Which files of apps/web are data: published, hashed, loaded on demand and part of the offline copy.
import { readdir } from 'node:fs/promises';
import { join, relative } from 'node:path';

/** Paths below `web`. JSON is compiled into the program, except what a mesh scene or a film loads
 * itself: a pack with a scene (`*.osc.gz`) publishes all its JSON but `pack.json` and the texts. */
export async function dataFiles(web: string): Promise<string[]> {
  const all = (await readdir(web, { recursive: true, withFileTypes: true }))
    .filter(e => e.isFile()).map(e => relative(web, join(e.parentPath, e.name)).replaceAll('\\', '/'))
    .filter(p => /^(anatomy|packs)\//.test(p) && !/(^|\/)\./.test(p));
  const pack = (p: string) => /^packs\/[^/]+\//.exec(p)?.[0] ?? '';
  const scenes = new Set(all.filter(p => p.endsWith('.osc.gz')).map(pack));
  const loaded = (p: string) => scenes.has(pack(p)) && !/^packs\/[^/]+\/(pack\.json$|models\.json$|text\/)/.test(p);
  return all.filter(p => !p.endsWith('.json') || p.endsWith('/film/manifest.json') || loaded(p)).sort();
}

/** Files that packs name for the app to load, as paths below `web`. A build without one of them
 * would have a view that never opens. A film is optional: the app looks in the list for it. */
export async function namedFiles(web: string): Promise<string[]> {
  const named = new Set<string>();
  for (const folder of await readdir(join(web, 'packs'))) {
    const file = Bun.file(join(web, 'packs', folder, 'pack.json'));
    if (!await file.exists()) continue;
    const { explore_chains = [] } = await file.json();
    for (const { mesh_scene } of explore_chains) {
      for (const name of [mesh_scene?.scene, mesh_scene?.script]) if (name) named.add(`packs/${folder}/${name}`);
    }
  }
  return [...named].sort();
}
