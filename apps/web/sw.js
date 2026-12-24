// Keeps the files a reader has used, by content, so the atlas opens fast and works offline.
//
// A tab never gets a file from another build. Code is asked for as b/<build>/<name> and data as
// <path>?v=<sha-256>, so each request says which content it needs. This worker finds that content
// or fails. It never answers with a different version.
const BUILD = '__BUILD_ID__';
const root = new URL(self.registration.scope);
const STORE = `oculum-files-${root.href}`;
const LEGACY = `oculum-static-${root.href}-`;
const CORE = ['index.html', 'app.js', 'app_bg.wasm.br', 'app_bg.wasm', 'program.js', 'start.js', 'bar.js', 'unpack.wasm', 'render.js', 'loader.js', 'male.avif', 'female.avif'];
const MARK = new URL('builds', root).href;  // Present once a worker of this design has run.
const MB = 1024 * 1024;

const lists = new Map();    // build -> Promise<{path: [sha256, bytes]}>
const pending = new Map();  // key -> transfer in progress
let tidied = false;

const key = (path, sha) => {
  const url = new URL(path, root);
  url.search = '';
  url.searchParams.set('sha256', sha);
  return url.href;
};
const listUrl = build => new URL(`b/${build}/files.json`, root).href;
const sha256 = async bytes =>
  btoa(String.fromCharCode(...new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))));
const isCode = path => !/^(index\.html$|anatomy\/|packs\/)/.test(path);
const address = (path, build) => new URL(isCode(path) ? `b/${build}/${path}` : path, root);

// The files of a build. The list of an older build is only in the cache.
function files(build) {
  let list = lists.get(build);
  if (!list) {
    list = (async () => {
      const store = await caches.open(STORE).catch(() => null);
      const saved = await store?.match(listUrl(build));
      if (saved) return (await saved.json()).files;
      const response = await fetch(listUrl(build), { cache: 'no-cache' });
      if (!response.ok) throw new Error(`No file list for build ${build}`);
      const copy = response.clone();
      const { files } = await response.json();
      await store?.put(listUrl(build), copy).catch(() => {});
      return files;
    })();
    lists.set(build, list);
    list.catch(() => lists.delete(build));
  }
  return list;
}

self.addEventListener('install', event => event.waitUntil((async () => {
  const list = await files(BUILD);
  // The worker before this design takes over at once and deletes older files. Its tabs reload
  // themselves until the new worker answers, so replace it without waiting. This happens once.
  const store = await caches.open(STORE);
  if (self.registration.active && !await store.match(MARK)) await self.skipWaiting();
  // Fetch the new program now, so accepting the update is quick. Failure is not fatal.
  if (self.registration.active && !self.navigator?.connection?.saveData) {
    for (const path of CORE) {
      // One copy of the program is enough.
      if (path === 'app_bg.wasm' && list['app_bg.wasm.br']) continue;
      if (list[path]) await load(item(path, list[path][0], BUILD), { background: true }).catch(() => {});
    }
  }
})()));

self.addEventListener('activate', event => event.waitUntil((async () => {
  const store = await caches.open(STORE);
  await store.put(MARK, new Response(BUILD)).catch(() => {});
  await tidy().catch(error => console.warn('Atlas cache:', error));
  await self.clients.claim();
})()));

self.addEventListener('message', event => {
  if (event.data === 'activate') event.waitUntil(self.skipWaiting());
  // A page reports that it has started: a good moment to remove what no tab needs.
  else if (event.data === 'started' && !tidied) event.waitUntil(tidy().catch(() => {}));
});

// Ask every open tab which build it runs. A tab that does not answer may need anything.
async function builds() {
  const tabs = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
  return Promise.all(tabs.map(tab => new Promise(resolve => {
    const { port1, port2 } = new MessageChannel();
    const timer = setTimeout(() => resolve(null), 3000);
    port1.onmessage = ({ data }) => { clearTimeout(timer); resolve(data); };
    tab.postMessage('build?', [port2]);
  })));
}

