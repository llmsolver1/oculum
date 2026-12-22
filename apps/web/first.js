// Draws the home survey on the CPU, so there is a body to turn before the GPU renderer is ready.
// Unpacks and checks the survey once and then hands it on, so it is downloaded and unpacked once.
const program = fetch(new URL('first.wasm', self.location), { priority: 'high' })
  .then(async r => r.ok ? (await WebAssembly.instantiate(await r.arrayBuffer())).instance.exports : null)
  .catch(() => null);
const LIMIT = 16 * 1024 * 1024;
let ready;

async function prepare(bytes, sha) {
  const [wasm, hash] = await Promise.all([program, crypto.subtle.digest('SHA-256', bytes)]);
  if (!wasm) throw new Error('No preview program');
  if (btoa(String.fromCharCode(...new Uint8Array(hash))) !== sha) throw new Error('Another survey');
  const raw = await new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip'))).arrayBuffer();
  if (raw.byteLength > LIMIT) throw new Error('Unexpected survey size');
  const at = wasm.reserve(raw.byteLength);
  if (!at) throw new Error('Empty survey');
  new Uint8Array(wasm.memory.buffer, at, raw.byteLength).set(new Uint8Array(raw));
  if (!wasm.prepare()) throw new Error('Survey layout mismatch');
  return wasm;
}

// {bytes, sha}: prepare. {hand: true}: give the unpacked survey away. Otherwise draw one frame.
self.onmessage = async ({ data }) => {
  try {
    if (data.bytes) { ready = prepare(data.bytes, data.sha); return; }
    const wasm = await ready;
    if (data.hand) {
      const survey = new Uint8Array(wasm.memory.buffer, wasm.survey_at(), wasm.survey_len()).slice().buffer;
      wasm.release();
      self.postMessage({ survey }, [survey]);
      return;
    }
    const { width: w, height: h, view, layers } = data;
    const at = wasm.draw(w, h, ...view, layers);
    if (!at) throw new Error('No preview frame');
    const pixels = new Uint8ClampedArray(wasm.memory.buffer, at, w * h * 4).slice();
    self.postMessage({ pixels, w, h, view }, [pixels.buffer]);
  } catch {
    self.postMessage({ failed: true });
  }
};
