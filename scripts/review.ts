#!/usr/bin/env bun
// Saves a picture of every scene of the review build (scripts/web.sh dev --features review).
import fs from 'node:fs';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { parseArgs } from 'node:util';
import { launch } from './browser.ts';

const { values: opt } = parseArgs({ options: {
  ...Object.fromEntries(['url', 'out', 'group', 'match', 'indices', 'width', 'height', 'timeout']
    .map(name => [name, { type: 'string' }])),
  ...Object.fromEntries(['list', 'failed', 'resume', 'png', 'help']
    .map(name => [name, { type: 'boolean' }])),
} });
if (opt.help) {
  console.log(`bun scripts/review.ts [--url http://localhost:5199/] [--out .tmp/review]
  --list                 print the build's zero-based scene index without capturing
  --group systems,plates filter by manifest groups
  --match REGEX          filter scene titles (case insensitive)
  --indices 0,7,10-14    capture specific indices, merging into existing results
  --failed               retry failed captures in the same output directory
  --resume               retry failed, missing and unfinished captures
  --width 1024 --height 640 --timeout 60000 --png (default JPEG)
PLAYWRIGHT_CORE and CHROME choose another library or browser.`);
  process.exit(0);
}
const url = opt.url ?? 'http://localhost:5199/';
const out = opt.out ?? '.tmp/review';
const file = path.join(out, 'results.json');
type Scene = { index: number; group: string; title: string; status?: string; error?: string | null; screenshot?: string; ms?: number; gpu?: any; sha256?: string };
const viewport = { width: Number(opt.width ?? 1024), height: Number(opt.height ?? 640) };
const timeout = Number(opt.timeout ?? 60000);
const match = opt.match && new RegExp(opt.match, 'i');
const groups = opt.group?.split(',');
const ranges = opt.indices?.split(',').map((range: string) => {
  if (!/^\d+(-\d+)?$/.test(range)) throw Error(`Invalid index range: ${range}`);
  const [a, b = a] = range.split('-').map(Number);
  return [a, b];
});
const merge = opt.failed || opt.resume || groups || match || ranges;
const prior = merge && fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')) : null;
if (opt.failed && !prior) throw Error(`No results to retry: ${file}`);
const browser = await launch();

async function open() {
  const page = await browser.newPage({ viewport, deviceScaleFactor: 1, serviceWorkers: 'block' });
  page.setDefaultTimeout(timeout);
  page.on('pageerror', (e: Error) => console.error('page:', e.message.slice(0, 400)));
  await page.goto(url, { waitUntil: 'domcontentloaded' });
  await page.waitForFunction(() => (window as any).__reviewManifest || (window as any).__reviewBootError);
  const manifest: Scene[] = await page.evaluate(() => {
    if ((window as any).__reviewBootError) throw Error((window as any).__reviewBootError);
    return JSON.parse((window as any).__reviewManifest);
  });
  return { page, manifest };
}

async function capture(page: any, scene: Scene): Promise<Scene> {
  const { index, group, title } = scene;
  await page.evaluate((i: number) => {
    (window as any).__reviewResult = null;
    (window as any).__reviewCommand = i;
  }, index);
  await page.waitForFunction((i: number) => (window as any).__reviewResult &&
    JSON.parse((window as any).__reviewResult).index === i, index);
  // Rust publishes during view construction; let Rune submit and Chrome present.
  await page.waitForFunction(() => new Promise(resolve =>
    requestAnimationFrame(() => requestAnimationFrame(() => resolve(true)))));
  const gpu = await page.evaluate(() => JSON.parse((window as any).__reviewResult));
  const slug = title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
  const screenshot = `${String(index).padStart(4, '0')}-${group}-${slug}.${opt.png ? 'png' : 'jpg'}`;
  const image = await page.screenshot(opt.png ? { type: 'png' } : { type: 'jpeg', quality: 92 });
  fs.writeFileSync(path.join(out, screenshot), image);
  const sha256 = createHash('sha256').update(image).digest('hex');
  const error = gpu.error || (!gpu.pixels || !gpu.ids?.length ? 'blank GPU ID buffer' : null);
  return { ...scene, status: error ? 'failed' : 'passed', error, gpu, screenshot, sha256 };
}

async function sweep() {
  let { page, manifest } = await open();
  const counts: Record<string, number> = {};
  for (const { group } of manifest) counts[group] = (counts[group] ?? 0) + 1;
  console.error(`${manifest.length} scenes`, counts);
  if (opt.list) {
    console.log(JSON.stringify(manifest, null, 2));
    return;
  }
  if (counts.systems !== 193 || counts.movements !== 105 || counts.skeleton !== 32) {
    throw Error('Unexpected review coverage; check --list against the scene menus');
  }
  if (prior && (prior.url !== url || prior.viewport.width !== viewport.width ||
      prior.viewport.height !== viewport.height ||
      prior.scenes.length !== manifest.length || manifest.some(({ index, title, group }) =>
        prior.scenes[index]?.title !== title || prior.scenes[index]?.group !== group))) {
    throw Error('Manifest, URL or viewport changed; use a fresh --out directory');
  }
  fs.mkdirSync(out, { recursive: true });
  const scenes: Scene[] = prior?.scenes ?? manifest.map(s => ({ ...s, status: 'pending' }));
  const selected = manifest.filter(({ index, group, title }) =>
    (!groups || groups.includes(group)) && (!match || match.test(title)) &&
    (!ranges || ranges.some(([a, b]) => a <= index && index <= b)));
  if (!selected.length) throw Error('No matching scenes');
  const queue = selected.filter(({ index }) => {
    const row = scenes[index];
    if (opt.failed) return row.status === 'failed';
    return !opt.resume || row.status !== 'passed' || !fs.existsSync(path.join(out, row.screenshot!));
  });
  function save() {
    const failed = scenes.filter(s => s.status === 'failed').map(s => s.index);
    const passed = scenes.filter(s => s.status === 'passed').length;
    const pending = scenes.length - passed - failed.length;
    const report = { url, viewport, counts, passed, pending, failed, scenes };
    fs.writeFileSync(file + '.tmp', JSON.stringify(report) + '\n');
    fs.renameSync(file + '.tmp', file);
    return report;
  }
  save();
  for (const [n, scene] of queue.entries()) {
    const { index, title } = scene;
    const start = Date.now();
    try {
      if (!page) {
        const fresh = await open();
        if (JSON.stringify(fresh.manifest) !== JSON.stringify(manifest)) throw Error('Manifest changed');
        page = fresh.page;
      }
      scenes[index] = await capture(page, scene);
    } catch (e) {
      scenes[index] = { ...scene, status: 'failed', error: (e as Error).message.slice(0, 600) };
      // Discard any late reply from the timed-out command before advancing.
      if (!page) { save(); throw e; }
      await page.close().catch(() => {});
      page = null;
    }
    const row = scenes[index];
    row.ms = Date.now() - start;
    save();
    console.log(`${n + 1}/${queue.length} #${index} ${title}: ${row.error ?? `${row.gpu?.pixels} px`} (${row.ms} ms)`);
  }
  const { passed, pending, failed } = save();
  console.log(`${file}: ${passed} passed, ${pending} pending, ${failed.length} failed`, failed);
  if (failed.length) process.exitCode = 1;
}

try {
  await sweep();
} finally {
  await browser.close();
}
