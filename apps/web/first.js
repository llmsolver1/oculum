// Optional, short-lived CPU renderer. Preserve the compressed survey response
// for the full studio. Only the worker's copy is decoded here.
const moduleReady = fetch('./first.wasm', {priority:'high'})
  .then(async r => r.ok ? (await WebAssembly.instantiate(await r.arrayBuffer())).instance.exports : null)
  .catch(() => null);
let model;
async function prepare(buffer) {
  const wasm = await moduleReady;
  if (!wasm) throw Error('Survey viewer unavailable');
  const stream = new Blob([buffer]).stream().pipeThrough(new DecompressionStream('gzip'));
  const reader = stream.getReader();
  const chunks = [];
  let length = 0;
  for (;;) {
    const {value, done} = await reader.read();
    if (done) break;
    length += value.byteLength;
    if (length > 16*1024*1024) throw Error('Unexpected survey size');
    chunks.push(value);
  }
  const base = wasm.reserve(length);
  if (!base) throw Error('Empty survey');
  const input = new Uint8Array(wasm.memory.buffer, base, length);
  let i = 0;
  for (const chunk of chunks) {
    input.set(chunk, i);
    i += chunk.byteLength;
  }
  if (!wasm.prepare()) throw Error('Survey layout mismatch');
  model = wasm;
}

self.onmessage = async ({data}) => {
  try {
    if (data.bytes) await prepare(data.bytes);
    const {width: w, height: h, yaw, pitch, compact} = data;
    const address = model.draw(w, h, yaw, pitch, compact);
    if (!address) throw Error('Survey frame unavailable');
    const pixels = new Uint8ClampedArray(model.memory.buffer, address, w*h*4).slice();
    self.postMessage({pixels,w,h,yaw,pitch},[pixels.buffer]);
  } catch {
    self.postMessage({failed:true});
  }
};
