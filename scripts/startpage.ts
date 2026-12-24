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
/** Compares two pictures of the window: the edges of the logo, and the place of the body. */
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
  // The shift at which the body of the app fits the still one best, in pixels of the screen.
  let best = Infinity, shift = [99, 99];
  for (let dy = -3; dy <= 3; dy++) for (let dx = -3; dx <= 3; dx++) {
    let sum = 0;
    for (let y = Math.floor((body[1] + body[3] * .1) * scale); y < (body[1] + body[3] * .9) * scale; y += 3) for (let x = Math.floor((body[0] + body[2] * .1) * scale); x < (body[0] + body[2] * .9) * scale; x += 3)
      sum += Math.abs(both[0]!.data[(y * both[0]!.width + x) * 4]! - both[1]!.data[((y + dy) * both[1]!.width + x + dx) * 4]!);
    if (sum < best) { best = sum; shift = [dx, dy]; }
  }
  // Mean difference of colour inside the body picture.
  let sum = 0, n = 0;
  const [p, q] = both as [ImageData, ImageData];
  for (let y = Math.floor(Math.max(0, body[1]) * scale); y < Math.min(p.height, (body[1] + body[3]) * scale); y += 2)
    for (let x = Math.floor(Math.max(0, body[0]) * scale); x < Math.min(p.width, (body[0] + body[2]) * scale); x += 2, n += 3)
      for (let c = 0; c < 3; c++) sum += Math.abs(p.data[(y * p.width + x) * 4 + c]! - q.data[(y * q.width + x) * 4 + c]!);
  return { shift, logo: Math.max(...edges[0]!.map((v, i) => Math.abs(v - edges[1]![i]!))), colour: sum / n };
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
      // Every number of the progress bar, and when it came.
      const numbers: [number, number, string][] = (window as any).__numbers = [];
      const follow = () => {
        const bar = document.getElementById('bar');
        if (!bar) return void requestAnimationFrame(follow);
        const note = () => { const n = Number(bar.getAttribute('aria-valuenow')); if (numbers.at(-1)?.[1] !== n) numbers.push([Math.round(performance.now()), n, document.getElementById('boot-status')?.textContent ?? '']); };
        new MutationObserver(note).observe(bar, { attributes: true });
        note();
      };
      follow();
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
    await Bun.sleep(400);  // For the run to 100.
    const numbers = await page.evaluate(() => (window as any).__numbers) as [number, number, string][];
    const during = [await box('#logo'), await box('#body')];
    const fade = await page.screenshot();
    const times = await page.evaluate(() => ({ revealed: Math.round(performance.getEntriesByName('revealed')[0]!.startTime), program: Math.round(performance.getEntriesByName('program')[0]!.startTime), picture: (window as any).__oculum.firstBodyMs, sharp: !!(window as any).__oculum.summary?.sharp }));
    await page.evaluate(() => { (window as any).__go = true; (window as any).__waiting?.(); document.getElementById('boot')?.remove(); });
    await Bun.sleep(2500);
    const app = await page.screenshot();
    const button = await page.getByRole('button', { name: /^OCULUM/ }).first().boundingBox({ timeout: 10000 });
    if (opt.pictures) for (const [name, data] of Object.entries({ loading, fade, app })) await Bun.write(join(opt.pictures, `${size}-${opt.sex}-${name}.png`), data);
    const found = await compare(loading, app, logo, body, scale), gap = await still(frames);
    // The picture of the logo begins 4 points before it, on a whole point.
    const moved = button ? Math.max(...[logo[0] - Math.floor(button.x - 4), logo[1] - Math.floor(button.y - 4)].map(Math.abs)) : 99;
    // The bar: never back, over 97 only with the app, and how long it stood at one number.
    const revealed = times.revealed, steps = numbers.map(([at, n], i) => ({ n, ms: Math.min(numbers[i + 1]?.[0] ?? revealed, revealed) - at }));
    const stay = steps.reduce((a, b) => b.ms > a.ms ? b : a, { n: 0, ms: 0 }), back = numbers.some(([, n], i) => i > 0 && n < numbers[i - 1]![1]);
    const early = numbers.find(([at, n]) => n > 97 && at < revealed - 50), leap = Math.max(0, ...numbers.slice(1).map(([at, n], i) => at > revealed - 50 ? 0 : n - numbers[i]![1]));
    if (opt.pictures) await Bun.write(join(opt.pictures, `${size}-${opt.sex}-numbers.json`), JSON.stringify(numbers));
    const why = [
      ...errors,
      ...back ? ['the number went back'] : [],
      ...early ? [`${early[1]} % while the app was not there`] : [],
      ...numbers.at(-1)?.[1] !== 100 ? ['the bar did not end at 100 %'] : [],
      ...stay.ms > 2000 ? [`the number stood at ${stay.n} % for ${stay.ms} ms`] : [],
      ...moved > .5 ? [`the box of the logo is off by ${moved.toFixed(2)} px`] : [],
      ...found.logo > .5 ? [`the logo is drawn ${found.logo.toFixed(2)} px off`] : [],
      ...found.shift.some(Boolean) ? [`the body is off by ${found.shift.join(', ')} pixels`] : [],
      ...JSON.stringify(during) !== JSON.stringify([logo, body]) ? ['something moved while the page faded'] : [],
      ...!times.sharp ? ['the app was uncovered without a sharp picture'] : [],
    ];
    console.log(`${size.padEnd(9)} logo ${moved.toFixed(2)} px (drawn ${found.logo.toFixed(2)})  body off by ${found.shift.join(', ')}  colour ${found.colour.toFixed(1)}/255  `
      + `program ${(times.program / 1000).toFixed(2)} s  first picture ${(times.picture / 1000).toFixed(2)} s  visible ${(times.revealed / 1000).toFixed(2)} s  longest without progress ${Math.round(gap.most)} ms  number: longest ${stay.ms} ms at ${stay.n} %, largest step ${leap}  ${why.length ? 'FAILED' : 'ok'}`);
    for (const line of why) console.error(`  ${line}`);
    bad ||= why.length > 0;
  } finally {
    await Promise.race([browser.close(), Bun.sleep(8000)]);
    server.stop(true);
  }
}
await plain.close();
process.exit(bad ? 1 : 0);
