// The start of the app: chooses GPU or CPU, starts the program, shows how far it is, and uncovers the
// app when its first picture is there. The page (index.html) has begun the downloads before.
import { count, mega, Shown, START, VIEW, WORDS } from './bar.js';

const sleep = ms => new Promise(done => setTimeout(done, ms));

// How fast this device draws: `fast`, `slow` or `cpu`. The first times of a bar depend on it.
let speed = 'fast';

// The bar of the app, while a view is prepared (crates/oculum/src/body/waiting.rs).
{
  const root = document.getElementById('waiting'), parts = { bar: root, fill: document.getElementById('waiting-fill'), text: document.getElementById('waiting-text') };
  let shown = null, room = false;
  const look = () => { root.hidden = !(shown && room); };
  window.__oculumBar = (what, name, share, done, of) => {
    if (what === 'begin') {
      shown?.stop();
      root.hidden = true;
      root.offsetWidth;  // Hidden for this moment, so that it does not slide back and waits its 0.3 s again.
      shown = new Shown(parts, VIEW, 'oculum.view', speed);
      shown.report('download', 0, 'Opening the view');
    } else if (what === 'step') {
      shown?.report(name, share, name === 'download' ? (of ? 'Downloading the model' + mega(share, of) : 'Downloading the anatomy') : WORDS[name] + (name === 'shaders' ? count(done, of) : ''));
      return;
    } else if (what === 'end') {
      const old = shown;
      shown = null;
      // It stays for the short run to 100, unless another view has begun.
      if (name && old && !root.hidden) { old.end(true, look); return; }
      old?.stop();
    }
    else if (what === 'place') { room = name !== null; if (room) root.style.bottom = name + 'px'; }
    look();
  };
}

