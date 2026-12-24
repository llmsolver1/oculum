#!/usr/bin/env bun
// What the site downloads without being asked, on a normal and on a metered connection, and the
// offline copy: only after a press, complete, and usable without a connection.
//   bun scripts/downloads.ts DIR
import { fastGpu, launch } from './browser.ts';
import { prepare, serve } from './pages.ts';

const dir = process.argv[2];
if (!dir) { console.error('usage: bun scripts/downloads.ts DIR'); process.exit(2); }
await prepare(dir);
const PORT = 5484, AHEAD = 64_000_000;
let failed = 0;
const check = (ok: unknown, what: string) => { console.log(`${ok ? 'ok    ' : 'FAILED'} ${what}`); if (!ok) failed++; };
const mb = (n: number) => `${(n / 1e6).toFixed(1)} MB`;
const build = (await Bun.file(`${dir}/version.json`).json()).build as string;
const files = (await Bun.file(`${dir}/b/${build}/files.json`).json()).files as Record<string, [string, number]>;
type Row = { path: string; bytes: number };
const data = (rows: Row[]) => rows.filter(r => /^(anatomy|packs)\//.test(r.path));
const sum = (rows: Row[]) => rows.reduce((n, r) => n + r.bytes, 0);
const server = serve(dir, PORT, 'none');
const log = async (): Promise<Row[]> => (await fetch(`http://127.0.0.1:${PORT}/__log`)).json() as Promise<Row[]>;

/** Opens the site, in a window that shows the whole menu, and waits until downloads have been quiet for a while. */
async function visit(connection: object | null) {
  const browser = await launch(), context = await browser.newContext({ viewport: { width: 1000, height: 1300 }, reducedMotion: 'reduce' });
  const page = await context.newPage();
  await page.addInitScript(fastGpu, 20);
  if (connection) await page.addInitScript((c: object) => Object.defineProperty(navigator, 'connection', { get: () => c }), connection);
  await log();
  await page.goto(`http://localhost:${PORT}/`);
  await page.waitForFunction(() => (window as any).__oculum?.frames > 0 && !document.getElementById('boot'), undefined, { timeout: 300000 });
  const rows: Row[] = [];
  for (let quiet = 0; quiet < 6 && rows.length < 400;) {
    await Bun.sleep(2000);
    const more = await log();
    rows.push(...more);
    quiet = data(more).length ? 0 : quiet + 1;
  }
  return { browser, page, rows };
}
async function press(page: any, name: string | RegExp) {
  const button = page.getByRole('button', { name, exact: typeof name === 'string' }).first();
  await button.waitFor({ state: 'attached', timeout: 120000 });
  const box = await button.boundingBox();
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
}
const there = (page: any, name: string, timeout: number) =>
  page.getByRole('button', { name, exact: true }).first().waitFor({ state: 'attached', timeout }).then(() => true, () => false);

{
  const { browser, page, rows } = await visit({ type: 'cellular', effectiveType: '4g', saveData: false });
  const extra = data(rows).map(r => r.path).filter(p => !p.includes('survey-') && !p.startsWith('anatomy/lists/'));
  const lists = data(rows).filter(r => r.path.startsWith('anatomy/lists/'));
  check(lists.length > 0 && lists.every(r => r.path.endsWith('-male.avif')) && sum(lists) <= 300_000, `the small pictures of the open body's lists: ${lists.length} files, ${(sum(lists) / 1000).toFixed(0)} KB`);
  check(extra.length === 0, `on a metered connection nothing else is loaded ahead but the simplified models${extra.length ? `: ${extra.join(', ')}` : ''}`);
  await browser.close();
}

const { browser, page, rows } = await visit(null);
const ahead = data(rows), scenes = ahead.filter(r => r.path.endsWith('.osc.gz'));
console.log(`       ${ahead.length} files, ${mb(sum(ahead))} in the background of the first view`);
check(sum(ahead) > 0 && sum(ahead) <= AHEAD + 6_000_000, 'a normal connection loads ahead, but not everything');
check(scenes.length === 0, 'no guide scene is loaded with the first view');
const twice = ahead.filter((r, i) => r.bytes > 0 && ahead.findIndex(o => o.path === r.path) !== i).map(r => r.path);
check(twice.length === 0, `no data file is loaded twice${twice.length ? `: ${twice.join(', ')}` : ''}`);

await press(page, 'More options');
await press(page, /^Offline copy/);
check(await there(page, 'Save for offline use', 120000), 'the offline copy is offered and has not started');
await log();
await press(page, 'Save for offline use');
check(await there(page, 'Cancel', 120000), 'it can be cancelled');
await Bun.sleep(1500);
await press(page, 'Cancel');
check(await there(page, 'Save for offline use', 120000), 'cancelling stops it');
await Bun.sleep(3000);
await log();
await Bun.sleep(3000);
check(data(await log()).filter(r => !ahead.some(a => a.path === r.path)).length < 4, 'and no further files arrive');
await press(page, 'Save for offline use');
const began = Date.now();
check(await there(page, 'Check the files', 1200000), `the copy completes (${((Date.now() - began) / 1000).toFixed(0)} s here)`);

// Every file of the build, except the copy of the program this browser does not use.
const kept: string[] = await page.evaluate(async () => {
  const out: string[] = [];
  for (const name of await caches.keys()) for (const r of await (await caches.open(name)).keys()) out.push(new URL(r.url).searchParams.get('sha256') ?? '');
  return out;
});
const have = new Set(kept), lacking = Object.entries(files).filter(([path, [sha]]) => !path.startsWith('app_bg.wasm') && !have.has(sha)).map(([path]) => path);
check(lacking.length === 0, `it holds all ${Object.keys(files).length} files, ${mb(Object.values(files).reduce((n, f) => n + f[1], 0))}${lacking.length ? `; missing: ${lacking.slice(0, 5).join(', ')}` : ''}`);
server.stop(true);
const offline: number[] = await page.evaluate(async (list: [string, string][]) => Promise.all(list.map(async ([path, sha]) => {
  const r = await fetch(`${path}?v=${encodeURIComponent(sha)}`).catch(() => null);
  return r?.ok ? (await r.arrayBuffer()).byteLength : 0;
})), Object.entries(files).filter(([p]) => p.startsWith('packs/zoom-knee-surgery/')).map(([p, f]) => [p, f[0]]));
check(offline.length >= 4 && offline.every(n => n > 0), `without a connection the knee guide's ${offline.length} files are there, licence included`);
await page.reload();
check(await page.waitForFunction(() => (window as any).__oculum?.frames > 0, undefined, { timeout: 120000 }).then(() => true, () => false), 'and the atlas opens');
await browser.close();
process.exit(failed ? 1 : 0);
