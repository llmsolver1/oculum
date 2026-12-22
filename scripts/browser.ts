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

/** Puts a simple render worker in place of the real one: flat pictures after `ms`, no downloads.
 * For the logic of the page on a machine without a GPU. Runs in the page before anything else.
 * The messages are those of crates/oculum/src/body/wire.rs; scripts/workers.ts has a full one. */
export function fastGpu(ms: number) {
  const Real = window.Worker;
  class Fake extends EventTarget {
    onmessage: ((e: MessageEvent) => void) | null = null;
    onerror: unknown = null;
    canvas: OffscreenCanvas | null = null;
    tell(message: unknown, ...parts: unknown[]) {
      this.onmessage?.(new MessageEvent('message', { data: [JSON.stringify(message), ...parts] }));
    }
    terminate() { this.onmessage = null; }
    postMessage(data: any) {
      if (data instanceof WebAssembly.Module) {
        setTimeout(() => { this.tell('Ready'); this.tell({ Adapter: { label: 'Simulated GPU', software: false } }); }, ms);
        return;
      }
      if (data[0] === 'file') return; // The survey of the page.
      const m = JSON.parse(data[0]);
      if (m === 'Canvas') this.canvas = data[1];
      else if (m.Packs || m.Preview) {
        const view = (m.Packs ?? m.Preview).mask;
        setTimeout(() => this.tell({ Packs: { resident: Number.MAX_SAFE_INTEGER, generation: 1, failed: 0, view, progress: null, loading: false, downloading: false } }), ms);
      } else if (m.Show) {
        const { id, size: [w, h], scene } = m.Show, ids = scene.Body?.ids ?? null;
        setTimeout(() => {
          if (this.canvas) {
            Object.assign(this.canvas, { width: w, height: h });
            const g = this.canvas.getContext('2d')!;
            g.fillStyle = '#7a4a3a';
            g.fillRect(w * .3, h * .1, w * .4, h * .8);
          }
          const news = { t: m.Show.clock.t, ids, anchors: scene.March || scene.Guide ? [] : null, pixels: w * h, samples: 4, gpu_ms: null };
          this.tell({ Shown: { id, news } }, ...(ids ? [new Uint16Array(ids[0] * ids[1]).fill(1).buffer] : []));
        }, ms);
      } else if (m.Job) {
        const [kind, work] = Object.entries(m.Job.work)[0] as [string, any];
        setTimeout(() => kind === 'Warm' ? this.tell({ Done: { id: m.Job.id, outcome: 'Warm' } })
          : this.tell({ Done: { id: m.Job.id, outcome: { Pixels: [work.width, work.height] } } }, new Uint8Array(work.width * work.height * 4).fill(120).buffer), ms);
      }
    }
  }
  window.Worker = function (url: string | URL, options?: WorkerOptions) {
    return options?.name === 'OCULUM renderer' ? new Fake() : new Real(url, options);
  } as unknown as typeof Worker;
}
