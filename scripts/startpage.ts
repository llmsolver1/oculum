#!/usr/bin/env bun
// The start page shows the logo and the body where the app then draws them, and nothing moves.
//   bun scripts/startpage.ts DIR [--net 4g] [--sizes 1280x800,1920x1080,390x844] [--sex male|female] [--pictures FOLDER]
// Each size is one first visit without a GPU. The fade is held in its middle for a picture.
import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { launch } from './browser.ts';
import { type NETS, prepare, serve } from './pages.ts';

const { values: opt, positionals: [dir] } = parseArgs({ allowPositionals: true, options: {
  net: { type: 'string', default: '4g' }, sizes: { type: 'string', default: '1280x800,1920x1080,390x844,800x600' }, sex: { type: 'string', default: 'male' },
  pictures: { type: 'string' }, port: { type: 'string', default: '5496' },
} });
if (!dir) { console.error('usage: bun scripts/startpage.ts DIR [--net 4g] [--sizes 1280x800] [--sex female] [--pictures FOLDER]'); process.exit(2); }
await prepare(dir);
if (opt.pictures) await mkdir(opt.pictures, { recursive: true });
const plain = await launch(false), judge = await plain.newPage();

type Box = [number, number, number, number];
/** Compares two pictures of the window: the edges of the logo, and the outline of the body row by row. */
const compare = (a: Buffer, b: Buffer, logo: Box, body: Box, scale: number) => judge.evaluate(async ([a, b, logo, body, scale]: [string, string, Box, Box, number]) => {
  const pixels = async (data: string) => {
    const image = await createImageBitmap(await (await fetch('data:image/png;base64,' + data)).blob());
    const g = new OffscreenCanvas(image.width, image.height).getContext('2d')!;
    g.drawImage(image, 0, 0);
    return g.getImageData(0, 0, image.width, image.height);
  };
  const both = [await pixels(a), await pixels(b)];
  const edges = both.map(({ data, width }) => {
    let [l, t, r, d] = [1e9, 1e9, -1, -1];
    for (let y = Math.floor(logo[1] * scale); y < (logo[1] + logo[3]) * scale; y++) for (let x = Math.floor(logo[0] * scale); x < (logo[0] + logo[2]) * scale; x++) {
      if (data[(y * width + x) * 4]! < 110) continue;
      l = Math.min(l, x); r = Math.max(r, x); t = Math.min(t, y); d = Math.max(d, y);
    }
    return [l, t, r, d].map(v => v / scale);
  });
  // First and last clearly red pixel of a row: skin and muscle, not the background.
  const outline = ({ data, width }: ImageData, y: number) => {
    const from = Math.max(0, Math.floor(body[0] * scale)), to = Math.min(width, Math.ceil((body[0] + body[2]) * scale));
    const red = (x: number) => { const i = (y * width + x) * 4; return data[i]! - data[i + 2]! > 40; };
    let l = from, r = to - 1;
    while (l < to && !red(l)) l++;
    while (r > l && !red(r)) r--;
    return l < to ? [l / scale, r / scale] : null;
  };
  const off: number[] = [];
  for (let i = 4; i < 88; i++) {
    const y = Math.round((body[1] + body[3] * i / 100) * scale);
    const [p, q] = both.map(p => outline(p, y));
    if (p && q) off.push(Math.abs(p[0]! - q[0]!), Math.abs(p[1]! - q[1]!));
  }
  off.sort((x, y) => x - y);
  // Mean difference of colour inside the body picture.
  let sum = 0, n = 0;
  const [p, q] = both as [ImageData, ImageData];
  for (let y = Math.floor(Math.max(0, body[1]) * scale); y < Math.min(p.height, (body[1] + body[3]) * scale); y += 2)
    for (let x = Math.floor(Math.max(0, body[0]) * scale); x < Math.min(p.width, (body[0] + body[2]) * scale); x += 2, n += 3)
      for (let c = 0; c < 3; c++) sum += Math.abs(p.data[(y * p.width + x) * 4 + c]! - q.data[(y * q.width + x) * 4 + c]!);
  return { logo: Math.max(...edges[0]!.map((v, i) => Math.abs(v - edges[1]![i]!))), middle: off[off.length >> 1] ?? 99, most: off[Math.floor(off.length * .95)] ?? 99, rows: off.length / 2, colour: sum / n };
}, [a.toString('base64'), b.toString('base64'), logo, body, scale]);

/** The longest time in which the lower strip of the window stayed the same. */
const still = (frames: { at: number; data: string }[]) => judge.evaluate(async (frames: { at: number; data: string }[]) => {
  let last = '', since = frames[0]?.at ?? 0, most = 0, when = 0;
  for (const { at, data } of frames) {
    const image = await createImageBitmap(await (await fetch('data:image/jpeg;base64,' + data)).blob());
    const g = new OffscreenCanvas(image.width, 60).getContext('2d')!;
    const strip = Math.ceil(image.height * .09);
    g.drawImage(image, 0, image.height - strip, image.width, strip, 0, 0, image.width, 60);
    const seen = g.getImageData(0, 0, image.width, 60).data.map(v => v >> 3).join();
    if (seen === last) continue;
    if (last && at - since > most) { most = at - since; when = since; }
    last = seen; since = at;
  }
  return { most, when };
}, frames);

