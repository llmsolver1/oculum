import { afterAll, expect, test } from 'bun:test';
import { mkdir, mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { dataFiles, namedFiles } from '../files.ts';

const web = join(import.meta.dir, '../../apps/web');
const made = await mkdtemp(join(tmpdir(), 'oculum-files-'));
afterAll(() => rm(made, { recursive: true, force: true }));

test('mesh guides are published with their scene, script and licence', async () => {
  const files = await dataFiles(web);
  const knee = files.filter(p => p.startsWith('packs/zoom-knee-surgery/'));
  expect(knee).toEqual(['LICENSE-SPL.txt', 'SOURCES.md', 'guide.json', 'knee.osc.gz'].map(n => `packs/zoom-knee-surgery/${n}`));
  // Every file a pack tells the app to load is there.
  const named = await namedFiles(web);
  expect(named).toContain('packs/zoom-knee-surgery/knee.osc.gz');
  expect(named.filter(p => !files.includes(p))).toEqual([]);
});

test('a new scene brings its own JSON, and what is compiled in stays out', async () => {
  for (const p of ['packs/heart/pack.json', 'packs/heart/text/en.json', 'packs/heart/heart.osc.gz', 'packs/heart/beat.json', 'packs/heart/film/manifest.json',
    'packs/plain/pack.json', 'packs/plain/skin.json', 'packs/plain/models.json', 'packs/plain/skin.mesh', 'anatomy/catalog.json', 'anatomy/x.mesh', 'anatomy/.hidden', 'src/lib.rs']) {
    await mkdir(join(made, p, '..'), { recursive: true });
    await Bun.write(join(made, p), '{}');
  }
  expect(await dataFiles(made)).toEqual(['anatomy/x.mesh', 'packs/heart/beat.json', 'packs/heart/film/manifest.json', 'packs/heart/heart.osc.gz', 'packs/plain/skin.mesh']);
});

test('only program JSON is left out of the shipped packs', async () => {
  const files = new Set(await dataFiles(web));
  const left = [...new Bun.Glob('packs/**/*.json').scanSync(web)].filter(p => !files.has(p) && !/\/(pack|models)\.json$|\/text\//.test(p)).sort();
  expect(left).toEqual(['packs/learning/legacy-progress.json', ...['fascia', 'lids', 'lymph', 'mammary', 'skin'].map(n => `packs/regional/${n}.json`)]);
});
