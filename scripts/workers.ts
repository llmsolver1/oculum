// Tests of the render worker's client in a real browser, on what the user sees.
//
//   bun scripts/workers.ts [--url http://localhost:5199/] [--out .tmp/workers] [--only drag,time]
//   bun scripts/workers.ts --real        one run with the real worker (software GPU by default)
//   bun scripts/workers.ts --device none|software|disguised
//        the real worker and a small film: without WebGPU, with a software GPU, and with a
//        software GPU that claims to be a real one, which has to give up during a drag
//        [--film DIR]  then the same for the knee guide, with a film made by `oculum-preview film`
//        (the pack of that build has to name it: "film": "film/manifest.json" in mesh_scene)
//
// The page, its UI and the message protocol are real. The render worker is simulated: it draws
// plain colours on the page's stage after a set time, so every ordering and every failure can be
// produced, on any machine. How the real worker plans its pictures is tested natively, on
// simulated devices (crates/oculum/src/body/plan.rs). "Responds" always means changed pixels in a
// screencast, never a DOM node: Rune updates that tree before the canvas.
//
// CHROME and PLAYWRIGHT_CORE override the browser and the driver. OCULUM_HARDWARE=1 uses a
// real GPU. Without it the simulated runs have no GPU at all: the interface is then drawn on the
// CPU, because Chrome's software GPU can take seconds for one frame of it. Writes report.json and
// screenshots; exits non-zero when a check fails.
import { longestTask, wanted, type TraceEvent } from './trace';
import { mkdirSync } from 'node:fs';
import { parseArgs } from 'node:util';
import { createHash } from 'node:crypto';
import { crc32, deflateSync, inflateSync } from 'node:zlib';

const { values: opt } = parseArgs({ options: {
  url: { type: 'string', default: process.env.OCULUM_URL ?? 'http://localhost:5199/' },
  out: { type: 'string', default: '.tmp/workers' },
  only: { type: 'string' },
  real: { type: 'boolean', default: false },
  device: { type: 'string' },
  film: { type: 'string' },
} });
const simulated = !opt.real && !opt.device;
const home = process.env.HOME;
const { chromium } = await import(process.env.PLAYWRIGHT_CORE ??
  `${home}/.bun/install/cache/playwright-core@1.66.0@@@1/index.mjs`);
const executablePath = process.env.CHROME ??
  `${home}/.cache/puppeteer/chrome/linux-159.0.8154.107/chrome-linux64/chrome`;
const bare = opt.device === 'none' || simulated && process.env.OCULUM_HARDWARE !== '1';
const software = process.env.OCULUM_HARDWARE === '1' ? [] : bare ? ['--disable-features=WebGPU', '--disable-gpu'] : [
  '--enable-unsafe-swiftshader', '--enable-features=Vulkan', '--use-vulkan=swiftshader',
  '--use-angle=vulkan', '--ignore-gpu-blocklist',
];
mkdirSync(opt.out!, { recursive: true });
const sleep = (ms: number) => new Promise(r => setTimeout(r, ms));
const W = 900, H = 620;

/* ------------------------------ the simulated worker ----------------------------- */

interface Setup {
  /** Time to draw a full picture of a scene and of the atlas, and to compile a scene, in ms. */
  sceneMs: number; bodyMs: number; compileMs: number;
  /** Time until the worker is ready. */
  startMs?: number;
  /** What goes wrong: with every view, with the first n of a kind, or never. */
  fail?: { how: 'fatal' | 'view' | 'silent' | 'error' | 'throw' | 'incompatible'; times: number; kind?: string };
}
interface Entry { at: number; what: string; id?: number; kind?: string; show?: any; t?: number; first?: boolean; samples?: number; [k: string]: unknown }

