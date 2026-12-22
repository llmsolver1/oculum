// Downloads a file, checks that it belongs to this build, and unpacks it. Runs in the body
// renderer and, as a worker of its own, for the window, so that no download blocks the interface.
const here = new URL('.', import.meta.url);      // <site>/b/<build>/
const site = new URL('../../', here);
const STALL = 20000;                             // ms without a byte before a try is given up

let list;
const files = () => list ??= fetch(new URL('files.json', here))
  .then(r => r.ok ? r.json() : Promise.reject(new Error('No file list')))
  .then(data => data.files)
  .catch(error => { list = undefined; throw error; });

// Files another thread has already downloaded: path -> Promise<ArrayBuffer | null>, unpacked.
const given = new Map();
export function expect(path) {
  let settle;
  given.set(path, new Promise(resolve => { settle = resolve; }));
  return settle;
}

const sha256 = async bytes =>
  btoa(String.fromCharCode(...new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))));

async function read(url, init, progress) {
  const stop = new AbortController();
  let timer;
  const alive = () => { clearTimeout(timer); timer = setTimeout(() => stop.abort(), STALL); };
  alive();
  try {
    const response = await fetch(url, { ...init, signal: stop.signal });
    if (response.status !== 200) {
      throw Object.assign(new Error(`HTTP ${response.status}`), { gone: [404, 410].includes(response.status) });
    }
    const reader = response.body.getReader();
    const chunks = [];
    let length = 0;
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      alive();
      chunks.push(value);
      length += value.length;
      progress?.(length);
    }
    const bytes = new Uint8Array(length);
    let at = 0;
    for (const chunk of chunks) { bytes.set(chunk, at); at += chunk.length; }
    return bytes;
  } finally { clearTimeout(timer); }
}

const inflate = (bytes, format) =>
  new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream(format))).arrayBuffer();

async function picture(bytes) {
  const image = await createImageBitmap(new Blob([bytes]));
  const { width, height } = image;
  if (Math.max(width, height) > 2048) throw new Error('Image too large');
  const context = new OffscreenCanvas(width, height).getContext('2d', { willReadFrequently: true });
  context.drawImage(image, 0, 0);
  image.close();
  return { buffer: context.getImageData(0, 0, width, height).data.buffer, width, height };
}

function rgba(bytes) {
  const out = new Uint8Array(bytes.length / 3 * 4);
  for (let i = 0, o = 0; i < bytes.length; i += 3, o += 4) {
    out[o] = bytes[i]; out[o + 1] = bytes[i + 1]; out[o + 2] = bytes[i + 2]; out[o + 3] = 255;
  }
  return out.buffer;
}

const unpack = {
  raw: async bytes => ({ buffer: bytes.buffer }),
  gzip: async bytes => ({ buffer: bytes[0] === 0x1f && bytes[1] === 0x8b ? await inflate(bytes, 'gzip') : bytes.buffer }),
  deflate: async bytes => ({ buffer: await inflate(bytes, 'deflate') }),
  rgb: async bytes => ({ buffer: rgba(bytes) }),
  image: picture,
};

const wait = ms => new Promise(resolve => setTimeout(resolve, ms));

/** Whether this build has the file. */
export const known = async path => path in await files();

// Resolves to {buffer, width?, height?}. `progress` gets the share that has arrived. Rejects with {gone: true} when the site no longer has
// this build's version of the file: only a reload of the page helps then.
export async function load(path, kind = 'raw', priority = 'auto', progress) {
  const early = given.get(path);
  if (early) {
    given.delete(path);
    const buffer = await early;
    if (buffer) return { buffer };
  }
  let last;
  for (const [attempt, delay] of [0, 350, 1000].entries()) {
    if (delay) await wait(delay);
    try {
      const entry = (await files())[path];
      if (!entry) throw Object.assign(new Error(`Not in this build: ${path}`), { gone: true });
      const url = new URL(path, site);
      url.searchParams.set('v', entry[0]);
      if (attempt) url.searchParams.set('attempt', attempt);
      const bytes = await read(url, { priority, cache: attempt ? 'reload' : 'default' }, progress && (n => progress(n / entry[1])));
      if (await sha256(bytes) !== entry[0]) {
        // The right length with other content is another version, not a damaged transfer.
        throw Object.assign(new Error(`Another version of ${path}`), { gone: bytes.length === entry[1] || attempt === 2 });
      }
      return await unpack[kind](bytes);
    } catch (error) {
      last = error;
      if (error.gone) break;
    }
  }
  if (last.gone) new BroadcastChannel('oculum').postMessage({ gone: here.pathname.split('/').at(-2) });
  throw last;
}

// As a worker: [id, path, kind, priority] in, [id, buffer, width, height] or [id, null, gone] out.
if (typeof WorkerGlobalScope !== 'undefined' && self.name === 'OCULUM files') {
  self.onmessage = async ({ data: [id, path, kind, priority] }) => {
    try {
      const { buffer, width = 0, height = 0 } = await load(path, kind, priority);
      self.postMessage([id, buffer, width, height], [buffer]);
    } catch (error) {
      self.postMessage([id, null, !!error.gone]);
    }
  };
}
