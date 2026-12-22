#!/usr/bin/env bun
// Opens a built site as a first visit and measures what a reader waits for.
//   bun scripts/startup.ts DIR [--net 4g,slow4g] [--screen desktop,phone] [--gpu none,fast,real] [--runs 3]
//   bun scripts/startup.ts DIR --smoke     check that the site starts and reacts, for CI
//
// first picture  a body is on the screen, taken from recorded screen images, not from the DOM
// turn           dragging changes the picture
// press          pressing a button of the app has an effect
// body           the first picture of the GPU renderer
//
// --gpu none     no WebGPU: the CPU draws the interface and the body. Undisturbed by Chrome's
//                software GPU, which slows the whole page on a machine without a real one.
// --gpu fast     a simulated render worker that answers after 30 ms and downloads nothing
// --gpu real     the real worker, on a software GPU unless the machine has one
import { parseArgs } from 'node:util';
import { fastGpu, launch } from './browser.ts';
import { type NETS, prepare, serve } from './pages.ts';

const { values: opt, positionals: [dir] } = parseArgs({ allowPositionals: true, options: {
  net: { type: 'string', default: '4g' }, screen: { type: 'string', default: 'desktop,phone' }, gpu: { type: 'string', default: 'fast' },
  runs: { type: 'string', default: '3' }, port: { type: 'string', default: '5481' }, smoke: { type: 'boolean', default: false }, json: { type: 'string' },
} });
if (!dir) { console.error('usage: bun scripts/startup.ts DIR [--net 4g,slow4g,none] [--screen desktop,phone] [--gpu fast,real] [--runs 3] [--smoke]'); process.exit(2); }
await prepare(dir);
const SCREENS: Record<string, any> = {
  desktop: { viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1 },
  phone: { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true },
};
const LIMITS = { none: 60_000, '4g': 60_000, slow4g: 150_000 };
/** A busy page answers late or never. Go on without the answer. */
const within = <T>(ms: number, work: Promise<T>): Promise<T | null> =>
  Promise.race([work.catch(() => null), Bun.sleep(ms).then(() => null)]);
const note = (text: string) => { if (process.env.VERBOSE) console.error(text); };
type Result = { picture: number | null; turn: number | null; press: number | null; body: number | null; bytes: Record<string, number>; errors: string[]; longest: number };

/** Closes a browser, also one that no longer answers. */
async function quit(browser: any) {
  if (await within(6000, browser.close().then(() => true))) return;
  browser.process?.()?.kill('SIGKILL');
}
/** The first image with a body in it: clearly coloured pixels in the middle of the screen. */
async function firstPicture(frames: { at: number; data: string }[]): Promise<number | null> {
  const plain = await launch(false), judge = await plain.newPage();
  // The body stays once it is there, so the first image that shows it can be found by halving.
  let lo = 0, hi = frames.length;
  while (lo < hi) { const at = (lo + hi) >> 1; if (await coloured(judge, frames[at].data) > .04) hi = at; else lo = at + 1; }
  await quit(plain);
  return lo < frames.length ? frames[lo].at : null;
}
const coloured = (judge: any, jpeg: string): Promise<number> => judge.evaluate(async (data: string) => {
  const image = await createImageBitmap(await (await fetch('data:image/jpeg;base64,' + data)).blob());
  const c = new OffscreenCanvas(120, 160), g = c.getContext('2d')!;
  g.drawImage(image, image.width * .3, image.height * .12, image.width * .4, image.height * .76, 0, 0, 120, 160);
  const p = g.getImageData(0, 0, 120, 160).data;
  let n = 0;
  for (let i = 0; i < p.length; i += 4) {
    const hi = Math.max(p[i], p[i + 1], p[i + 2]), lo = Math.min(p[i], p[i + 1], p[i + 2]);
    if (hi > 70 && hi - lo > 28) n++;
  }
  return n / (120 * 160);
}, jpeg);

