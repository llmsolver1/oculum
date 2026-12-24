#!/usr/bin/env bun
// The small pictures of the lists: there with the names, never drawn by the render worker.
//   bun scripts/pictures.ts DIR
import { fastGpu, launch } from './browser.ts';
import { prepare, serve } from './pages.ts';

const dir = process.argv[2];
if (!dir) { console.error('usage: bun scripts/pictures.ts DIR'); process.exit(2); }
await prepare(dir);
let failed = 0;
const check = (ok: unknown, what: string) => { console.log(`${ok ? 'ok    ' : 'FAILED'} ${what}`); if (!ok) failed++; };
const LISTS = 14;

/** Counts what the page asks of the render worker besides the stage. */
function countJobs() {
  const Made = window.Worker;
  (window as any).__jobs = [];
  window.Worker = function (url: string | URL, options?: WorkerOptions) {
    const worker = new Made(url, options);
    if (options?.name !== 'OCULUM renderer') return worker;
    const post = worker.postMessage.bind(worker);
    worker.postMessage = (data: any, rest?: any) => {
      if (Array.isArray(data) && data[0] !== 'file') { const job = JSON.parse(data[0])?.Job; if (job) (window as any).__jobs.push(Object.keys(job.work)[0]); }
      return post(data, rest);
    };
    return worker;
  } as unknown as typeof Worker;
}
async function visit(net: 'none' | '4g', hold = 0) {
  const server = serve(dir, 0, net), browser = await launch();
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, serviceWorkers: 'block' });
  // A sheet that comes later than the press.
  if (hold) await context.route('**/anatomy/lists/**', async (route: any) => { await Bun.sleep(hold); await route.continue(); });
  const page = await context.newPage(), errors: string[] = [];
  page.on('pageerror', (e: Error) => errors.push(e.message.slice(0, 200)));
  await page.addInitScript(fastGpu, 20);
  await page.addInitScript(countJobs);
  await page.goto(`http://localhost:${server.port}/`);
  await page.waitForFunction(() => (window as any).__oculumRevealed, undefined, { timeout: 120_000 });
  const button = (name: string | RegExp) => page.getByRole('button', { name, exact: typeof name === 'string' }).first();
  const press = async (name: string | RegExp) => { const b = await button(name).boundingBox(); await page.mouse.click(b.x + b.width / 2, b.y + b.height / 2); };
  const sheets = () => page.evaluate(() => (window as any).__oculum?.summary?.['list-sheet']?.n ?? 0);
  return { page, press, button, sheets, errors, end: async () => { await browser.close(); server.stop(true); } };
}
type Visit = Awaited<ReturnType<typeof visit>>;
/** Presses a system and looks at every frame: when its names are there, and each picture. */
async function open(v: Visit, system: string, first: string, ms: number) {
  const cdp = await v.page.context().newCDPSession(v.page), frames: { at: number; data: string }[] = [];
  cdp.on('Page.screencastFrame', (e: any) => { frames.push({ at: e.metadata.timestamp * 1000, data: e.data }); void cdp.send('Page.screencastFrameAck', { sessionId: e.sessionId }); });
  await cdp.send('Page.startScreencast', { format: 'png', everyNthFrame: 1 });
  await Bun.sleep(300);
  const pressed = Date.now();
  await v.press(system);
  await v.page.mouse.move(900, 780);
  await Bun.sleep(ms);
  await cdp.send('Page.stopScreencast');
  const box = await v.button(first).boundingBox();
  // Compared with the last frame: the names, and the place of each of the first five pictures.
  const rows = await v.page.evaluate(async ({ list, box }: any) => {
    const canvas = new OffscreenCanvas(1280, 800), g = canvas.getContext('2d', { willReadFrequently: true })!;
    const cut = async (data: string) => {
      const image = await createImageBitmap(await (await fetch('data:image/png;base64,' + data)).blob());
      g.drawImage(image, 0, 0, 1280, 800);
      return [[box.x + 46, box.y, 110, box.height], ...[0, 1, 2, 3, 4].map(i => [box.x + 6, box.y + i * box.height, 30, box.height])].map(([x, y, w, h]) => g.getImageData(x, y, w, h).data);
    };
    const last = await cut(list.at(-1));
    const far = (a: Uint8ClampedArray, b: Uint8ClampedArray) => { let n = 0; for (let i = 0; i < a.length; i++) n += Math.abs(a[i] - b[i]); return n / a.length; };
    const blank = (d: Uint8ClampedArray) => { let max = 0; for (let i = 0; i < d.length; i += 4) max = Math.max(max, d[i] + d[i + 1] + d[i + 2]); return max < 200; };
    const out = [];
    for (const data of list) out.push((await cut(data)).map((d, i) => ({ there: far(d, last[i]) < 1.5, blank: blank(d) })));
    return out;
  }, { list: frames.map(f => f.data), box });
  const since = (i: number) => rows.findIndex((_: any, k: number) => rows.slice(k).every((r: any) => r[i].there));
  const at = (k: number) => Math.round(frames[k].at - pressed);
  await cdp.detach();
  return { names: since(0), pictures: [1, 2, 3, 4, 5].map(since), rows, at, blankAtEnd: rows.at(-1).slice(1).some((r: any) => r.blank) };
}

{
  const v = await visit('4g'), began = Date.now();
  while (await v.sheets() < LISTS && Date.now() - began < 60_000) await Bun.sleep(50);
  check(await v.sheets() === LISTS, `on 4G all ${LISTS} lists have their pictures ${((Date.now() - began) / 1000).toFixed(1)} s after the start`);
  const o = await open(v, 'Cardiovascular', 'Heart', 2500);
  check(!o.blankAtEnd, 'the opened list shows pictures');
  check(o.pictures.every(p => p <= o.names), `they are there with the first frame of the names (names ${o.at(o.names)} ms after the press, last picture ${o.at(Math.max(...o.pictures))} ms)`);
  for (const name of ['Nervous', 'Digestive']) { await v.press(/^Whole body/); await Bun.sleep(900); await v.press(name); await Bun.sleep(900); }
  const jobs: string[] = await v.page.evaluate(() => (window as any).__jobs);
  check(jobs.every(j => j === 'Warm'), `the render worker was asked for 0 pictures of lists (${jobs.filter(j => j !== 'Warm').length})`);
  check(v.errors.length === 0, `no errors ${v.errors.join(' | ')}`);
  await v.end();
}
{
  // Pressed before the sheet is there: the places stay empty, then all appear together.
  const v = await visit('none', 2000), o = await open(v, 'Cardiovascular', 'Heart', 5000);
  check(!o.blankAtEnd, 'a sheet that comes late is shown');
  check(Math.max(...o.pictures) - Math.min(...o.pictures) <= 1, `its pictures appear together (frames ${o.pictures.join(', ')}; names in frame ${o.names})`);
  check(o.names < Math.min(...o.pictures) && o.rows[o.names].slice(1).every((r: any) => r.blank), 'until then their places are empty');
  await v.end();
}
process.exit(failed ? 1 : 0);