export async function begin({ start, boot, fail, outdated, whenQuiet }) {
  // What draws the interface: a GPU, or the CPU when there is none, or only one that is simulated
  // in software (`start` in lib.rs), or one that does not work.
  const draws = async adapter => {
    // Some drivers offer an adapter and then fail at the first picture. Try that here.
    const device = await adapter.requestDevice(), canvas = document.createElement('canvas');
    canvas.width = canvas.height = 64;
    try {
      for (const kind of ['validation', 'internal', 'out-of-memory']) device.pushErrorScope(kind);
      const context = canvas.getContext('webgpu');
      context.configure({ device, format: navigator.gpu.getPreferredCanvasFormat() });
      const encoder = device.createCommandEncoder();
      encoder.beginRenderPass({ colorAttachments: [{ view: context.getCurrentTexture().createView(), loadOp: 'clear', storeOp: 'store' }] }).end();
      device.queue.submit([encoder.finish()]);
      const errors = await Promise.all([device.popErrorScope(), device.popErrorScope(), device.popErrorScope()]);
      if (errors.some(Boolean)) throw errors.find(Boolean);
      context.unconfigure();
    } finally { device.destroy(); }
  };
  // Without the GPU for this visit: after a fault the page reloads itself with this note. Coming
  // again later is another visit, and the GPU gets another chance.
  const NOTE = 'oculum.nogpu';
  let gaveUp = false;
  try {
    if (performance.getEntriesByType('navigation')[0]?.type === 'reload') gaveUp = !!sessionStorage.getItem(NOTE);
    else sessionStorage.removeItem(NOTE);
  } catch {}
  // The app says so in "More options".
  window.__oculumFell = gaveUp;
  const withoutGpu = (why, asked) => {
    // Once the app draws, Rune and the worker deal with faults themselves.
    if (window.__oculumFell || window.__oculum?.frames && !asked) return;
    console.warn('The GPU does not work, so the CPU draws:', why);
    window.__oculumFell = true;
    // The program cannot change over once it has begun.
    if (window.__oculumGpu) { try { sessionStorage.setItem(NOTE, '1'); } catch { return; } location.reload(); }
  };
  // Every sign that the GPU or the program is at work. A slow GPU that has to compile everything
  // may take long for the first picture, and that is no fault: only silence is.
  const alive = window.__oculumAlive = () => { window.__oculumLife = performance.now(); };
  alive();
  const listen = () => {
    if (!window.GPUAdapter) return;
    const old = [];
    const wrap = (owner, name, by) => { const real = owner[name]; if (!real) return; owner[name] = function (...a) { return by(real.apply(this, a), this); }; old.push(() => { owner[name] = real; }); };
    const sign = promise => { promise?.then?.(alive, () => {}); return promise; };
    // The pipelines of the interface. More are asked for as it goes on; about eight at least.
    let asked = 0, made = 0;
    const counted = promise => { asked++; promise?.then?.(() => { alive(); report('interface', .9 * ++made / Math.max(asked, 8), 'Starting the program'); }, () => {}); return promise; };
    wrap(GPUAdapter.prototype, 'requestDevice', promise => {
      promise.then(device => { alive(); device.lost.then(({ message, reason }) => withoutGpu(message || reason || 'device lost')); }, error => withoutGpu(error?.message ?? error));
      return promise;
    });
    for (const name of ['createRenderPipelineAsync', 'createComputePipelineAsync']) wrap(GPUDevice.prototype, name, counted);
    wrap(GPUQueue.prototype, 'submit', (result, queue) => { sign(queue.onSubmittedWorkDone()); return result; });
    return () => old.forEach(undo => undo());
  };
  // ms for the test picture: a first hint how fast the GPU is.
  let probed = 0;
  const kind = async () => {
    const asked = performance.now();
    const adapter = !gaveUp && await navigator.gpu?.requestAdapter();
    if (!adapter) return 'none';
    const { vendor, architecture, device, description, isFallbackAdapter } = adapter.info ?? {};
    return isFallbackAdapter || adapter.isFallbackAdapter || /swiftshader|llvmpipe|lavapipe|softpipe|basic render/i.test([vendor, architecture, device, description].join(' ')) ? 'software' : await draws(adapter).then(() => { probed = performance.now() - asked; alive(); return 'some'; });
  };
  const gpu = kind().catch(error => { withoutGpu(error?.message ?? error); return 'none'; });
  const at = id => document.getElementById(id);
  const bar = new Shown({ bar: at('bar'), fill: at('fill'), text: at('boot-status') }, START, 'oculum.start', 'fast');
  // Forward only: the worker may begin while the interface is still being prepared.
  let step = 0, before = -1;
  const report = (name, share, words) => {
    const next = START.steps.indexOf(name);
    if (next < step) return;
    step = next;
    bar.report(name, share, words);
  };
  gpu.then(found => { speed = found !== 'some' ? 'cpu' : probed > 400 ? 'slow' : 'fast'; bar.expect(speed); });
  // What the app says about the first view (crates/oculum/src/body/waiting.rs).
  const later = window.__oculumBar;
  window.__oculumBar = (what, ...rest) => {
    later(what, ...rest);
    if (what === 'step') { const [name, share, done, of] = rest; if (WORDS[name] && name !== 'upload') report(name, share, WORDS[name] + (name === 'shaders' ? count(done, of) : '')); }
  };
  const watch = setInterval(() => {
    const received = Math.min(start.parts[0] + start.parts[1], start.total);
    if (received === before) return;
    before = received;
    alive();
    if (received < start.total) report('download', received / start.total, 'Loading the atlas' + mega(received / start.total, start.total));
    else report('compile', 0, 'Preparing the program');
  }, 120);
  let mod, module;
  try {
    [mod, module] = await Promise.all([
      import('./app.js').catch(async () => { await sleep(400); return import('./app.js?r=1'); }),
      start.module.catch(async () => { await sleep(400); return start.plain(); }),
    ]);
  } catch (error) {
    if (await outdated()) await new Promise(() => {});  // The page is about to go.
    throw error;
  }
  // Slow devices answer late, so the wait begins only when everything else is here.
  window.__oculumGpu = await Promise.race([gpu, sleep(4000).then(() => 'some')]);
  performance.mark('program');
  alive();
  report('interface', 0, 'Starting the program');
  const quiet = window.__oculumGpu === 'some' ? listen() : null;
  await mod.default({ module_or_path: module });
  // The app is uncovered when it shows a picture of the body as sharp as this screen allows. A
  // view that comes back after an update may have none: then when it has drawn for a while.
  const straight = !document.querySelector('#body img');
  const done = () => {
    clearInterval(watch);
    window.__oculumBar = later;
    bar.end(!!window.__oculum?.summary?.sharp);
    quiet?.();
    window.__oculumAlive = null;
    window.__oculumRevealed = true;
    performance.mark('revealed');
    boot.classList.add('gone');
    setTimeout(() => boot.remove(), 400);
    whenQuiet();
  };
  const simple = document.getElementById('simple');
  simple.onclick = () => withoutGpu('the reader does not want to wait', true);
  // Count visible time only: a hidden tab draws nothing.
  let visible = 0, last = performance.now(), drawn = null, body = null, life = 0, heard = 0;
  const tick = () => {
    const now = performance.now();
    if (!document.hidden) visible += Math.min(Math.max(now - last, 0), 1000);
    last = now;
    const state = window.__oculum ?? {};
    if (state.frames > 0 && start.arrived) drawn ??= visible;
    if (state.firstBodyMs > 0) body ??= visible;
    // The interface is there; the first view is still to come, or its sharp picture.
    if (state.firstBodyMs > 0 && step < 5) report('sharp', 0, WORDS.sharp);
    if (state.frames > 0 && step < 3) { if (window.__oculumGpu === 'some') report('shaders', 0, WORDS.shaders); else report('draw', 0, WORDS.draw); }
    if (window.__oculumLife !== life) { life = window.__oculumLife; heard = visible; }
    if (!state.frames && window.__oculumGpu === 'some') {
      if (visible - heard > 15000) withoutGpu('no sign of life for 15 s');
    } else if (!state.frames && visible > 20000) { clearInterval(watch); bar.stop(); fail(new Error('The browser did not draw the first picture.')); return; }
    // It works, but slowly. The reader may decide otherwise.
    simple.hidden = window.__oculumGpu !== 'some' || body !== null || visible < 30000;
    // Never uncover an empty stage while the renderer is at work: a GPU may have to compile all its
    // shaders first. Only when it is silent, or the CPU has had a minute, the app has to explain.
    const empty = !straight && body === null && (window.__oculumGpu === 'some' ? visible - heard < 30000 : visible < 60000);
    const since = from => from === null ? -1 : visible - from;
    if (state.frames > 0 && (state.summary?.sharp || state.shaderFailed || since(body) > 12000 || (straight || body === null) && !empty && since(drawn) > (straight ? 1200 : 12000))) { done(); return; }
    again();
  };
  // Not only on animation frames: a busy GPU holds those back while the page is ready.
  const again = () => {
    let ran = false;
    const once = () => { if (!ran) { ran = true; tick(); } };
    requestAnimationFrame(once);
    setTimeout(once, 120);
  };
  document.addEventListener('visibilitychange', () => { last = performance.now(); });
  again();
}