async function visit(net: keyof typeof NETS, screen: string, gpu: string, act: 'turn' | 'press'): Promise<Result> {
  const port = Number(opt.port);
  const server = serve(dir, port, net);
  const browser = await launch(gpu !== 'none');
  const context = await browser.newContext(SCREENS[screen]);
  const frames: { at: number; data: string }[] = [];
  let began = 0;
  const result: Result = { picture: null, turn: null, press: null, body: null, bytes: {}, errors: [], longest: 0 };
  try {
    const page = await context.newPage();
    page.on('pageerror', (e: Error) => result.errors.push(e.message.slice(0, 200)));
    page.on('requestfailed', (r: any) => { if (!/ERR_ABORTED/.test(r.failure()?.errorText)) result.errors.push(`${r.url()} ${r.failure()?.errorText}`); });
    if (gpu === 'fast') await page.addInitScript(fastGpu, 30);
    await page.addInitScript(() => {
      (window as any).__long = [];
      new PerformanceObserver(l => { for (const e of l.getEntries()) (window as any).__long.push(Math.round(e.duration)); }).observe({ entryTypes: ['longtask'] });
    });
    const cdp = await context.newCDPSession(page);
    cdp.on('Page.screencastFrame', ({ data, metadata, sessionId }: any) => {
      frames.push({ at: metadata.timestamp * 1000, data });
      cdp.send('Page.screencastFrameAck', { sessionId }).catch(() => {});
    });
    await cdp.send('Page.startScreencast', { format: 'jpeg', quality: 60, maxWidth: 420, maxHeight: 420, everyNthFrame: 1 });
    let received = 0;
    const count = async () => {
      const rows = await (await fetch(`http://127.0.0.1:${port}/__log`)).json() as { bytes: number }[];
      return received += rows.reduce((n, r) => n + r.bytes, 0);
    };
    began = Date.now();
    const since = () => Date.now() - began;
    await page.goto(`http://localhost:${port}/`, { waitUntil: 'commit' });
    const { width, height } = SCREENS[screen].viewport;
    const centre = [width * .5, height * .5];
    if (act === 'turn') { await page.mouse.move(centre[0], centre[1]); }
    let step = 0, seen = '';
    let button: { x: number; y: number; width: number; height: number } | null = null;
    while (since() < LIMITS[net]) {
      const state = await within(5000, page.evaluate(() => {
        const w = window as any;
        return { frames: w.__oculumFirst?.frames ?? 0, app: w.__oculum?.frames > 0, body: w.__oculum?.firstBodyMs ?? 0, sheet: w.__oculum?.ui?.sheet ?? 0 };
      }));
      if (process.env.VERBOSE && JSON.stringify(state) !== seen) note(`${since()} ${seen = JSON.stringify(state)} step ${step}`);
      if (state) {
        if (state.body && !result.body) { result.body = since(); result.bytes.body = await count(); }
        if (act === 'turn' && !result.turn) {
          if (state.frames >= 2) { result.turn = since(); result.bytes.turn = await count(); await within(3000, page.mouse.up()); }
          else {
            // Drag again and again, as an impatient reader does.
            if (step % 6 === 0) await within(3000, page.mouse.up().then(() => page.mouse.move(centre[0], centre[1])).then(() => page.mouse.down()));
            await within(3000, page.mouse.move(centre[0] + (step % 6) * 9, centre[1] + 2));
            step++;
          }
        }
        if (act === 'press' && !result.press) {
          if (state.sheet) { result.press = since(); result.bytes.press = await count(); }
          else if (state.app) {
            // The app mirrors its buttons in a shadow root. Press where the button is drawn.
            button ??= await page.getByRole('button', { name: 'More options', exact: true }).first().boundingBox({ timeout: 200 }).catch(() => null);
            if (button) await within(3000, page.mouse.click(button.x + button.width / 2, button.y + button.height / 2));
          }
        }
        if (gpu === 'none' && (act === 'turn' ? result.turn : result.press)) break;
        if (result.body && (act === 'turn' ? result.turn || state.frames === 0 : result.press)) break;
      }
      await Bun.sleep(60);
    }
    await Bun.sleep(300);
    await within(3000, cdp.send('Page.stopScreencast'));
    note(`${act}: ${JSON.stringify({ turn: result.turn, press: result.press, body: result.body })} after ${since()} ms, ${frames.length} images`);
    result.longest = await within(5000, page.evaluate(() => Math.max(0, ...(window as any).__long))) ?? 0;
  } finally {
    await quit(browser);
    server.stop(true);
  }
  const seen = await firstPicture(frames);
  if (seen !== null) result.picture = Math.round(seen - began);
  return result;
}

const middle = (list: (number | null)[]) => {
  const known = list.filter((n): n is number => n !== null).sort((a, b) => a - b);
  return known.length ? known[known.length >> 1] : null;
};
const seconds = (ms: number | null) => ms === null ? '   never' : `${(ms / 1000).toFixed(2).padStart(6)} s`;

if (opt.smoke) {
  let bad = false;
  for (const screen of ['desktop', 'phone']) {
    const r = await visit('none', screen, 'fast', 'press');
    const why = [
      ...r.errors, ...(r.picture === null ? ['no body on the screen'] : []),
      ...(r.press === null ? ['a press had no effect'] : []), ...(r.body === null ? ['the body renderer gave no frame'] : []),
    ];
    console.log(`${screen}: picture${seconds(r.picture)}  press${seconds(r.press)}  body${seconds(r.body)}  ${why.length ? 'FAILED' : 'ok'}`);
    for (const line of why) console.error(`  ${line}`);
    bad ||= why.length > 0;
  }
  process.exit(bad ? 1 : 0);
}

const table: Record<string, unknown>[] = [];
for (const net of opt.net!.split(',') as (keyof typeof NETS)[]) for (const screen of opt.screen!.split(',')) for (const gpu of opt.gpu!.split(',')) {
  const turns: Result[] = [], presses: Result[] = [];
  for (let i = 0; i < Number(opt.runs); i++) {
    turns.push(await visit(net, screen, gpu, 'turn'));
    presses.push(await visit(net, screen, gpu, 'press'));
  }
  const all = [...turns, ...presses];
  const row = {
    net, screen, gpu, picture: middle(all.map(r => r.picture)), turn: middle(turns.map(r => r.turn)), press: middle(presses.map(r => r.press)),
    body: middle(all.map(r => r.body)), bytesTurn: middle(turns.map(r => r.bytes.turn ?? null)), bytesPress: middle(presses.map(r => r.bytes.press ?? null)),
    bytesBody: middle(all.map(r => r.bytes.body ?? null)), longest: Math.max(...all.map(r => r.longest)), errors: [...new Set(all.flatMap(r => r.errors))],
  };
  table.push(row);
  const mb = (n: number | null) => n === null ? '-' : `${(n / 1e6).toFixed(2)} MB`;
  console.log(`${net.padEnd(6)} ${screen.padEnd(7)} ${gpu.padEnd(4)}  picture${seconds(row.picture)}  turn${seconds(row.turn)} (${mb(row.bytesTurn)})  press${seconds(row.press)} (${mb(row.bytesPress)})  body${seconds(row.body)} (${mb(row.bytesBody)})  longest task ${row.longest} ms${row.errors.length ? `  errors: ${row.errors.join(' | ')}` : ''}`);
}
if (opt.json) await Bun.write(opt.json, JSON.stringify(table, null, 1));
process.exit(0);