// Delete files that no open tab and not the current build can ask for.
async function tidy() {
  const open = await builds();
  if (open.includes(null)) return;
  const wanted = new Set([MARK]);
  for (const build of new Set([BUILD, ...open])) {
    wanted.add(listUrl(build));
    for (const [path, [sha]] of Object.entries(await files(build))) wanted.add(key(path, sha));
  }
  const store = await caches.open(STORE);
  for (const request of await store.keys()) {
    if (!wanted.has(request.url)) await store.delete(request);
  }
  for (const name of await caches.keys()) {
    if (name.startsWith(LEGACY) || name === 'oculum-blocks-v1') await caches.delete(name);
  }
  for (const build of lists.keys()) {
    if (build !== BUILD && !open.includes(build)) lists.delete(build);
  }
  tidied = open.every(build => build === BUILD);
}

// Data has the same address as in the page: the browser cache may have it already.
const item = (path, sha, build, bytes = 0) => {
  const version = /^(anatomy|packs)\//.test(path) ? `?v=${encodeURIComponent(sha)}` : '';
  return { path, sha, bytes, key: key(path, sha), url: address(path, build).href + version };
};

// A connection can drop repeatedly just before the end of a large file. The last try asks for
// 1 MiB at a time, so a drop costs one piece.
async function pieces(url, signal) {
  const limit = 64 * MB;
  let bytes, offset = 0;
  do {
    const end = Math.min(offset + MB, bytes?.length ?? limit) - 1;
    const response = await fetch(url, { headers: { Range: `bytes=${offset}-${end}` }, cache: 'no-store', signal });
    // Static hosts may ignore Range and send everything.
    if (response.status === 200 && !offset) return new Uint8Array(await response.arrayBuffer());
    const range = /^bytes (\d+)-(\d+)\/(\d+)$/.exec(response.headers.get('Content-Range') || '');
    if (response.status !== 206 || !range) throw new Error('Missing range');
    const [, first, last, total] = range.map(Number);
    if (first !== offset || total <= offset || total > limit ||
        last !== Math.min(end, total - 1) || (bytes && bytes.length !== total)) throw new Error('Inconsistent range');
    const chunk = new Uint8Array(await response.arrayBuffer());
    if (chunk.length !== last - first + 1) throw new Error('Incomplete range');
    bytes ??= new Uint8Array(total);
    bytes.set(chunk, offset);
    offset += chunk.length;
  } while (offset < bytes.length);
  return bytes;
}

// Read a response, and give up when no byte has arrived for 30 s. A deadline for the whole
// file would make large files impossible on slow connections.
async function readAll(response, stop) {
  const reader = response.body.getReader();
  const chunks = [];
  let length = 0;
  for (;;) {
    const timer = setTimeout(() => stop?.abort(), 30000);
    const { value, done } = await reader.read().finally(() => clearTimeout(timer));
    if (done) break;
    chunks.push(value);
    length += value.length;
  }
  const bytes = new Uint8Array(length);
  let at = 0;
  for (const chunk of chunks) { bytes.set(chunk, at); at += chunk.length; }
  return bytes;
}

async function save(store, want, bytes, headers) {
  if (await sha256(bytes) !== want.sha) {
    // Too short is a broken transfer, worth another try. Anything else is another version.
    const cut = bytes.length < want.bytes;
    throw Object.assign(new Error(`${cut ? 'Part' : 'Another version'} of ${want.path}`), { gone: !cut });
  }
  await store?.put(want.key, new Response(bytes, { headers }));
}

const plain = headers => ({ 'Content-Type': headers.get('Content-Type') || 'application/octet-stream' });

// Fetch once. A page gets program files as they arrive: streaming compile and progress depend on
// it, and their folder belongs to one build. Only a verified copy is stored.
async function transfer(store, want, { background, retry, ranges }) {
  const stop = new AbortController();
  const cache = retry ? 'reload' : 'no-cache';
  if (ranges) {
    const bytes = await pieces(want.url, stop.signal);
    const headers = { 'Content-Type': 'application/octet-stream' };
    await save(store, want, bytes, headers);
    return { response: new Response(bytes, { headers }), saved: Promise.resolve() };
  }
  const response = await fetch(want.url, { cache, priority: background ? 'low' : 'auto', signal: stop.signal });
  if (response.status !== 200) {
    throw Object.assign(new Error(`HTTP ${response.status}`), { gone: response.status === 404 });
  }
  const copy = background ? response : response.clone();
  const saved = readAll(copy, stop).then(bytes => save(store, want, bytes, plain(response.headers)));
  if (background) await saved;
  saved.catch(() => {});
  return { response: background ? null : response, saved };
}

