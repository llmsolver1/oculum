#!/usr/bin/env bun
// Makes the pictures of the logo for the start page from the running app, one for each density of the
// screen: the app puts every letter on whole pixels. The box comes from apps/web/start/start.json.
//   bun scripts/start-logos.ts DIR        DIR is a built site
import { join } from 'node:path';
import { crc32, deflateSync } from 'node:zlib';
import { launch } from './browser.ts';
import { prepare, serve } from './pages.ts';
import { place, type Start } from './start.ts';

/** A PNG with a table of colours: the two of the logo, each in 32 steps of opacity. */
function small(rgba: number[], cols: number, rows: number, edge: number): Buffer {
  const TONES = [[0xf2, 0xc2, 0xa4], [0xf7, 0xf4, 0xed]], STEPS = 31;
  const lines = Buffer.alloc((cols + 1) * rows);
  // The margin below the logo stays empty: on a phone the buttons begin there.
  for (let i = 0; i < cols * (rows - edge); i++) {
    const [r, g, b, a] = rgba.slice(i * 4, i * 4 + 4) as [number, number, number, number], step = Math.round(a / 255 * STEPS);
    // Blue tells the eye from the letters.
    lines[Math.floor(i / cols) * (cols + 1) + 1 + i % cols] = step ? step + (b > 0xc8 || r + g + b > 680 ? 32 : 0) : 0;
  }
  const table = Buffer.from([...Array(64).keys()].flatMap(i => TONES[i >> 5]!)), clear = Buffer.from([...Array(64).keys()].map(i => Math.round((i & 31) / STEPS * 255)));
  const chunk = (name: string, body: Buffer) => { const all = Buffer.concat([Buffer.from(name), body]), out = Buffer.alloc(all.length + 8); out.writeUInt32BE(body.length, 0); all.copy(out, 4); out.writeUInt32BE(crc32(all), all.length + 4); return out; };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(cols, 0); head.writeUInt32BE(rows, 4); head.set([8, 3], 8);
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 13, 10, 26, 10]), chunk('IHDR', head), chunk('PLTE', table), chunk('tRNS', clear), chunk('IDAT', deflateSync(lines, { level: 9 })), chunk('IEND', Buffer.alloc(0))]);
}

const dir = process.argv[2];
if (!dir) { console.error('usage: bun scripts/start-logos.ts DIR'); process.exit(2); }
const folder = join(import.meta.dir, '../apps/web/start'), start: Start = await Bun.file(join(folder, 'start.json')).json();
await prepare(dir);
const server = serve(dir, 5488, 'none'), browser = await launch(false);
for (const [name, width, height, scale] of [['wide-1', 1280, 800, 1], ['wide-2', 1280, 800, 2], ['wide-3', 1280, 800, 3], ['phone-2', 390, 844, 2], ['phone-3', 390, 844, 3]] as [string, number, number, number][]) {
  const page = await (await browser.newContext({ viewport: { width, height }, deviceScaleFactor: scale, serviceWorkers: 'block' })).newPage();
  await page.goto(`http://localhost:5488/`);
  await page.waitForFunction(() => (window as any).__oculumRevealed && !document.getElementById('boot'), undefined, { timeout: 120000 });
  // Only the interface: no body, no background.
  await page.addStyleTag({ content: 'html, body { background: transparent !important; } #stage, #waiting { display: none !important; }' });
  await Bun.sleep(600);
  const [x, y, w, h] = place(start, width, height).logo as [number, number, number, number];
  const png = await page.screenshot({ clip: { x, y, width: w, height: h }, omitBackground: true });
  const { data, cols, rows } = await page.evaluate(async (data: string) => {
    const image = await createImageBitmap(await (await fetch('data:image/png;base64,' + data)).blob()), g = new OffscreenCanvas(image.width, image.height).getContext('2d')!;
    g.drawImage(image, 0, 0);
    return { data: [...g.getImageData(0, 0, image.width, image.height).data], cols: image.width, rows: image.height };
  }, png.toString('base64'));
  const bytes = small(data, cols, rows, 4 * scale);
  await Bun.write(join(folder, `logo-${name}.png`), bytes);
  console.log(`logo-${name}.png ${bytes.length} bytes`);
  await page.context().close();
}
await browser.close();
server.stop(true);
process.exit(0);
