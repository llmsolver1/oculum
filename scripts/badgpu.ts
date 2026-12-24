#!/usr/bin/env bun
// A GPU that is there and does not work: the CPU draws instead, or the page says that it cannot.
//   bun scripts/badgpu.ts DIR [--only NAME] [--pictures FOLDER]
// The adapter of Chrome's software GPU calls itself a real one and then fails in several ways.
import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { launch } from './browser.ts';
import { prepare, serve } from './pages.ts';

const { values: opt, positionals: [dir] } = parseArgs({ allowPositionals: true, options: { only: { type: 'string' }, pictures: { type: 'string' }, port: { type: 'string', default: '5499' } } });
if (!dir) { console.error('usage: bun scripts/badgpu.ts DIR [--only NAME] [--pictures FOLDER]'); process.exit(2); }

/** In the page and in its worker, before anything else runs there. */
const REAL = `if (self.GPUAdapter) {
  const info = { vendor: 'intel', architecture: 'gen-9', device: '', description: 'pretended', subgroupMinSize: 8, subgroupMaxSize: 32, isFallbackAdapter: false };
  Object.defineProperty(GPUAdapter.prototype, 'info', { get: () => info });
  Object.defineProperty(GPUAdapter.prototype, 'isFallbackAdapter', { get: () => false });
}\n`;
const FAILS = `if (self.GPUDevice) GPUDevice.prototype.popErrorScope = () => Promise.reject(new DOMException('Instance dropped in popErrorScope', 'OperationError'));\n`;
const SILENT = `if (self.GPUAdapter) GPUAdapter.prototype.requestDevice = () => new Promise(() => {});\n`;
const LOST = `if (self.GPUAdapter) { const ask = GPUAdapter.prototype.requestDevice; GPUAdapter.prototype.requestDevice = async function (...a) { const d = await ask.apply(this, a); setTimeout(() => d.destroy(), 150); return d; }; }\n`;
const NO_2D = `for (const C of [self.HTMLCanvasElement, self.OffscreenCanvas]) if (C) { const get = C.prototype.getContext; C.prototype.getContext = function (kind, ...a) { return kind === '2d' ? null : get.call(this, kind, ...a); }; }\n`;
/** Works, but 25 s pass until the first picture: the device takes 11 s, the pipelines 14 s more. */
const SLOW = `if (self.GPUAdapter) {
  const wait = ms => new Promise(done => setTimeout(done, ms)), ask = GPUAdapter.prototype.requestDevice, make = GPUDevice.prototype.createRenderPipelineAsync;
  let asked = 0, first;
  GPUAdapter.prototype.requestDevice = async function (...a) { if (++asked > 1) await wait(11000); return ask.apply(this, a); };
  GPUDevice.prototype.createRenderPipelineAsync = async function (...a) { await (first ??= wait(14000)); return make.apply(this, a); };
}\n`;
type Case = { name: string; page: string; worker: string; end: 'app' | 'message' | 'gpu'; within: number };
// `within`: seconds until the page gives the GPU up, or until the message. How fast the CPU then
// draws depends on the machine, so that has only a wide limit.
const CASES: Case[] = [
  { name: 'healthy, but 25 s until the first picture', page: REAL + SLOW, worker: REAL, end: 'gpu', within: 200 },
  { name: 'the first picture fails', page: REAL + FAILS, worker: REAL + FAILS, end: 'app', within: 8 },
  { name: 'the device never comes', page: REAL + SILENT, worker: REAL + SILENT, end: 'app', within: 27 },
  { name: 'the device is lost', page: REAL + LOST, worker: REAL + LOST, end: 'app', within: 20 },
  { name: 'only the worker fails', page: REAL, worker: REAL + SILENT, end: 'app', within: 30 },
  { name: 'nothing can draw', page: REAL + FAILS + NO_2D, worker: REAL + FAILS + NO_2D, end: 'message', within: 30 },
];
/** Whether this Chrome has a GPU that works at all. Without one, "healthy" and what breaks later cannot be tested. */
async function works(): Promise<boolean> {
  const browser = await launch(true);
  try {
    const page = await browser.newPage();
    await page.goto(`http://localhost:${opt.port}/version.json`);
    return await page.evaluate(async () => {
      const adapter = await navigator.gpu?.requestAdapter();
      if (!adapter) return false;
      const device = await adapter.requestDevice(), canvas = document.createElement('canvas'), context = canvas.getContext('webgpu') as any;
      device.pushErrorScope('validation');
      context.configure({ device, format: navigator.gpu.getPreferredCanvasFormat() });
      const encoder = device.createCommandEncoder();
      encoder.beginRenderPass({ colorAttachments: [{ view: context.getCurrentTexture().createView(), loadOp: 'clear', storeOp: 'store' }] }).end();
      device.queue.submit([encoder.finish()]);
      return !await device.popErrorScope();
    }).catch(() => false);
  } finally { await Promise.race([browser.close(), Bun.sleep(8000)]); }
}
await prepare(dir);
if (opt.pictures) await mkdir(opt.pictures, { recursive: true });
const server = serve(dir, Number(opt.port), 'none');
let bad = false;
const gpu = await works();
if (!gpu) console.log('       The GPU of this Chrome cannot draw on a canvas, so the case of a healthy one is left out.');
for (const [i, c] of CASES.entries()) {
  if (opt.only && !c.name.includes(opt.only) || c.end === 'gpu' && !gpu) continue;
  const browser = await launch(true);
  try {
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, serviceWorkers: 'block' }), page = await context.newPage();
    let starts = 0;
    page.on('framenavigated', () => starts++);
    await page.addInitScript(c.page);
    await context.route('**/render.js*', async (route: any) => { const answer = await route.fetch(); await route.fulfill({ response: answer, body: c.worker + await answer.text() }); });
    const began = Date.now(), seconds = () => (Date.now() - began) / 1000;
    await page.goto(`http://localhost:${opt.port}/`, { waitUntil: 'commit' });
    const state = () => page.evaluate(() => ({ app: !!(window as any).__oculumRevealed, message: getComputedStyle(document.getElementById('failed') ?? document.body).display === 'block' && !!document.getElementById('failed'), body: (window as any).__oculum?.firstBodyMs > 0, gpu: (window as any).__oculumGpu, fell: !!(window as any).__oculumFell })).catch(() => null);
    let last = await state(), gave = 0;
    while (seconds() < c.within + 60 && !last?.app && !last?.message) { await Bun.sleep(150); last = await state(); if (last?.fell) gave ||= seconds(); }
    const took = seconds();
    // The body is there when the app is uncovered, or the stage would be black.
    if (opt.pictures) { await Bun.sleep(800); await page.screenshot({ path: join(opt.pictures, `${i + 1}.png`) }); }
    const again = c.end === 'message' && last?.message ? await page.locator('#failed button').isVisible() : true;
    const right = c.end === 'gpu' ? last?.app && last.gpu === 'some' && !last.fell && starts === 1 : c.end === 'app' ? last?.app && last.body : last?.message && again;
    const ok = right && (c.end === 'app' ? gave : took) <= c.within;
    console.log(`${ok ? 'ok    ' : 'FAILED'} ${c.name}: ${last?.app ? 'the app' : last?.message ? 'a message' : 'nothing'} after ${took.toFixed(1)} s${gave ? `, GPU given up after ${gave.toFixed(1)} s` : ''}${last?.app ? last.body ? ', with a body' : ', without a body' : ''}, ${starts} start${starts > 1 ? 's' : ''}, ${last?.fell ? 'without the GPU' : 'on the GPU'}`);
    bad ||= !ok;
  } finally { await Promise.race([browser.close(), Bun.sleep(8000)]); }
}
server.stop(true);
process.exit(bad ? 1 : 0);
