#!/usr/bin/env bun
// Makes the small pictures of the start page from the PNG files of start_tests.rs, and removes those.
//   bun scripts/start-pictures.ts
// Each AVIF gets the best quality that stays under the limit. WebP is for browsers without AVIF: it
// stores transparency without loss, so it is made smaller.
// Needs Chrome (see browser.ts) for WebP, and target/release/examples/avif:
//   cargo build --release -p oculum-soft --example avif
import { rm } from 'node:fs/promises';
import { join } from 'node:path';
import { launch } from './browser.ts';

const AVIF = 60_000; // bytes
const folder = join(import.meta.dir, '../apps/web/start'), tool = join(process.env.CARGO_TARGET_DIR ?? join(import.meta.dir, '../target'), 'release/examples/avif');
const browser = await launch(false);
const page = await browser.newPage();
for (const name of ['male', 'female']) {
  const png = join(folder, `${name}.png`), data = Buffer.from(await Bun.file(png).bytes()).toString('base64');
  const made: string = await page.evaluate(async (data: string) => {
    const image = await createImageBitmap(await (await fetch(`data:image/png;base64,${data}`)).blob());
    const canvas = document.createElement('canvas');
    Object.assign(canvas, { width: image.width * 2 / 3, height: image.height * 2 / 3 });
    const g = canvas.getContext('2d')!;
    g.imageSmoothingQuality = 'high';
    g.drawImage(image, 0, 0, canvas.width, canvas.height);
    return canvas.toDataURL('image/webp', .5);
  }, data);
  const bytes = Buffer.from(made.split(',')[1]!, 'base64');
  await Bun.write(join(folder, `${name}.webp`), bytes);
  console.log(`${name}.webp ${bytes.length} bytes`);
  for (let quality = 50; ; quality -= 5) {
    const file = join(folder, `${name}.avif`), run = Bun.spawnSync([tool, png, file, String(quality)], { stdout: 'inherit', stderr: 'inherit' });
    if (run.exitCode) process.exit(1);
    if (Bun.file(file).size <= AVIF || quality <= 10) { console.log(`quality ${quality}`); break; }
  }
  if (!process.env.KEEP) await rm(png);
}
await browser.close();
process.exit(0);
