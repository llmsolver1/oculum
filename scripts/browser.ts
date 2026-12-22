// Chrome for the browser checks. CHROME and PLAYWRIGHT_CORE choose other copies.
import { existsSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const home = process.env.HOME ?? '';
const newest = (folder: string, inner: string) => {
  const versions = existsSync(folder) ? readdirSync(folder).sort().reverse() : [];
  return versions.map(v => join(folder, v, inner)).find(existsSync);
};
const executablePath = process.env.CHROME
  ?? newest(`${home}/.cache/puppeteer/chrome`, 'chrome-linux64/chrome')
  ?? ['/usr/bin/google-chrome', '/usr/bin/chromium'].find(existsSync);
async function playwright() {
  const cached = `${home}/.bun/install/cache`;
  const local = existsSync(cached) ? readdirSync(cached).filter(n => n.startsWith('playwright-core@')).sort().reverse()[0] : undefined;
  const path = process.env.PLAYWRIGHT_CORE ?? (local ? join(cached, local, 'index.mjs') : 'playwright-core');
  return (await import(path)).chromium;
}

/** Headless Chrome, with WebGPU on the CPU unless `gpu` is false. */
export async function launch(gpu = true) {
  if (!executablePath) throw new Error('No Chrome found. Set CHROME to its path.');
  return (await playwright()).launch({
    executablePath, headless: true,
    args: !gpu ? ['--no-sandbox', '--disable-dev-shm-usage', '--disable-gpu'] : ['--no-sandbox', '--disable-dev-shm-usage', '--enable-unsafe-webgpu', '--enable-unsafe-swiftshader', '--enable-features=Vulkan',
      '--use-vulkan=swiftshader', '--use-angle=vulkan', '--ignore-gpu-blocklist', '--disable-gpu-watchdog'],
  });
}

/** Answers the body renderer's jobs with flat frames after `ms`, and reports a hardware GPU: the
 * logic of a fast device without its pixels. Runs in the page before anything else. */
export function fastGpu(ms: number) {
  const info = { vendor: 'nvidia', architecture: 'lovelace', device: '', description: 'Simulated', subgroupMinSize: 4, subgroupMaxSize: 128, isFallbackAdapter: false };
  try {
    Object.defineProperty(GPUAdapter.prototype, 'info', { get: () => info });
    Object.defineProperty(GPUAdapter.prototype, 'isFallbackAdapter', { get: () => false });
  } catch {}
  const f32 = new Float32Array(1), u32 = new Uint32Array(f32.buffer);
  const float = (bits: number) => { u32[0] = bits; return f32[0]; };
  const bits = (value: number) => { f32[0] = value; return u32[0]; };
  const Real = window.Worker;
  let until = 0;
  window.Worker = class extends Real {
    constructor(url: string | URL, options?: WorkerOptions) {
      super(url, options);
      const real = super.postMessage.bind(this) as (m: unknown, t?: Transferable[]) => void;
      let resident = false;
      if (options?.name === 'OCULUM body renderer') this.addEventListener('message', e => {
        // A frame needs the survey, as on a real device: wait until the worker reports a model.
        if (Array.isArray(e.data) && e.data[1] === 6 && (e.data[2][0] || e.data[2][1])) resident = true;
      });
      this.postMessage = (m: any, t?: any) => {
        if (options?.name !== 'OCULUM body renderer' || !Array.isArray(m) || m[0] !== 'body' || m[1] !== 1) return real(m, t);
        const [a, v] = [m[3], m[4]], [w, h] = a;
        const answer = () => {
          if (!resident) { setTimeout(answer, 5); return; }
          const at = Math.max(performance.now(), until) + ms;
          until = at;
          setTimeout(() => {
            const pixels = new Uint8Array(w * h * 4).fill(90), ids = new Uint8Array(w * h * 4);
            ids[0] = 1;
            const meta = new Uint32Array([w, h, a[8], a[9], a[12], a[13], a[14], a[15], bits(ms), a[18], a[19]]);
            const camera = new Float32Array([v[4], v[5], v[0], v[1], v[2], v[3], v[4], v[5], v[12], v[13], float(a[2]), float(a[3])]);
            this.dispatchEvent(new MessageEvent('message', { data: ['body', 2, m[2], meta, camera, pixels.buffer, ids.buffer] }));
          }, at - performance.now());
        };
        answer();
      };
    }
  } as typeof Worker;
}
