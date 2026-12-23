#!/usr/bin/env bun
// Presses buttons before the app is there: each must show at once and be carried out later.
//   bun scripts/early.ts DIR
import { launch } from './browser.ts';
import { prepare, serve } from './pages.ts';

const dir = process.argv[2];
if (!dir) { console.error('usage: bun scripts/early.ts DIR'); process.exit(2); }
await prepare(dir);
const PORT = 5497, server = serve(dir, PORT, '4g');
let failed = 0;
const check = (ok: unknown, what: string) => { console.log(`${ok ? 'ok    ' : 'FAILED'} ${what}`); if (!ok) failed++; };
const phone = { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true }, desktop = { viewport: { width: 1280, height: 800 } };

for (const [name, screen, presses, result] of [
  ['desktop, a system', desktop, ['Cardiovascular'], /Whole body/],
  ['desktop, the search', desktop, ['Search anatomy'], /^(Close|Clear search)/],
  ['phone, a system from the list', phone, ['Systems', 'Respiratory'], /Whole body|^Back/],
] as [string, object, string[], RegExp][]) {
  const browser = await launch(false);
  try {
    const page = await (await browser.newContext({ ...screen, serviceWorkers: 'block', reducedMotion: 'reduce' })).newPage();
    const errors: string[] = [];
    page.on('pageerror', (e: Error) => errors.push(e.message.slice(0, 200)));
    await page.goto(`http://localhost:${PORT}/`, { waitUntil: 'commit' });
    for (const label of presses) {
      const box = await page.locator('#entry').getByRole('button', { name: label, exact: true }).boundingBox();
      await page.mouse.click(box!.x + box!.width / 2, box!.y + box!.height / 2);
    }
    const seen = await page.evaluate(() => ({ app: !!(window as any).__oculum?.frames, pressed: document.querySelector('#entry [aria-pressed]')?.textContent?.trim(), status: document.getElementById('boot-status')?.textContent }));
    check(!seen.app && seen.pressed && seen.status?.startsWith('Opening '), `${name}: shown before the app is there (${seen.status})`);
    await page.waitForFunction(() => (window as any).__oculumRevealed, undefined, { timeout: 240000 });
    const done = await page.getByRole('button', { name: result }).first().waitFor({ state: 'attached', timeout: 60000 }).then(() => true, () => false);
    check(done, `${name}: carried out`);
    check(!errors.length, `${name}: no errors ${errors.join(' | ')}`);
  } finally {
    await browser.close();
  }
}
server.stop(true);
process.exit(failed ? 1 : 0);