// strict: check before answering. For data, which is used only when it is complete: the host may
// already have the version of another build.
async function load(want, { background = false, retry = false, ranges = false, strict = false, keep = () => {} } = {}) {
  let store = null;
  try {
    store = await caches.open(STORE);
    const saved = retry ? null : await store.match(want.key, { ignoreVary: true });
    if (saved) return { response: saved, hit: true };
  } catch (error) {
    if (background) throw error;  // Nothing can be kept without storage.
  }
  // Join a transfer of the same file. Only a failed check forces a new one.
  let entry = pending.get(want.key);
  if (!entry || retry) {
    entry = transfer(store, want, { background, retry, ranges });
    pending.set(want.key, entry);
    const done = () => { if (pending.get(want.key) === entry) pending.delete(want.key); };
    entry.then(({ saved }) => saved).then(done, done);
  }
  const { response, saved } = await entry;
  keep(saved.catch(() => {}));
  if (background || strict) await saved;
  if (background) return { response: null };
  // The transfer was started in the background: its copy is in the store by now.
  if (!response) return { response: await store.match(want.key, { ignoreVary: true }) };
  return { response: response.clone() };
}

const failed = (status, why) => new Response(why, { status, headers: { 'Cache-Control': 'no-store' } });

// The page itself. With no other tab open, a waiting build can take over first. A reload counts
// its own tab, which is about to go.
async function page(event) {
  if (self.registration.waiting) {
    const reload = event.isReload || ['reload', 'no-cache'].includes(event.request.cache);
    const tabs = await self.clients.matchAll({ type: 'window' });
    if (tabs.length <= (reload ? 1 : 0)) {
      self.registration.waiting.postMessage('activate');
      return new Response('', { headers: { Refresh: '0', 'Content-Type': 'text/html' } });
    }
  }
  const list = await files(BUILD);
  const want = item('index.html', list['index.html'][0], BUILD);
  const { response } = await load(want, { keep: saved => event.waitUntil(saved) });
  return response;
}

async function answer(event, rel, url) {
  const code = /^b\/([^/]+)\/(.+)$/.exec(rel);
  const build = code ? code[1] : BUILD;
  const path = code ? code[2] : rel;
  if (code && path === 'files.json') {
    await files(build);
    return (await (await caches.open(STORE)).match(listUrl(build))) ?? fetch(event.request);
  }
  const own = (await files(build))[path];
  const sha = (!code && url.searchParams.get('v')) || own?.[0];
  if (!sha) return fetch(event.request);
  const attempt = Number(url.searchParams.get('attempt')) || 0;
  const { response } = await load(item(path, sha, build, sha === own?.[0] ? own[1] : 0), {
    retry: attempt > 0 || event.request.cache === 'no-store' || event.request.cache === 'reload',
    ranges: attempt === 2 && !code,
    strict: !code,
    keep: saved => event.waitUntil(saved),
  });
  return response;
}

// Save one file for offline use. 204: saved. 507: storage is full. 503: anything else.
async function keepFile(url) {
  const path = url.searchParams.get('asset');
  const entry = (await files(BUILD))[path];
  if (!entry) return failed(400, 'Unknown file');
  try {
    const { hit } = await load(item(path, entry[0], BUILD), { background: true });
    const headers = { 'Cache-Control': 'no-store', ...(hit && { 'X-Atlas-Hit': '1' }) };
    return new Response(null, { status: 204, headers });
  } catch (error) {
    return failed(error.name === 'QuotaExceededError' ? 507 : 503, error.message);
  }
}

self.addEventListener('fetch', event => {
  const { request } = event;
  const url = new URL(request.url);
  if (request.method !== 'GET' || url.origin !== root.origin ||
      !url.pathname.startsWith(root.pathname) || request.headers.has('Range')) return;
  const rel = url.pathname.slice(root.pathname.length);
  if (rel === 'offline-step') return event.respondWith(keepFile(url));
  if (rel === '' || rel === 'index.html') {
    return event.respondWith(page(event).catch(() => fetch(request)));
  }
  // version.json and the check for a new worker always go to the server.
  if (!/^(b|anatomy|packs)\//.test(rel)) return;
  event.respondWith(answer(event, rel, url).catch(error => failed(error.gone ? 410 : 503, error.message)));
});
