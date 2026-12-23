#!/usr/bin/env bun
// Publishes a second build while a tab is open, in a real browser with the real service worker,
// and checks what the reader gets.
//   bun scripts/update.ts DIR [--stub]
// --stub puts a tiny program in place of the app. The page, the service worker and the browser are
// real, so it checks everything but the app's own view, in seconds.
import { createHash } from 'node:crypto';
import { cp, mkdtemp, rename, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { brotliCompressSync } from 'node:zlib';
import { fastGpu, launch } from './browser.ts';
import { forget, serve } from './pages.ts';

const [dir, option] = process.argv.slice(2);
const stub = option === '--stub';
if (!dir || (option && !stub)) { console.error('usage: bun scripts/update.ts DIR [--stub]'); process.exit(2); }
const PORT = 5482;
const site = join(await mkdtemp(join(process.env.TMPDIR ?? tmpdir(), 'oculum-update-')), 'site');
await cp(dir, site, { recursive: true });
const build = async () => (await Bun.file(join(site, 'version.json')).json()).build as string;
const old = await build();
const failures: string[] = [];
const check = (ok: unknown, what: string) => { console.log(`${ok ? 'ok    ' : 'FAILED'} ${what}`); if (!ok) failures.push(what); };
const sha = (bytes: Uint8Array | string) => createHash('sha256').update(bytes).digest('base64');

if (stub) {
  const folder = join(site, 'b', old), list = await Bun.file(join(folder, 'files.json')).json();
  const wasm = new Uint8Array([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0]);
  const button = (label: string) => `<button style="position:fixed;left:40px;top:90px;z-index:5" onclick="show(1)">${label}</button>`;
  const app = `export const prepare = () => false, open = () => {};
  export default async ({ module_or_path }) => {
    await WebAssembly.instantiate(module_or_path, {});
    const host = document.body.appendChild(document.createElement('div'));
    let inside = !!sessionStorage.getItem('oculum.resume');
    sessionStorage.removeItem('oculum.resume');
    window.show = on => { inside = !!on; host.innerHTML = on ? ${JSON.stringify(button('← Whole body'))} : ${JSON.stringify(button('Cardiovascular'))}; };
    show(inside);
    window.__oculumKeep = () => { if (inside) sessionStorage.setItem('oculum.resume', '1'); };
    window.__oculum = { frames: 1, summary: { 'first-stage': {} } };
  };`;
  for (const [name, bytes] of [['app.js', new TextEncoder().encode(app)], ['app_bg.wasm', wasm], ['app_bg.wasm.br', brotliCompressSync(wasm)]] as [string, Uint8Array][]) {
    await Bun.write(join(folder, name), bytes);
    list.files[name] = [sha(bytes), bytes.length];
  }
  await Bun.write(join(folder, 'files.json'), JSON.stringify(list));
}

/** A second build: other program files, one changed data file, a new name. */
async function publish(name: string, changed: string) {
  const list = await Bun.file(join(site, 'b', old, 'files.json')).json();
  const text = async (path: string, edit: (s: string) => string) => Bun.write(path, edit(await Bun.file(path).text()));
  await rename(join(site, 'b', old), join(site, 'b', name));
  const folder = join(site, 'b', name);
  await text(join(folder, 'app.js'), s => `${s}\n// ${name}\n`);
  await Bun.write(join(site, changed), new Uint8Array([...await Bun.file(join(site, changed)).bytes(), 10]));
  const put = async (path: string, file: string) => { const b = await Bun.file(file).bytes(); list.files[path] = [sha(b), b.length]; };
  await put('app.js', join(folder, 'app.js'));
  await put(changed, join(site, changed));
  await text(join(site, 'index.html'), s => s.replaceAll(old, name));
  await text(join(site, 'sw.js'), s => s.replaceAll(old, name));
  await put('index.html', join(site, 'index.html'));
  await Bun.write(join(folder, 'files.json'), JSON.stringify({ build: name, files: list.files }));
  await Bun.write(join(site, 'version.json'), JSON.stringify({ build: name }));
}

// Without WebGPU: this is about files and tabs, and two tabs on a software GPU do not get to start.
const browser = await launch(false);
let server = serve(site, PORT, 'none');
try {
  // Reduced motion: an animated tab would leave a software GPU no time for the second one.
  const context = await browser.newContext({ viewport: { width: 800, height: 480 }, reducedMotion: 'reduce' });
  /** The app runs and the page has uncovered it. With a name: in that build. */
  const started = async (page: any, name: string | null) => {
    try {
      await page.waitForFunction((n: string | null) => {
        const w = window as any;
        return (!n || w.__oculumBoot?.build === n) && w.__oculum?.frames > 0 && !document.getElementById('boot');
      }, name, { timeout: 400000 });
    } catch {
      const state = await page.evaluate(() => {
        const w = window as any;
        return { build: w.__oculumBoot?.build, received: w.__oculumBoot?.received, frames: w.__oculum?.frames, first: w.__oculumFirst?.frames,
          status: document.getElementById('boot-status')?.textContent, error: document.getElementById('boot-error')?.textContent, marks: Object.keys(w.__oculum?.summary ?? {}) };
      }).catch((e: Error) => e.message);
      throw new Error(`the page did not start: ${JSON.stringify(state)}`);
    }
  };
  const open = async () => {
    const page = await context.newPage();
    page.on('pageerror', (e: Error) => check(false, `no error in a page: ${e.message.slice(0, 200)}`));
    await page.addInitScript(fastGpu, 20);
    await page.goto(`http://localhost:${PORT}/`);
    await started(page, null);
    return page;
  };
  const running = (page: any) => page.evaluate(() => (window as any).__oculumBoot.build);
  // Playwright takes the promise of an async condition for a yes, so these conditions are asked from here.
  const until = async (ask: () => Promise<boolean>, ms: number) => {
    for (const end = Date.now() + ms; Date.now() < end; await Bun.sleep(500)) if (await ask()) return true;
    return false;
  };
  /** Which program files of the old build, and its list, the browser keeps. */
  const stored = async (page: any): Promise<string[]> => {
    const urls: string[] = await page.evaluate(async () => {
      const out: string[] = [];
      for (const name of await caches.keys()) for (const r of await (await caches.open(name)).keys()) out.push(r.url);
      return out;
    });
    const shas = new Set(urls.map(u => new URL(u).searchParams.get('sha256')));
    return [...program.filter(([, sha]) => shas.has(sha)).map(([path]) => path), ...(urls.some(u => u.endsWith(`/b/${old}/files.json`)) ? ['files.json'] : [])];
  };
  const read = (page: any, url: string) => page.evaluate(async (u: string) => { const r = await fetch(u); return [r.status, await r.text()]; }, url);

  const a = await open();
  await a.waitForFunction(() => navigator.serviceWorker.controller, undefined, { timeout: 30000 });
  // The first visit stores what it loaded, the program last. Then a system is opened, so there is a view to keep.
  const wasmFile = await a.evaluate(() => (window as any).__oculumBoot.program);
  const program = Object.entries((await Bun.file(join(site, 'b', old, 'files.json')).json()).files as Record<string, [string, number]>)
    .filter(([path]) => ['index.html', 'app.js', wasmFile, 'first.js'].includes(path)).map(([path, [sha]]) => [path, sha]);
  if (!await until(async () => (await stored(a)).filter(p => p !== 'files.json').length === program.length, 120000)) {
    const have = await stored(a);
    check(false, `the first visit keeps its program; missing: ${program.filter(([p]) => !have.includes(p)).map(([p]) => p).join(', ')}`);
  }
  const press = async (page: any, name: string) => {
    const box = await page.getByRole('button', { name, exact: true }).first().boundingBox();
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  };
  await press(a, 'Cardiovascular');
  await a.getByRole('button', { name: /Whole body/ }).first().waitFor({ state: 'attached' });
  const code = await read(a, `b/${old}/app.js`);
  check(code[0] === 200, 'the open tab reads its own program');

  const changed = 'anatomy/voxels/skeleton.vox';
  const before = sha(await Bun.file(join(site, changed)).bytes());
  server.stop(true);
  await publish('newbuild00000000', changed);
  forget();
  server = serve(site, PORT, 'none');
  await a.evaluate(async () => { await (await navigator.serviceWorker.getRegistration())!.update(); });
  await a.locator('#update').waitFor({ timeout: 60000 });
  check(await a.locator('#update').innerText().then((t: string) => t.includes('Update available')), 'the open tab offers the update');
  check(await running(a) === old, 'the open tab was not reloaded');
  check((await read(a, `b/${old}/app.js`))[1] === code[1], 'the open tab still gets its own program');
  const data = await read(a, `${changed}?v=${encodeURIComponent(before)}`);
  check(data[0] !== 200, `a changed file it had not loaded is refused (status ${data[0]}), not mixed in`);

  const b = await open();
  check(await running(b) === old, 'a second tab opens the same build while the first is open');
  await b.locator('#update').waitFor({ timeout: 30000 });
  await b.locator('#update button').first().click();
  await started(b, 'newbuild00000000');
  check(true, 'pressing Update opens the new build');
  check(await running(a) === old, 'the first tab goes on undisturbed');
  check((await read(a, `b/${old}/app.js`))[1] === code[1], 'and still gets its own program from the new worker');

  await a.locator('#update button').first().click();
  await b.close(); // One page less for a software GPU.
  await started(a, 'newbuild00000000');
  await a.getByRole('button', { name: /Whole body/ }).first().waitFor({ state: 'attached', timeout: 15000 })
    .then(() => check(true, 'its view is open again after the update'), () => check(false, 'its view is open again after the update'));
  check(await until(async () => (await stored(a)).every(p => p !== 'files.json' && p !== 'app.js'), 30000), 'files of the old build are removed when no tab uses them');

  server.stop(true);
  await a.reload();
  await a.waitForFunction(() => (window as any).__oculum?.frames > 0, undefined, { timeout: 60000 })
    .then(() => check(true, 'the atlas opens without a connection'), () => check(false, 'the atlas opens without a connection'));
} finally {
  await browser.close();
  server.stop(true);
  await rm(join(site, '..'), { recursive: true, force: true });
}
if (failures.length) { console.error(`${failures.length} failed`); process.exit(1); }
process.exit(0);