/** Runs in the page before anything else. Keeps a log in `__log` and settings in `__setup`. */
function simulate(setup: Setup) {
  const g = globalThis as any;
  g.__setup = setup;
  const log: Entry[] = g.__log = [];
  g.__windowScenes = [];
  g.__workers = 0;
  const wall = () => performance.timeOrigin + performance.now();
  const note = (what: string, more = {}) => log.push({ at: performance.now(), what, ...more });
  const Real = g.Worker;
  class Fake extends EventTarget {
    onmessage: any = null; onerror: any = null;
    dead = false; canvas: OffscreenCanvas | null = null; known = new Set<number>(); guides = new Map<number, any>();
    show: any = null; kind = ''; drawing: any = null; picture: any = null; frame = 0; heard = 0;
    constructor() { super(); g.__workers++; g.__worker = this; }
    tell(message: unknown, parts: unknown[] = []) {
      this.heard = performance.now();
      if (!this.dead) this.onmessage?.(new MessageEvent('message', { data: [JSON.stringify(message), ...parts] }));
    }
    terminate() { this.dead = true; note('terminate'); }
    postMessage(data: any) {
      const fail = g.__setup.fail;
      if (data instanceof WebAssembly.Module) {
        if (fail?.how === 'incompatible' && fail.times-- > 0) setTimeout(() => this.onmessage?.(new MessageEvent('message', { data: 'incompatible' })), 20);
        else setTimeout(() => { this.tell('Ready'); this.tell({ Adapter: { label: 'Simulated GPU', software: false } }); }, g.__setup.startMs ?? 20);
        return;
      }
      if (data[0] === 'file') return; // the page's survey model
      const m = JSON.parse(data[0]);
      if (m === 'Canvas') this.canvas = data[1];
      else if (m === 'Hide') { this.show = null; note('hide'); }
      else if (m === 'RetryPacks') { this.broken = ''; this.draw(); }
      else if (m.Guide) { this.guides.set(m.Guide.key, JSON.parse(m.Guide.script)); note('guide', { scene: m.Guide.scene }); }
      else if (m.Packs || m.Preview) {
        const mask = (m.Packs ?? m.Preview).mask;
        setTimeout(() => this.tell({ Packs: { resident: Number.MAX_SAFE_INTEGER, generation: 1, failed: 0, view: mask, progress: null, loading: false, downloading: false } }), 5);
      } else if (m.Cancel) note('cancel');
      else if (m.Show) this.shown(m.Show);
      else if (m.Job) {
        note('job', { id: m.Job.id, slot: m.Job.slot });
        const [kind, work] = Object.entries(m.Job.work)[0] as [string, any];
        setTimeout(() => {
          if (kind === 'Warm') this.tell({ Done: { id: m.Job.id, outcome: 'Warm' } });
          else this.tell({ Done: { id: m.Job.id, outcome: { Pixels: [work.width, work.height] } } }, [new Uint8Array(work.width * work.height * 4).fill(120).buffer]);
        }, 5);
      }
    }
    /** The time of a view, as the worker's clock has it. */
    time(show = this.show) { const c = show.clock; const t = c.playing ? c.t + (wall() - c.at) / 1000 : c.t; return c.end === null ? t : Math.min(t, Math.max(c.end, c.t)); }
    shown(show: any) {
      this.show = show; this.kind = Object.keys(show.scene)[0];
      note('show', { id: show.id, kind: this.kind, show });
      if (performance.now() - this.heard > 500) this.tell('Alive');
      const { scene, size, labels } = show;
      this.look = JSON.stringify([scene, size, labels]);
      const s = g.__setup as Setup, fail = s.fail;
      if (fail && fail.times > 0 && (!fail.kind || fail.kind === this.kind) && !['incompatible', 'throw'].includes(fail.how) && !this.failing) {
        fail.times--; this.failing = true;
        note('inject', { how: fail.how, id: show.id });
        if (fail.how === 'silent') { this.dead = true; return; }
        setTimeout(() => {
          this.failing = false;
          if (fail.how === 'error') return void this.onerror?.(new Event('error', { cancelable: true }));
          this.broken = this.look;
          this.tell({ Failed: { id: show.id, message: fail.how === 'view' ? 'Could not load Heart.' : 'the GPU device was lost', fatal: fail.how === 'fatal' } });
        }, 30);
        return;
      }
      this.paint();
      this.draw();
    }
    painted = false; look = ''; broken = ''; failing = false; compiling: any = null;
    /** With the next display frame: the last picture, moved. Its left edge marks the camera. */
    paint() {
      if (this.frame) return;
      this.frame = requestAnimationFrame(() => {
        this.frame = 0;
        if (!this.canvas || !this.picture || !this.show || this.dead) return;
        const [w, h] = this.show.size;
        if (this.canvas.width !== w || this.canvas.height !== h) { this.canvas.width = w; this.canvas.height = h; }
        const c = this.canvas.getContext('2d')!;
        c.fillStyle = this.picture.color; c.fillRect(0, 0, w, h);
        let sum = 0; for (const v of JSON.stringify(this.show.scene.Body?.view ?? this.show.scene)) sum = (sum * 31 + v.charCodeAt(0)) % 360;
        c.fillStyle = `hsl(${sum} 90% 60%)`; c.fillRect(w * 0.42, h * 0.36, w * 0.08, h * 0.12);
        note('moved', { id: this.show.id });
        if (!this.painted) { this.painted = true; requestAnimationFrame(() => this.tell('Painted')); }
      });
    }
    /** One picture after another: small and quick first, then full and sharp. */
    draw() {
      if (this.drawing || !this.show || this.dead || this.broken === this.look || this.failing) return;
      const s = g.__setup as Setup, show = this.show, kind = this.kind, look = this.look;
      const key = show.scene.March?.shader ?? show.scene.Guide?.guide;
      if (key !== undefined && !this.known.has(key)) {
        if (this.compiling) return;
        const began = performance.now();
        this.compiling = setInterval(() => {
          const share = (performance.now() - began) / s.compileMs;
          if (this.dead) return clearInterval(this.compiling);
          if (share >= 1) { clearInterval(this.compiling); this.compiling = null; this.known.add(key); this.draw(); return; }
          this.tell({ Working: { id: this.show?.id ?? 0, phase: kind === 'Guide' ? { Loading: share } : 'Preparing' } });
        }, 30);
        return;
      }
      const runs = show.clock.playing && (show.clock.end === null || this.time() < show.clock.end);
      const p = this.picture, mine = p?.look === look && (runs || p.t === this.time());
      const samples = mine && !runs ? p.samples + 1 : 1;
      if (samples > 4) return;
      const full = kind === 'Body' ? s.bodyMs : s.sceneMs;
      // A picture somebody waits for is ready in time, however soft.
      const ms = samples === 1 ? Math.min(full, 8) : full / 4;
      this.drawing = setTimeout(() => {
        this.drawing = null;
        if (this.dead || !this.show) return;
        if (samples > 1 && look !== this.look) return this.draw();
        const t = this.time(show);
        this.picture = { look, samples, t, subject: show.subject, color: `hsl(${(show.id * 47) % 360} 70% ${kind === 'Body' ? 30 : 45}%)` };
        const first = show.id !== this.told; this.told = show.id;
        note('picture', { id: show.id, kind, show, t, first, samples });
        if (first || samples === 1 && performance.now() - this.news > 250) this.report(show, kind, t, samples);
        this.paint(); this.draw();
      }, runs ? Math.max(ms, 16) : ms);
    }
    told = 0; news = 0;
    report(show: any, kind: string, t: number, samples: number) {
      this.news = performance.now();
      const parts: unknown[] = []; let ids = null, anchors: any = null;
      if (kind === 'Body' && show.scene.Body.ids) { ids = show.scene.Body.ids; parts.push(new Uint16Array(ids[0] * ids[1]).fill(1).buffer); }
      if (kind === 'March') anchors = [];
      if (kind === 'Guide') {
        // The step's labels as upright bands, from left to right.
        const n = this.guides.get(show.scene.Guide.guide).steps[show.scene.Guide.pose.step].labels.length;
        if (show.labels) anchors = Array.from({ length: n }, (_, i) => ({ id: i + 1, at: [0.3 + (0.4 * (i + 0.5)) / n, 0.5], point: [0, 0, 0], area: 900 }));
        const cells = new Uint16Array(160 * 100);
        for (let i = 0; i < cells.length; i++) { const x = ((i % 160) + 0.5) / 160; if (x > 0.3 && x < 0.7) cells[i] = 1 + Math.floor(((x - 0.3) / 0.4) * n); }
        ids = [160, 100]; parts.push(cells.buffer);
      }
      this.tell({ Shown: { id: show.id, news: { t, ids, anchors, pixels: show.size[0] * show.size[1], sharp: true, samples, gpu_ms: null } } }, parts);
    }
  }
  g.Worker = function (url: string, options: any) {
    if (options?.name !== 'OCULUM renderer') return new Real(url, options);
    if (setup.fail?.how === 'throw' && setup.fail.times-- > 0) throw new Error('blocked');
    return new Fake();
  };
  // No ray marcher may be compiled on the page's own device.
  const D = g.GPUDevice?.prototype;
  if (D) {
    const code = new WeakMap();
    const module = D.createShaderModule;
    D.createShaderModule = function (d: any) { const m = module.call(this, d); code.set(m, d.code); return m; };
    for (const name of ['createRenderPipeline', 'createRenderPipelineAsync', 'createComputePipeline', 'createComputePipelineAsync']) {
      const real = D[name];
      D[name] = function (d: any) {
        if (/fn sdf\s*\(/.test(code.get((d.fragment ?? d.compute ?? d.vertex).module) ?? '')) g.__windowScenes.push(name);
        return real.call(this, d);
      };
    }
  }
}

/* ------------------------------------ pictures ----------------------------------- */

interface Picture { w: number; h: number; px: Uint8Array; bpp: number; at: number }
/** Decodes an 8-bit RGB(A) PNG, as Chrome's screencast sends. */
function png(data: Buffer, at: number): Picture {
  let w = 0, h = 0, bpp = 4; const idat: Buffer[] = [];
  for (let p = 8; p < data.length;) {
    const n = data.readUInt32BE(p), type = data.toString('latin1', p + 4, p + 8), body = data.subarray(p + 8, p + 8 + n);
    if (type === 'IHDR') { w = body.readUInt32BE(0); h = body.readUInt32BE(4); bpp = body[9] === 6 ? 4 : 3; }
    if (type === 'IDAT') idat.push(body);
    p += n + 12;
  }
  const raw = inflateSync(Buffer.concat(idat)), row = w * bpp, px = new Uint8Array(row * h);
  for (let y = 0; y < h; y++) {
    const f = raw[y * (row + 1)];
    for (let x = 0; x < row; x++) {
      const v = raw[y * (row + 1) + 1 + x], a = x >= bpp ? px[y * row + x - bpp] : 0, b = y ? px[(y - 1) * row + x] : 0, c = x >= bpp && y ? px[(y - 1) * row + x - bpp] : 0;
      const pa = Math.abs(b - c), pb = Math.abs(a - c), pc = Math.abs(a + b - 2 * c);
      px[y * row + x] = v + [0, a, b, (a + b) >> 1, pa <= pb && pa <= pc ? a : pb <= pc ? b : c][f];
    }
  }
  return { w, h, px, bpp, at };
}
/** Mean colour of a region given in page points. */
function mean(p: Picture, [x0, y0, x1, y1]: number[]) {
  const k = p.w / W, sum = [0, 0, 0]; let n = 0;
  for (let y = Math.floor(y0 * k); y < Math.min(p.h, y1 * k); y++) for (let x = Math.floor(x0 * k); x < Math.min(p.w, x1 * k); x++) {
    for (let c = 0; c < 3; c++) sum[c] += p.px[(y * p.w + x) * p.bpp + c];
    n++;
  }
  return sum.map(s => s / Math.max(1, n));
}
/** The part of the stage without rail, card, controls and labels. */
const STAGE = [350, 200, 470, 330];
const differ = (a: number[], b: number[]) => Math.max(...a.map((v, i) => Math.abs(v - b[i])));

/* ------------------------------------ the page ----------------------------------- */

type Session = Awaited<ReturnType<typeof open>>;
async function open(setup: Partial<Setup> = {}, real = false, calm = false, before?: (page: any) => Promise<void>) {
  const browser = await chromium.launch({ executablePath, headless: true, args: [
    '--no-sandbox', '--disable-dev-shm-usage', ...(bare ? [] : ['--enable-unsafe-webgpu']), '--disable-gpu-watchdog',
    '--disable-background-timer-throttling', '--disable-renderer-backgrounding', ...software,
  ] });
  const page = await browser.newPage({ viewport: { width: W, height: H }, serviceWorkers: 'block', reducedMotion: calm ? 'reduce' : 'no-preference' });
  page.setDefaultTimeout(real ? 240_000 : 60_000);
  const errors: string[] = [];
  page.on('pageerror', (e: Error) => errors.push(e.message.slice(0, 300)));
  page.on('console', (m: any) => { if (m.type() === 'error') errors.push(m.text().slice(0, 300)); if (process.env.VERBOSE) console.log('  |', m.text().slice(0, 300)); });
  if (!real) await page.addInitScript(simulate, { sceneMs: 40, bodyMs: 10, compileMs: 60, ...setup });
  await before?.(page);
  await page.goto(opt.url!, { waitUntil: 'domcontentloaded' });
  const cdp = await page.context().newCDPSession(page);
  const frames: Picture[] = [];
  const keep = { on: false };
  cdp.on('Page.screencastFrame', (f: any) => {
    cdp.send('Page.screencastFrameAck', { sessionId: f.sessionId }).catch(() => {});
    if (keep.on) frames.push(png(Buffer.from(f.data, 'base64'), f.metadata.timestamp * 1000));
  });
  const epoch = await page.evaluate(() => performance.timeOrigin);
  const log = (): Promise<Entry[]> => page.evaluate(() => (globalThis as any).__log);
  const now = (): Promise<number> => page.evaluate(() => performance.now());
  const button = (name: string | RegExp) => page.getByRole('button', typeof name === 'string' ? { name, exact: true } : { name }).first();
  return {
    page, browser, errors, frames, log, now, button,
    revealed: () => page.waitForFunction(() => (globalThis as any).__oculumRevealed && (globalThis as any).__oculum.firstBodyMs > 0),
    async press(name: string | RegExp) {
      const b = button(name); await b.waitFor({ state: 'attached' });
      let r = await b.boundingBox();
      // Further down in the rail: scroll there first, as a reader would.
      for (let i = 0; i < 20 && r.y + r.height > H - 30 && r.x < 300; i++) { await page.mouse.move(120, 400); await page.mouse.wheel(0, 90); await sleep(150); r = await b.boundingBox(); }
      const at = Date.now();
      await page.mouse.click(r.x + r.width / 2, r.y + r.height / 2);
      return at;
    },
    async record(on: boolean) {
      if (on) { frames.length = 0; keep.on = true; await cdp.send('Page.startScreencast', { format: 'png', maxWidth: 450, everyNthFrame: 1 }); }
      else { keep.on = false; await cdp.send('Page.stopScreencast'); }
    },
    /** Pictures the page received since `from` (page clock). */
    async drawn(from = 0, kind?: string) {
      return (await log()).filter(e => e.at >= from && e.what === 'picture' && (!kind || e.kind === kind));
    },
    async until(what: string, test: () => Promise<unknown> | unknown, ms = 10_000) {
      const end = Date.now() + ms;
      for (;;) { const v = await test(); if (v) return v; if (Date.now() > end) throw new Error(`not within ${ms} ms: ${what}`); await sleep(40); }
    },
    shot: async (name: string) => png(await page.screenshot({ path: `${opt.out}/${name}.png` }), Date.now()),
    epoch,
    close: () => Promise.race([browser.close(), sleep(4000)]),
  };
}

const report: Record<string, unknown> = {};
let failures = 0;
function check(ok: unknown, message: string) { if (!ok) throw new Error(message); }
async function scenario(name: string, setup: Partial<Setup>, run: (s: Session) => Promise<unknown>, expectErrors = false, calm = false) {
  if (!simulated || (opt.only && !opt.only.split(',').includes(name))) return;
  const s = await open(setup, false, calm);
  try {
    const result = await run(s);
    check(expectErrors || s.errors.length === 0, `page errors: ${s.errors.join(' | ')}`);
    report[name] = { passed: true, ...(result as object) };
    console.log(`ok    ${name}`, JSON.stringify(result ?? {}));
  } catch (e) {
    failures++;
    await s.shot(`${name}-failed`).catch(() => {});
    const tail = (await s.log().catch(() => [])).slice(-12).map(({ show, ...rest }) => JSON.stringify(rest));
    report[name] = { passed: false, error: String(e), tail };
    console.log(`FAIL  ${name}: ${e}\n      ${tail.join('\n      ')}`);
  }
  await s.close();
}

/** Opens the ray-marched kidney scenes: system, organ, first level. */
async function openScene(s: Session) {
  await s.revealed();
  await s.press('Urinary');
  await s.press('Left kidney');
  await s.button('Renal cortex').waitFor({ state: 'attached' });
  await sleep(700);
  await s.press('Renal cortex');
  await s.until('a first scene picture', async () => (await s.drawn(0, 'March')).length);
}
const rested = async (s: Session) => { // no new picture for a while
  let last = -1;
  await s.until('rest', async () => { const n = (await s.drawn()).length; const quiet = n === last; last = n; if (quiet) return true; await sleep(700); }, 20_000);
};
/** The clear part of the stage, where the simulated worker paints a patch for each camera. */
const PATCH = [390, 235, 440, 285];
/** Time (epoch, ms) of the first recorded frame after `at` whose patch differs from the one before. */
const firstChange = (s: Session, at: number, area = PATCH) => {
  const before = s.frames.filter(f => f.at <= at).at(-1) ?? s.frames[0];
  return s.frames.find(f => f.at > at && differ(mean(f, area), mean(before, area)) > 12)?.at;
};

/* ------------------------------------ scenarios ---------------------------------- */

// RENDER-1: open a diagram while a scene is being drawn, come back: the scene must appear.
await scenario('round-trip', { sceneMs: 2500 }, async s => {
  await openScene(s);
  await s.page.mouse.move(420, 260); await s.page.mouse.down(); await s.page.mouse.move(470, 270, { steps: 3 }); await s.page.mouse.up();
  await sleep(120);
  await s.press('Illustrated guide');
  await s.until('the worker to rest behind the diagram', async () => (await s.log()).some(e => e.what === 'hide'));
  const from = await s.now();
  await s.press(/^(Back|Close|Kidney)/);
  await s.until('a scene picture after coming back', async () => (await s.drawn(from, 'March')).length, 8_000);
});

// RENDER-2, 8: a drag is visible while it happens, also when a picture takes seconds.
for (const [name, sceneMs] of [['drag', 40], ['drag-slow', 4000]] as const) await scenario(name, { sceneMs }, async s => {
  await openScene(s); await sleep(1200);
  await s.record(true); await sleep(200);
  const from = await s.now(), t0 = Date.now();
  await s.page.mouse.move(420, 260); await s.page.mouse.down();
  while (Date.now() - t0 < 2000) { const t = (Date.now() - t0) / 2000; await s.page.mouse.move(420 + 160 * t, 260 + 30 * Math.sin(6 * t)); await sleep(8); }
  const to = await s.now(), released = Date.now();
  await s.page.mouse.up(); await sleep(sceneMs > 1000 ? 6000 : 700); await s.record(false);
  const views = (await s.log()).filter(e => e.what === 'show' && e.at >= from && e.at <= to).length;
  const moved = (await s.log()).filter(e => e.what === 'moved' && e.at >= from && e.at <= to).length;
  let seen = 0, last = [0, 0, 0], gap = 0, at = s.epoch + from;
  for (const f of s.frames.filter(f => f.at > s.epoch + from && f.at < s.epoch + to)) { const c = mean(f, PATCH); if (differ(c, last) > 6) { seen++; last = c; gap = Math.max(gap, f.at - at); at = f.at; } }
  const sharp = (await s.drawn(to)).find(e => e.samples === 4);
  check(moved >= 40, `the stage moved only ${moved} times in 2 s`);
  check(seen >= 15, `only ${seen} different pictures on screen`);
  check(gap < 350, `nothing changed for ${Math.round(gap)} ms during the drag`);
  return { views, moved, onScreen: seen, longestGapMs: Math.round(gap), releaseToSharpMs: sharp ? Math.round(sharp.at - to) : null, released: undefined && released };
});

// The owner's rule: input to the first changed pixel, whatever the renderer is doing.
await scenario('input-to-pixel', { sceneMs: 4000 }, async s => {
  await openScene(s); await sleep(1500);
  const all: number[] = [];
  for (let i = 0; i < 8; i++) {
    await s.page.mouse.move(420, 260); await s.page.mouse.down(); await s.page.mouse.move(424, 262); await sleep(350);
    await s.record(true); await sleep(250);
    const at = Date.now(); await s.page.mouse.move(470 + 3 * i, 270); await sleep(450);
    await s.record(false); await s.page.mouse.up();
    const change = firstChange(s, at); if (change) all.push(change - at);
    await sleep(150);
  }
  all.sort((a, b) => a - b);
  check(all.length >= 6, `only ${all.length} of 8 moves were seen`);
  const median = Math.round(all[all.length >> 1]), worst = Math.round(all.at(-1)!);
  check(median < 120, `${median} ms from input to a changed pixel`);
  return { medianMs: median, worstMs: worst };
});

// RENDER-4: the page's own device never compiles a ray marcher, on any way in or out.
await scenario('window-device', {}, async s => {
  await openScene(s);
  await sleep(900); await s.press('Back'); await sleep(900);
  await s.press('Whole body'); await sleep(500);
  await s.press('Cardiovascular'); await s.press('Heart');
  await sleep(900); await s.press(/^Explore|chambers/i).catch(() => {});
  for (let i = 0; i < 3; i++) { await sleep(900); await s.button(/^Explore/).click({ timeout: 2000 }).catch(() => {}); }
  for (let i = 0; i < 3; i++) { await sleep(700); await s.press('Back').catch(() => {}); }
  const found = await s.page.evaluate(() => (globalThis as any).__windowScenes);
  check(found.length === 0, `ray marchers on the page's device: ${found}`);
  return { scenePictures: (await s.drawn(0, 'March')).length };
});

// RENDER-6: the scene's clock is the wall clock, and the page's copy never makes it jump.
for (const [name, sceneMs] of [['time-fast', 12], ['time-slow', 700]] as const) await scenario(name, { sceneMs }, async s => {
  await openScene(s); await sleep(1500);
  const from = await s.now(); await sleep(6000);
  const all = await s.drawn(from, 'March');
  check(all.length >= 3, `only ${all.length} pictures in 6 s`);
  const wall = (all.at(-1)!.at - all[0].at) / 1000, scene = all.at(-1)!.t! - all[0].t!;
  check(Math.abs(wall - scene) < 0.15, `${scene.toFixed(2)} s of the scene in ${wall.toFixed(2)} s`);
  const views = (await s.log()).filter(e => e.what === 'show' && e.at >= from).length;
  check(views <= 3, `the page repeated itself ${views} times while nothing changed`);
  // Something that redraws the interface must not move the clock.
  await s.page.mouse.move(700, 300); await s.page.mouse.move(60, 200); await sleep(500);
  const later = (await s.drawn(from, 'March')).at(-1)!;
  check(Math.abs((later.at - all[0].at) / 1000 - (later.t! - all[0].t!)) < 0.15, 'the clock jumped');
  return { wall, scene, pictures: all.length };
});

// RENDER-13: the stage is never empty after the first picture, however slow the next one is.
await scenario('never-blank', { sceneMs: 6000, bodyMs: 700, compileMs: 1500 }, async s => {
  await s.revealed(); await sleep(900);
  await s.record(true);
  for (const name of ['Urinary', 'Left kidney', 'Renal cortex']) { await s.press(name); await sleep(1300); }
  for (const name of ['Back', 'Back', 'Whole body']) { await s.press(name); await sleep(1100); }
  await s.record(false);
  const dark = s.frames.filter(f => Math.max(...mean(f, STAGE)) < 24);
  check(s.frames.length > 10, `only ${s.frames.length} frames`);
  check(dark.length === 0, `${dark.length} of ${s.frames.length} frames show an empty stage`);
  return { frames: s.frames.length };
});

// RENDER-8, 3: the interface answers at once, however long the next picture takes.
await scenario('first-pixel', { sceneMs: 4000, bodyMs: 900, compileMs: 2500 }, async s => {
  await s.revealed(); await sleep(1500);
  const out: Record<string, number> = {};
  for (const name of ['Urinary', 'Left kidney', 'Renal cortex', 'Back']) {
    await s.button(name).waitFor({ state: 'attached' }); await sleep(1800);
    await s.page.mouse.move(5, 300); await sleep(300);
    await s.record(true); await sleep(250);
    const at = await s.press(name); await sleep(1200); await s.record(false);
    const before = s.frames.filter(f => f.at <= at).at(-1) ?? s.frames[0];
    const changed = s.frames.find(f => f.at > at && f.px.some((v, i) => Math.abs(v - before.px[i]) > 24));
    out[name] = changed ? Math.round(changed.at - at) : -1;
  }
  check(Object.values(out).every(ms => ms >= 0 && ms < 500), `first changed pixel (ms): ${JSON.stringify(out)}`);
  return out;
});

// What the page does for a visit, not how long that takes: this can be compared between two builds on
// a busy machine. Only asked for by name (--only work).
if (opt.only?.split(',').includes('work')) await scenario('work', { sceneMs: 40 }, async s => {
  await s.revealed(); await sleep(2500);
  const cdp = await s.page.context().newCDPSession(s.page); await cdp.send('Performance.enable');
  const state = async () => {
    const all = Object.fromEntries((await cdp.send('Performance.getMetrics')).metrics.map((m: any) => [m.name, m.value]));
    const own = await s.page.evaluate(() => {
      const log = (globalThis as any).__log as Entry[], n = (what: string) => log.filter(e => e.what === what).length;
      return { frames: (globalThis as any).__oculum.frames, messages: n('show') + n('job') + n('cancel') + n('hide'), pictures: n('picture') };
    });
    return { script: all.ScriptDuration * 1e3, task: all.TaskDuration * 1e3, layout: (all.LayoutDuration + all.RecalcStyleDuration) * 1e3, ...own };
  };
  type State = Awaited<ReturnType<typeof state>>;
  const out: Record<string, State> = {};
  const during = async (name: string, act: () => Promise<unknown>) => {
    const a = await state(); await act(); const b = await state();
    out[name] = Object.fromEntries(Object.entries(b).map(([k, v]) => [k, Math.round((v - (a as any)[k]) * 10) / 10])) as State;
  };
  for (const name of ['Urinary', 'Left kidney', 'Renal cortex']) {
    await s.button(name).waitFor({ state: 'attached' }); await sleep(1500);
    await during(name, async () => {
      const from = await s.now(); await s.press(name);
      await s.until('a picture of it', async () => (await s.drawn(from)).some(e => e.first), 60_000);
      await sleep(1000);
    });
  }
  // The same 100 moves for every build, however slow the machine is.
  await during('drag', async () => {
    await s.page.mouse.move(420, 300); await s.page.mouse.down();
    for (let i = 1; i <= 100; i++) { await s.page.mouse.move(420 + 60 * Math.sin(i / 8), 300 + i * 0.3); await sleep(20); }
    await s.page.mouse.up(); await sleep(400);
  });
  await during('Back', async () => { await s.press('Back'); await sleep(1500); });
  return out;
});

// RENDER-9: a breathing body costs the page nothing: news about the same view draws no frame. The
// limit leaves room for a view or two that are sent late, and their frames.
await scenario('quiet-page', {}, async s => {
  await s.revealed(); await sleep(2500);
  // The brand writes itself first, on a slow machine for longer. It is over when a second goes by
  // with hardly a frame.
  for (let i = 0, last = -99; i < 20; i++) { const n = await s.page.evaluate(() => (globalThis as any).__oculum?.frames ?? 0); if (n - last < 8) break; last = n; await sleep(1000); }
  const frames = () => s.page.evaluate(() => (globalThis as any).__oculum?.frames ?? 0);
  check(await s.page.evaluate(() => (globalThis as any).__oculum?.summary?.['preview-over']?.n) === 1, 'the preview is still on the stage');
  const from = await s.now(), n = await frames(); await sleep(4000);
  const pictures = (await s.drawn(from, 'Body')).length, drawn = await frames() - n;
  const views = (await s.log()).filter(e => e.what === 'show' && e.at >= from).length;
  check(pictures > 60, `only ${pictures} pictures in 4 s`);
  check(views <= 3 && drawn <= 12, `the page sent ${views} views and drew ${drawn} frames while only the body breathed`);
  return { pictures, views, pageFrames: drawn };
});

// A slow device: the page has long been quiet when the first picture comes. The preview goes then.
await scenario('late-worker', { startMs: 26_000 }, async s => {
  await s.until('a picture', async () => (await s.drawn(0, 'Body')).length, 60_000);
  const ms = await s.until('the end of the preview', () => s.page.evaluate(() => (globalThis as any).__oculum?.summary?.['preview-over']?.n === 1), 5_000).then(() => s.now());
  return { atMs: Math.round(ms) };
});

// RENDER-12: every failure ends in a picture or in a Retry button above the last picture.
for (const [name, fail, newWorkers] of [
  ['fails-once', { how: 'fatal', times: 1, kind: 'March' }, 1],
  ['worker-error', { how: 'error', times: 1, kind: 'March' }, 1],
  ['worker-silent', { how: 'silent', times: 1, kind: 'March' }, 1],
] as const) await scenario(name, { fail: { ...fail } }, async s => {
  await s.revealed(); await sleep(600);
  await s.record(true);
  await openScene(s).catch(e => { if (fail.how !== 'silent') throw e; });
  const injected = ((await s.log()).find(e => e.what === 'inject'))!;
  const next = await s.until('a picture after the failure', async () => (await s.drawn(injected.at, 'March'))[0], 25_000) as Entry;
  await sleep(300); await s.record(false);
  const dark = s.frames.filter(f => Math.max(...mean(f, STAGE)) < 24);
  for (const [i, f] of dark.entries()) await Bun.write(`${opt.out}/${name}-empty-${i}.png`, encode(f.w, f.h, (x, y) => [...f.px.subarray((y * f.w + x) * f.bpp, (y * f.w + x) * f.bpp + 3)]));
  check(dark.length === 0, `${dark.length} of ${s.frames.length} frames (number ${dark.map(f => s.frames.indexOf(f))}) show an empty stage: ${dark.map(f => Math.round(f.at - s.epoch - injected.at))} ms after the failure`);
  const workers = await s.page.evaluate(() => (globalThis as any).__workers);
  check(workers === 1 + newWorkers, `${workers} workers`);
  const ms = next.at - injected.at;
  check(ms < (fail.how === 'silent' ? 19_000 : 2_000), `took ${Math.round(ms)} ms`);
  return { recoveredMs: Math.round(ms) };
}, true);
await scenario('gives-up', { fail: { how: 'fatal', times: 2, kind: 'March' } }, async s => {
  await s.revealed(); await s.press('Urinary'); await s.press('Left kidney');
  await s.button('Renal cortex').waitFor({ state: 'attached' }); await sleep(700);
  await s.press('Renal cortex');
  await s.button('Retry').waitFor({ state: 'attached' });
  await sleep(400);
  check(Math.max(...mean(await s.shot('gives-up'), STAGE)) > 24, 'the last picture is gone');
  const from = await s.now();
  await s.press('Retry');
  await s.until('a picture after Retry', async () => (await s.drawn(from, 'March')).length, 4_000);
  check(await s.button('Retry').count() === 0, 'Retry is still shown');
}, true);
await scenario('mesh-missing', {}, async s => {
  await s.revealed(); await s.press('Urinary'); await s.button('Left kidney').waitFor({ state: 'attached' }); await sleep(900);
  await s.page.evaluate(() => { (globalThis as any).__setup.fail = { how: 'view', times: 1e6, kind: 'Body' }; });
  await s.press('Left kidney');
  await s.button('Retry').waitFor({ state: 'attached' });
  await s.page.evaluate(() => { (globalThis as any).__setup.fail = undefined; });
  const from = await s.now();
  await s.press('Retry');
  await s.until('a picture after Retry', async () => (await s.drawn(from, 'Body')).length, 4_000);
  check(await s.page.evaluate(() => (globalThis as any).__workers) === 1, 'a missing mesh restarted the worker');
}, true);
await scenario('old-module', { fail: { how: 'incompatible', times: 9 } }, async s => {
  await s.page.getByText(/Reload the page/).first().waitFor({ state: 'attached' });
}, true);
await scenario('no-worker', { fail: { how: 'throw', times: 1 } }, async s => {
  await s.until('a picture', async () => (await s.drawn(0, 'Body')).length, 40_000);
}, true);

/* ------------------------------------ mesh guides --------------------------------- */

// Needs a build whose knee guide names a mesh scene; the script comes from the served files.
const guideUrl = new URL('packs/zoom-knee-surgery/guide.json', opt.url!);
const guide = !simulated ? null : await fetch(guideUrl).then(r => (r.ok ? r.json() : null)).catch(() => null) as any;
if (!guide && simulated) console.log(`skip  mesh guides: no ${guideUrl.pathname}`);
const at = (key: string) => guide.steps.findIndex((s: any) => s.key === key);
const pose = (e: Entry) => e.show.scene.Guide.pose;
const guided = guide ? scenario : async () => {};
async function openGuide(s: Session) {
  await s.revealed();
  await s.page.keyboard.press('/'); await sleep(400); await s.page.keyboard.type('knee replacement'); await sleep(600);
  await s.press(/knee replacement/i);
  await s.until('a first guide picture', async () => (await s.drawn(0, 'Guide')).length, 15_000);
}
const goStep = (s: Session, key: string) => s.press(new RegExp(`^Step ${at(key) + 1} of `));

// The start page with its still picture of the body covers the app until the stage has something to
// show. That can be a guide: the keyboard reaches the app under the cover. The cover has to go then as
// well, and must not lie on the guide.
const covered = (s: Session) => s.page.evaluate(() => { const e = document.getElementById('boot'); return !!e && !e.classList.contains('gone'); });
for (const way of ['under', 'back', 'again', 'after'] as const) await guided(`guide-uncovered-${way}`, { startMs: 6_000, sceneMs: 8, bodyMs: 30 }, async s => {
  await s.page.waitForFunction(() => (globalThis as any).__oculum?.frames > 0);
  const find = async () => {
    const from = await s.now();
    await s.page.keyboard.press('/'); await sleep(500); await s.page.keyboard.type('knee replacement'); await sleep(700);
    await s.page.keyboard.press('Enter'); await sleep(500);
    const open = async () => (await s.log()).some(e => e.what === 'guide') || !await s.button('Search anatomy').count() || await s.page.getByRole('button', { name: /^Step 1 of / }).count();
    // A mouse cannot reach the result under the cover, a screen reader can.
    if (!await open()) await s.button(/knee replacement/i).dispatchEvent('click');
    return from;
  };
  if (way === 'after') await s.revealed(); else check(await covered(s), 'the cover had gone already, so this tests nothing');
  let from = await find();
  if (way === 'back') { await s.button('Back').dispatchEvent('click'); from = await s.now(); }
  if (way === 'again') { await s.button('Back').dispatchEvent('click'); await sleep(500); from = await find(); }
  const kind = way === 'back' ? 'Body' : 'Guide';
  await s.until(`a picture of the ${kind}`, async () => (await s.drawn(from, kind)).length, 25_000);
  const drawn = await s.now();
  await s.until('the cover goes', async () => !await covered(s), 35_000);
  const ms = Math.round(await s.now() - drawn);
  check(ms < 5_000, `the start page lay over the ${kind} for ${ms} ms`);
  return { ms };
});

// A change of step is one movement, and Back during it turns round where it is.
await guided('guide-steps', { sceneMs: 8 }, async s => {
  await openGuide(s); await sleep(1500);
  const shows = async (from: number) => (await s.log()).filter(e => e.what === 'show' && e.kind === 'Guide' && e.at >= from);
  const from = await s.now();
  await goStep(s, 'planning'); await sleep(1600);
  const change = (await shows(from)).filter(e => pose(e).from), progress = change.map(e => pose(e).from[2]);
  check(change.length >= 10, `only ${change.length} pictures of the change`);
  check(change.every(e => pose(e).from[0] === at('overview') && pose(e).step === at('planning') && e.show.joins), 'the change names the wrong steps');
  check(progress.every((v, i) => !i || v >= progress[i - 1]), `progress goes back: ${progress}`);
  const turn = await s.now();
  await goStep(s, 'approach'); await sleep(350); await goStep(s, 'planning'); await sleep(1200);
  const back = (await shows(turn)).filter(e => pose(e).from);
  const last = back.filter(e => pose(e).step === at('approach')).at(-1), first = back.find(e => pose(e).step === at('planning'));
  check(last && first && Math.abs(1 - pose(first).from[2] - pose(last).from[2]) < 0.25, 'Back during a change jumps');
  return { pictures: change.length };
});

// `once`: plays from the start when entered, holds its last moment, gets sharp, and rests.
await guided('guide-once', { sceneMs: 8 }, async s => {
  await openGuide(s); await sleep(800);
  const step = guide.steps[at('closure')];
  check(step.once, 'closure should play once');
  const from = await s.now();
  await goStep(s, 'closure'); await sleep(step.seconds * 1000 + 2500);
  // It plays from the first picture of the change on.
  const all = (await s.drawn(from, 'Guide')).filter(e => pose(e).step === at('closure') && e.show.clock.playing);
  check(all.length > 20 && all[0].t! < 0.3, `starts at ${all[0]?.t} s`);
  const before = all.filter(e => e.t! < step.seconds), wall = (before.at(-1)!.at - before[0].at) / 1000, scene = before.at(-1)!.t! - before[0].t!;
  check(Math.abs(wall - scene) < 0.2, `${scene} s of the step in ${wall} s`);
  check(all.at(-1)!.t === step.seconds && all.at(-1)!.samples === 4, `ends at ${all.at(-1)!.t} s with ${all.at(-1)!.samples} samples`);
  const n = (await s.drawn()).length; await sleep(1500);
  check((await s.drawn()).length === n, 'it draws on after the end');
  const again = await s.now();
  await s.press('Play this step again'); await sleep(700);
  const replay = await s.drawn(again, 'Guide');
  check(replay.length > 5 && replay.find(e => e.show.clock.playing)!.t! < 0.4, `Replay starts at ${replay[0]?.t}`);
  return { pictures: before.length, seconds: scene };
});

// Pause holds the moment; a step entered while paused shows what its text describes.
await guided('guide-pause', { sceneMs: 8 }, async s => {
  await openGuide(s); await goStep(s, 'approach'); await sleep(2600);
  await s.press('Pause the animation'); await rested(s);
  const held = (await s.drawn(0, 'Guide')).at(-1)!;
  check(held.samples === 4 && held.t! > 0.5 && held.t! < 4, `holds ${held.t} s`);
  await goStep(s, 'final'); await rested(s);
  const still = (await s.drawn(0, 'Guide')).at(-1)!;
  check(Math.abs(still.t! - guide.steps[at('final')].still) < 1e-3, `shows ${still.t} s while paused`);
  await s.press('Play the animation'); await sleep(700);
  const played = (await s.drawn(0, 'Guide')).at(-1)!;
  check(played.t! < 1.2, `plays from ${played.t} s`);
});
await guided('guide-calm', { sceneMs: 8 }, async s => {
  await openGuide(s); await goStep(s, 'final'); await rested(s);
  const all = await s.drawn(0, 'Guide');
  check(all.every(e => !pose(e).from && Math.abs(e.t! - guide.steps[pose(e).step].still) < 1e-3), 'something moves with reduced motion');
  check(pose(all.at(-1)!).step === at('final') && all.at(-1)!.samples === 4, 'the still is not refined');
}, false, true);

// Tapping a structure selects its row and marks it; a drag does not.
await guided('guide-pick', { sceneMs: 8 }, async s => {
  await openGuide(s); await goStep(s, 'trial'); await sleep(1500);
  await s.press('Pause the animation'); await rested(s);
  let from = await s.now();
  await s.page.mouse.click(W * 0.36, H * 0.5);
  await s.until('a marked structure', async () => (await s.drawn(from, 'Guide')).some(e => pose(e).highlight === 1));
  from = await s.now();
  await s.page.mouse.move(W * 0.5, H * 0.45); await s.page.mouse.down(); await s.page.mouse.move(W * 0.6, H * 0.45, { steps: 10 }); await s.page.mouse.up();
  await rested(s);
  const drag = (await s.log()).filter(e => e.what === 'show' && e.at >= from);
  check(drag.every(e => pose(e).highlight === 1), 'a drag changed the selection');
  check(new Set(drag.map(e => pose(e).orbit[0])).size >= 4, 'the drag was not drawn');
  await s.shot('guide-pick');
});

/* ------------------------------------ device classes ------------------------------ */

/** Encodes RGB pixels as PNG. */
function encode(w: number, h: number, at: (x: number, y: number) => number[]) {
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) raw.set(at(x, y), y * (w * 3 + 1) + 1 + x * 3);
  const chunk = (type: string, data: Buffer) => { const body = Buffer.concat([Buffer.from(type), data]), n = Buffer.alloc(4), c = Buffer.alloc(4); n.writeUInt32BE(data.length); c.writeUInt32BE(crc32(body)); return Buffer.concat([n, body, c]); };
  const head = Buffer.alloc(13); head.writeUInt32BE(w, 0); head.writeUInt32BE(h, 4); head[8] = 8; head[9] = 2;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', head), chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}
/** Serves a film of the whole body and one system: a disc whose place and colour show the angle.
 *  And the one of the knee guide, if there is one. */
async function serveFilm(page: any) {
  const steps: any[] = [], files = new Map<string, Buffer>(), all = new Map<string, Buffer>();
  if (opt.film) for await (const f of new Bun.Glob('**/*.{avif,json}').scan(opt.film)) all.set(`packs/zoom-knee-surgery/film/${f}`, Buffer.from(await Bun.file(`${opt.film}/${f}`).arrayBuffer()));
  for (const [step, hue] of [['home', 0], ['urinary', 90]] as const) {
    const pictures: any[] = [];
    steps.push({ key: step, view: { centre: [0, 0.87, 0], half: 0.95 }, orbit: { time: 0, pictures } });
    for (let yaw = -60; yaw <= 60; yaw += 15) {
      const file = `${step}/${yaw}.png`;
      pictures.push({ file, yaw, pitch: 0 });
      files.set(file, encode(360, 240, (x, y) => (Math.hypot(x - 180 - yaw, y - 120) < 60 ? [230, 120 + yaw, 60 + hue] : [30 + hue / 2, 50 + y / 4, 80])));
    }
  }
  files.set('manifest.json', Buffer.from(JSON.stringify({ schema: 1, size: [360, 240], background: '#0b0d11', steps })));
  for (const [name, body] of files) all.set(`packs/atlas/film/${name}`, body);
  await page.context().route('**/film/**', (route: any) => {
    const body = all.get(new URL(route.request().url()).pathname.replace(/^.*?(?=packs\/)/, ''));
    return body ? route.fulfill({ body }) : route.fulfill({ status: 404 });
  });
  // The renderer loads only what is in the list of the build's files.
  await page.context().route('**/files.json', async (route: any) => {
    const list = await (await route.fetch()).json();
    for (const [name, body] of all) list.files[name] = [createHash('sha256').update(body).digest('base64'), body.length];
    await route.fulfill({ json: list });
  });
}
if (opt.device) {
  const gaveUp: string[] = [];
  const s = await open({}, true, false, async page => {
    page.on('console', (m: any) => { if (/does not answer|invalid layout/.test(m.text())) gaveUp.push(m.text().slice(0, 200)); });
    await serveFilm(page);
    if (opt.device === 'disguised') await page.context().route('**/render.js', async (route: any) => {
      // Workers get no init scripts, so the disguise is put on in the file they load.
      const file = await (await route.fetch()).text();
      await route.fulfill({ contentType: 'text/javascript', body: `for (const [k, v] of Object.entries({ vendor: 'acme', architecture: 'fast', device: '', description: '', isFallbackAdapter: false })) Object.defineProperty(GPUAdapterInfo.prototype, k, { get: () => v });\n${file}` });
    });
  });
  const out: Record<string, unknown> = {};
  const summary = () => s.page.evaluate(() => (globalThis as any).__oculum?.summary ?? {});
  const source = async () => (await summary())['stage-source'];
  /** Turns the body for `ms`; reports what was seen on the stage. */
  const drag = async (ms: number) => {
    await s.record(true); await sleep(300);
    const from = Date.now(); let x = 420, worst = 0, last = from;
    await s.page.mouse.move(x, 300); await s.page.mouse.down();
    while (Date.now() - from < ms) { const t = (Date.now() - from) / ms; x = 420 + 180 * Math.sin(Math.PI * 1.5 * t); await s.page.mouse.move(x, 300); await sleep(12); worst = Math.max(worst, Date.now() - last); last = Date.now(); }
    await s.page.mouse.up(); await sleep(400); await s.record(false);
    let seen = 0, color = [0, 0, 0], gap = 0, at = from, dark = 0;
    for (const f of s.frames.filter(f => f.at > from && f.at < from + ms)) { const c = mean(f, [330, 180, 520, 420]); if (Math.max(...c) < 14) dark++; if (differ(c, color) > 2) { seen++; color = c; gap = Math.max(gap, f.at - at); at = f.at; } }
    return { frames: s.frames.length, different: seen, longestGapMs: Math.round(gap), emptyFrames: dark, slowestInputMs: worst };
  };
  try {
    await s.page.waitForFunction(() => (globalThis as any).__oculumRevealed, null, { timeout: 200_000 });
    out.revealedMs = Math.round(await s.now());
    await sleep(2500); await s.shot(`${opt.device}-1-home`); out.sourceAtStart = await source();
    out.drag = await drag(opt.device === 'disguised' ? 9000 : 2500); await s.shot(`${opt.device}-2-turned`);
    out.sourceAfterDrag = await source();
    await s.record(true); await sleep(300);
    const at = await s.press('Urinary'); await sleep(1500); await s.record(false);
    const before = s.frames.filter(f => f.at <= at).at(-1) ?? s.frames[0];
    const first = s.frames.find(f => f.at > at && f.px.some((v, i) => Math.abs(v - before.px[i]) > 24));
    out.pressToPixelMs = first ? Math.round(first.at - at) : null;
    await s.shot(`${opt.device}-3-system`);
    if (opt.film) {
      // The guide: its first picture must not wait for the 3D models, steps change, and it turns.
      const list = (await Bun.file(`${opt.film}/manifest.json`).json()).steps, script = await fetch(new URL('packs/zoom-knee-surgery/guide.json', opt.url!)).then(r => r.json()) as any;
      await s.page.keyboard.press('/'); await sleep(600); await s.page.keyboard.type('knee replacement'); await sleep(900);
      await s.record(true); await sleep(200);
      const opened = await s.press(/knee replacement/i); await sleep(6000); await s.record(false);
      const start = s.frames.filter(f => f.at <= opened).at(-1) ?? s.frames[0];
      const seen = s.frames.filter(f => f.at > opened), shown = seen.find(f => differ(mean(f, STAGE), mean(start, STAGE)) > 12);
      out.guide = { firstPictureMs: shown ? Math.round(shown.at - opened) : null, source: await source() };
      await s.shot(`${opt.device}-4-guide`);
      const steps: Record<string, unknown> = out.steps = {};
      for (const step of list.filter((e: any) => e.key !== 'overview').slice(0, 3)) {
        const n = script.steps.findIndex((e: any) => e.key === step.key) + 1;
        await s.record(true); await sleep(200);
        const at = await s.press(new RegExp(`^Step ${n} of `)); await sleep(3500); await s.record(false);
        const before = s.frames.filter(f => f.at <= at).at(-1) ?? s.frames[0], after = s.frames.filter(f => f.at > at);
        const change = after.find(f => differ(mean(f, STAGE), mean(before, STAGE)) > 3);
        let moments = 0, color = [0, 0, 0]; for (const f of after) { const c = mean(f, STAGE); if (differ(c, color) > 0.4) { moments++; color = c; } }
        steps[step.key] = { changedMs: change ? Math.round(change.at - at) : null, differentPictures: moments, empty: after.filter(f => Math.max(...mean(f, STAGE)) < 14).length };
        await s.shot(`${opt.device}-5-${step.key}`);
      }
      out.guideDrag = await drag(3000); await s.shot(`${opt.device}-6-turned`); out.sourceAtEnd = await source();
      if (opt.device !== 'disguised') check(shown, 'the guide has no picture after 6 s');
    }
    // Opening a system for the first time never holds up the page: not by its own work (CPU time of
    // one task, so that a busy machine does not count), and not by what the browser does for us.
    // The time between two frames shows that; the page at rest on the same machine is the measure.
    if (opt.device !== 'disguised') {
      const cdp = await s.page.context().newCDPSession(s.page), events: TraceEvent[] = [];
      cdp.on('Tracing.dataCollected', (e: any) => { events.push(...e.value.filter(wanted)); });
      const systems = ['Skeletal', 'Muscular', 'Cardiovascular', 'Respiratory', 'Nervous', 'Digestive', 'Urinary', 'Senses', 'Endocrine', 'Lymphatic', 'Immune', 'Reproductive', 'Connective tissue', 'Skin & hair'];
      const gaps = async (ms: number) => {
        await s.page.evaluate(() => { const g = globalThis as any; g.__gaps = []; const run = g.__run = {}; let last = performance.now(); const f = () => { if (g.__run !== run) return; const t = performance.now(); g.__gaps.push(t - last); last = t; requestAnimationFrame(f); }; requestAnimationFrame(f); });
        await sleep(ms); const g: number[] = await s.page.evaluate(() => (globalThis as any).__gaps); return { frames: Math.round(g.length * 1000 / ms), longest: Math.round(Math.max(0, ...g)) };
      };
      for (let i = 0; i < 4 && !(await s.button('Skeletal').count()); i++) { await s.press(/^(Whole body|Back)/); await sleep(1500); }
      const opened: Record<string, unknown> = out.systems = {};
      for (const system of systems) {
        // Measured again each time: other work on the machine comes and goes.
        const rest = await gaps(2500);
        await cdp.send('Tracing.start', { transferMode: 'ReportEvents', traceConfig: { includedCategories: ['toplevel', 'devtools.timeline', '__metadata'], excludedCategories: ['*'] } });
        await s.press(system); const seen = await gaps(4000);
        const done = new Promise(r => cdp.once('Tracing.tracingComplete', r)); await cdp.send('Tracing.end'); await done;
        const cpu = longestTask(events); events.length = 0;
        opened[system] = { ...seen, rest, cpuMs: cpu };
        check(cpu <= 100, `opening ${system} took the page ${cpu} ms of computing at a stretch`);
        check(seen.longest <= 700 + 2 * rest.longest && seen.frames >= rest.frames * 0.3, `opening ${system}: ${seen.frames} frames per second, ${seen.longest} ms without one (at rest ${rest.frames} and ${rest.longest})`);
        await s.press(/^(Whole body|Back)/); await sleep(1200);
      }
    }
    if (opt.device === 'software') {
      // A view that needs a GPU asks first. The answer holds, although the worker still replies to
      // requests from before it, and can be taken back.
      const draw = 'Draw in 3D (slow on this device)', stop = 'Stop drawing';
      for (const name of ['Urinary', 'Left kidney', 'Renal cortex']) { await s.press(name); await sleep(1800); }
      await s.button(draw).waitFor({ state: 'attached' }); await s.press(draw); await s.button(stop).waitFor({ state: 'attached', timeout: 10_000 });
      for (let i = 0; i < 20; i++) { await sleep(300); check(await s.button(draw).count() === 0, 'the offer came back after the reader had agreed'); if (failures) break; }
      await s.press(stop); await s.button(draw).waitFor({ state: 'attached', timeout: 20_000 });
      await s.press(draw); await sleep(1500); await s.press(/^Back/); await s.button('Renal cortex').waitFor({ state: 'attached', timeout: 20_000 });
      check(await s.button(stop).count() === 0, 'Back did not work while the view was drawn');
      check(gaveUp.length === 0, `the page gave up a worker that was fine: ${gaveUp[0]}`);
    }
    check((out.drag as any).emptyFrames === 0, 'the stage was empty during the drag');
    check((out.drag as any).different >= 5, 'the drag was not visible');
    check(first, 'the press was not visible');
  } catch (e) { failures++; console.log('FAIL ', String(e), s.errors); await s.shot(`${opt.device}-failed`).catch(() => {}); }
  console.log(opt.device, JSON.stringify(out, null, 1), s.errors.slice(0, 6));
  report[opt.device] = out;
  await s.close();
}

/* ------------------------------------ the real thing ------------------------------ */

if (opt.real) {
  // Real pictures from the real worker. On a software GPU the times only show relative cost.
  const s = await open({}, true);
  const took: Record<string, number> = {};
  const summary = () => s.page.evaluate(() => (globalThis as any).__oculum?.summary ?? {});
  const count = async (k: string) => (await summary())[k]?.n ?? 0;
  const step = async (name: string, mark: string, act: () => Promise<unknown>, ms = 200_000) => {
    const n = await count(mark), t = Date.now();
    await act(); await s.until(`${name}: ${mark}`, async () => (await count(mark)) > n, ms);
    took[name] = Date.now() - t; await sleep(1500); await s.shot(`real-${Object.keys(took).length}-${name}`);
    console.log(name, took[name], 'ms');
  };
  try {
    await s.revealed(); await sleep(4000); await s.shot('real-0-home');
    await step('system', 'body-frame-worker', () => s.press('Urinary'));
    await step('organ', 'body-frame-worker', () => s.press('Left kidney'));
    await step('scene', 'scene-resolved', () => s.press('Renal cortex'));
    // RENDER-3: the page must keep getting frames while the worker refines the scene. The
    // press on Pause makes the page itself draw, so its frames share the GPU with the tiles.
    await s.page.evaluate(() => {
      const g = globalThis as any; g.__gap = 0; let last = performance.now();
      const tick = () => { const t = performance.now(); g.__gap = Math.max(g.__gap, t - last); last = t; requestAnimationFrame(tick); };
      requestAnimationFrame(tick);
    });
    for (let i = 0; i < 6; i++) { await s.press(i % 2 ? 'Play the animation' : 'Pause the animation'); await sleep(2500); }
    took.longestFrameGap = Math.round(await s.page.evaluate(() => (globalThis as any).__gap));
    console.log('longest gap between page frames', took.longestFrameGap, 'ms');
    await s.shot('real-scene-later');
    await step('drag', 'scene-resolved', async () => { await s.page.mouse.move(420, 260); await s.page.mouse.down(); await s.page.mouse.move(520, 280, { steps: 20 }); await s.page.mouse.up(); });
    await step('back', 'body-frame-worker', () => s.press(/^Back/));
    check((await count('body-worker-failed')) === 0, 'the worker failed');
    check(s.errors.length === 0, s.errors.join(' | '));
  } catch (e) { failures++; console.log('FAIL ', String(e), s.errors); await s.shot('real-failed').catch(() => {}); }
  report.real = { took, canvas: (await summary().catch(() => ({})) as any).canvas ?? null };
  await s.close();
}

await Bun.write(`${opt.out}/report.json`, JSON.stringify({ url: opt.url, passed: failures === 0, report }, null, 2) + '\n');
console.log(failures ? `${failures} failed` : 'all passed');
process.exit(failures ? 1 : 0);
