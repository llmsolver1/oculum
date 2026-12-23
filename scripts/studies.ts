#!/usr/bin/env bun
// Opens every CT, MRI, X-ray, cryosection and historical plate as a reader does and reports how
// long the interface was blocked while it opened.
//   bun scripts/studies.ts DIR [--limit 50] [--screen desktop|phone] [--only ct,mri] [--shots FOLDER]
// Expected studies come from the Rust catalogues, not from what the site happens to show.
import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { fastGpu, launch } from './browser.ts';
import { prepare, serve } from './pages.ts';

const { values: opt, positionals: [dir] } = parseArgs({ allowPositionals: true, options: {
  limit: { type: 'string', default: '0' }, only: { type: 'string' }, shots: { type: 'string' }, port: { type: 'string', default: '5483' },
} });
if (!dir) { console.error('usage: bun scripts/studies.ts DIR [--limit 50] [--only ct,mri,xray,exams,sections,plates] [--shots FOLDER]'); process.exit(2); }
const source = async (name: string) => Bun.file(join(import.meta.dir, `../crates/oculum/src/body/${name}.rs`)).text();
const all = (text: string, pattern: RegExp) => [...text.matchAll(pattern)].map(m => m.slice(1));
const ct = all(await source('volumes/points'), /title:\s*"([^"]+)"/g).map(([title]) => title);
const mri = all(await source('scans'), /name:\s*"([^"]+)"[^}]*?landmarks:/g).map(([name]) => name);
const xray = all(await source('radiograph/collection'), /region:\s*"([^"]+)",\s*projection:\s*"([^"]+)"/g);
const sections = all(await source('sections/plates'), /region:\s*"([^"]+)"/g).map(([region]) => region);
const plates = all(await source('archive/catalog'), /plate!\(\s*(\d+)/g).map(([number]) => number);

await prepare(dir);
const server = serve(dir, Number(opt.port), 'none');
const browser = await launch();
// Tall, so that every row of the menus can be pressed without scrolling.
const view = { width: 1200, height: 1300 };
const page = await browser.newPage({ viewport: view, serviceWorkers: 'block' });
page.setDefaultTimeout(30000);
const errors: string[] = [];
page.on('pageerror', (e: Error) => errors.push(e.message.slice(0, 300)));
await page.addInitScript(fastGpu, 20);
await page.addInitScript(() => {
  (window as any).__long = [];
  new PerformanceObserver(l => { for (const e of l.getEntries()) (window as any).__long.push([Math.round(e.startTime), Math.round(e.duration)]); }).observe({ entryTypes: ['longtask'] });
});
await page.goto(`http://localhost:${opt.port}/`);
await page.waitForFunction(() => (window as any).__oculum?.firstBodyMs > 0 && !document.getElementById('boot'), undefined, { timeout: 90000 });
await page.waitForTimeout(2500);

const button = (name: string | RegExp) => page.getByRole('button', { name, exact: typeof name === 'string' }).first();
async function click(target: any) {
  const locator = typeof target === 'string' || target instanceof RegExp ? button(target) : target;
  await locator.waitFor({ state: 'attached' });
  const box = await locator.boundingBox();
  if (!box) throw new Error(`no position: ${target}`);
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
}
/** Chooses a row of the region list. The last ones are below its edge. */
async function region(title: string) {
  const row = page.getByText(title).first();
  await row.waitFor({ state: 'attached' });
  await page.mouse.move(view.width / 2, view.height / 2);
  await page.mouse.wheel(0, ct.indexOf(title) > ct.length / 2 ? 2000 : -2000);
  await page.waitForTimeout(400);
  await click(row);
}
type Row = { study: string; longest: number; total: number };
const rows: Row[] = [];
/** Runs one step and records the tasks over 50 ms until the page has been quiet for a while. */
async function step(study: string, act: () => Promise<void>, ready: () => Promise<unknown>) {
  await page.evaluate(() => { (window as any).__long = []; });
  try {
    await act();
    await ready();
    await page.waitForTimeout(700);
  } catch (error) {
    errors.push(`${study}: ${(error as Error).message.slice(0, 160)}`);
    return;
  }
  const long: [number, number][] = await page.evaluate(() => (window as any).__long);
  rows.push({ study, longest: Math.max(0, ...long.map(l => l[1])), total: long.reduce((n, l) => n + l[1], 0) });
  if (opt.shots) {
    await mkdir(opt.shots, { recursive: true });
    await page.screenshot({ path: join(opt.shots, `${study.toLowerCase().replace(/[^a-z0-9]+/g, '-')}.png`) });
  }
}
const want = (group: string) => !opt.only || opt.only.split(',').includes(group);
const text = (label: string | RegExp) => page.getByText(label, { exact: typeof label === 'string' }).first();
const slider = (name: string | RegExp) => page.getByRole('slider', { name }).first().waitFor({ state: 'attached' });

try {
  await click('More options');
  await click(/^Explore journeys/);
  await click(/^Imaging/);
  await button('CT').waitFor({ state: 'attached' });
  if (want('ct')) {
    await step(`CT first: ${ct[1]}`, () => click('CT'), () => slider('Slice'));
    for (const title of ct) {
      await step(`CT ${title}`, async () => { await click(/^CT · .*▾$/); await region(title); }, async () => { await page.waitForTimeout(150); await slider('Slice'); });
    }
  }
  if (want('mri')) {
    await step('MRI first', () => click('MRI'), () => slider(/MRI slice/));
    for (const name of mri) await step(`MRI ${name}`, () => click(name), () => slider(/MRI slice/));
  }
  if (want('xray')) {
    await step('X-ray first', () => click('Chest X-ray'), () => text(/radiograph/).waitFor({ state: 'attached' }));
    let last = '';
    for (const [region, projection] of xray) {
      await step(`X-ray ${region} ${projection}`, () => click(region === last ? projection : region), () => page.waitForTimeout(250));
      last = region;
    }
  }
  if (want('exams')) {
    await step('Exam first', () => click('Normal exams'), () => page.waitForTimeout(400));
    for (const plane of ['Coronal', 'Sagittal', 'Axial']) await step(`Exam ${plane}`, () => click(plane), () => page.waitForTimeout(400));
  }
  if (want('sections')) {
    await step('Cryosection first', () => click('Real sections'), () => button(sections[1]).waitFor({ state: 'attached' }));
    for (const region of sections) await step(`Cryosection ${region}`, () => click(region), () => page.waitForTimeout(400));
  }
  if (want('plates')) {
    await click('Other');
    await click('Dissection · historical atlas');
    await step('Plate first', () => click(page.getByText(new RegExp(`FIG\\. ${plates[0]}\\b`)).first()), () => text(`1 / ${plates.length}`).waitFor({ state: 'attached' }));
    for (let i = 2; i <= 6; i++) await step(`Plate ${i}`, () => click('→'), () => text(`${i} / ${plates.length}`).waitFor({ state: 'attached' }));
  }
} catch (error) {
  const names: string[] = await page.getByRole('button').evaluateAll((all: Element[]) => all.map(b => b.getAttribute('aria-label') || b.textContent || '')).catch(() => []);
  errors.push(`${(error as Error).message.slice(0, 200)}\n  buttons: ${names.filter(Boolean).join(' | ').slice(0, 900)}`);
}
if (opt.shots) await mkdir(opt.shots, { recursive: true });
if (errors.length && opt.shots) await page.screenshot({ path: join(opt.shots, 'last.png') }).catch(() => {});
await browser.close();
server.stop(true);
rows.sort((a, b) => b.longest - a.longest);
for (const r of rows) console.log(`${String(r.longest).padStart(5)} ms longest ${String(r.total).padStart(5)} ms in all  ${r.study}`);
const limit = Number(opt.limit);
const slow = limit ? rows.filter(r => r.longest > limit) : [];
console.log(`${rows.length} studies opened, ${rows.filter(r => r.longest > 50).length} with a task over 50 ms, ${errors.length} errors`);
for (const e of errors) console.error(`  ${e}`);
process.exit(slow.length || errors.length ? 1 : 0);