let bad = false;
for (const [i, size] of opt.sizes!.split(',').entries()) {
  const [width, height] = size.split('x').map(Number) as [number, number], phone = width < 760, scale = phone ? 2 : 1;
  const port = Number(opt.port) + i, server = serve(dir, port, opt.net as keyof typeof NETS), browser = await launch(false);
  try {
    const context = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: scale, ...phone && { isMobile: true, hasTouch: true }, serviceWorkers: 'block' });
    const page = await context.newPage(), errors: string[] = [], frames: { at: number; data: string }[] = [];
    page.on('pageerror', (e: Error) => errors.push(e.message.slice(0, 200)));
    await page.addInitScript((sex: string) => {
      localStorage.setItem('oculum.body', sex);
      // Hold the page above the app in the middle of its fade until the check lets it go.
      const w = window as any, remove = Element.prototype.remove;
      Element.prototype.remove = function () { if (this.id === 'boot' && !w.__go) w.__waiting = () => remove.call(this); else remove.call(this); };
      const look = setInterval(() => {
        const boot = document.getElementById('boot');
        if (!boot?.classList.contains('gone')) return;
        clearInterval(look);
        for (const a of boot.getAnimations()) { a.pause(); a.currentTime = 125; }
        w.__held = true;
      }, 4);
    }, opt.sex);
    const cdp = await context.newCDPSession(page);
    cdp.on('Page.screencastFrame', ({ data, metadata, sessionId }: any) => {
      frames.push({ at: metadata.timestamp * 1000, data });
      cdp.send('Page.screencastFrameAck', { sessionId }).catch(() => {});
    });
    await page.goto(`http://localhost:${port}/`, { waitUntil: 'commit' });
    await page.waitForFunction(() => (document.querySelector('#body img') as HTMLImageElement)?.complete && getComputedStyle(document.getElementById('logo')!).left !== 'auto', undefined, { timeout: 60000 });
    const loading = await page.screenshot();
    await cdp.send('Page.startScreencast', { format: 'jpeg', quality: 60, maxWidth: 700, maxHeight: 700, everyNthFrame: 1 });
    const box = (selector: string) => page.evaluate((s: string) => { const r = document.querySelector(s)!.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; }, selector) as Promise<Box>;
    const logo = await box('#logo'), body = await box('#body');
    await page.waitForFunction(() => (window as any).__held, undefined, { timeout: 240000, polling: 50 });
    await cdp.send('Page.stopScreencast');
    const during = [await box('#logo'), await box('#body')];
    const fade = await page.screenshot();
    const times = await page.evaluate(() => ({ revealed: Math.round(performance.getEntriesByName('revealed')[0]!.startTime), program: Math.round(performance.getEntriesByName('program')[0]!.startTime), picture: (window as any).__oculum.firstBodyMs, sharp: !!(window as any).__oculum.summary?.sharp }));
    await page.evaluate(() => { (window as any).__go = true; (window as any).__waiting?.(); document.getElementById('boot')?.remove(); });
    await Bun.sleep(2500);
    const app = await page.screenshot();
    const button = await page.getByRole('button', { name: /^OCULUM/ }).first().boundingBox({ timeout: 10000 });
    if (opt.pictures) for (const [name, data] of Object.entries({ loading, fade, app })) await Bun.write(join(opt.pictures, `${size}-${opt.sex}-${name}.png`), data);
    const found = await compare(loading, app, logo, body, scale), gap = await still(frames);
    // The picture of the logo has an edge of 4 points on each side.
    const moved = button ? Math.max(...[logo[0] + 4 - button.x, logo[1] + 4 - button.y, logo[2] - 8 - button.width, logo[3] - 8 - button.height].map(Math.abs)) : 99;
    const why = [
      ...errors,
      ...moved > .5 ? [`the box of the logo is off by ${moved.toFixed(2)} px`] : [],
      ...found.logo > .5 + 1 / scale ? [`the logo is drawn ${found.logo.toFixed(2)} px off`] : [],
      ...found.rows < 40 || found.middle > 1 || found.most > 2 ? ['the outline of the body is off'] : [],
      ...JSON.stringify(during) !== JSON.stringify([logo, body]) ? ['something moved while the page faded'] : [],
      ...!times.sharp ? ['the app was uncovered without a sharp picture'] : [],
    ];
    console.log(`${size.padEnd(9)} logo ${moved.toFixed(2)} px (drawn ${found.logo.toFixed(2)})  outline ${found.middle.toFixed(2)} px, 95% ${found.most.toFixed(2)} (${found.rows} rows)  colour ${found.colour.toFixed(1)}/255  `
      + `program ${(times.program / 1000).toFixed(2)} s  first picture ${(times.picture / 1000).toFixed(2)} s  visible ${(times.revealed / 1000).toFixed(2)} s  longest without progress ${Math.round(gap.most)} ms  ${why.length ? 'FAILED' : 'ok'}`);
    for (const line of why) console.error(`  ${line}`);
    bad ||= why.length > 0;
  } finally {
    await Promise.race([browser.close(), Bun.sleep(8000)]);
    server.stop(true);
  }
}
await plain.close();
process.exit(bad ? 1 : 0);
