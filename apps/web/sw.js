// The build supplies hashes of the actual files served under this Pages scope.
const files = __FILE_HASHES__;
const root = new URL(self.registration.scope);
const cacheName = `oculum-files-${root.href}`;
const legacyPrefix = `oculum-static-${root.href}-`;
const pending = new Map();
const known = path => Object.hasOwn(files, path);
function key(path) {
  const url = new URL(path, root);
  url.searchParams.set('sha256', files[path]);
  return url.href;
}

// Bring forward downloads from the old build-wide cache once. Check each
// file separately and migrate sequentially to bound peak memory.
async function maintain() {
  await caches.delete('oculum-blocks-v1');
  const store = await caches.open(cacheName);
  const current = new Set(Object.keys(files).map(key));
  for (const request of await store.keys()) {
    if (!current.has(request.url)) await store.delete(request);
  }
  for (const name of await caches.keys()) {
    if (!name.startsWith(legacyPrefix)) continue;
    const old = await caches.open(name);
    for (const request of await old.keys()) {
      const path = new URL(request.url).pathname.slice(root.pathname.length) || 'index.html';
      if (!known(path) || await store.match(key(path))) continue;
      const response = await old.match(request);
      if (!response) continue;
      const hash = await crypto.subtle.digest('SHA-256', await response.clone().arrayBuffer());
      if (btoa(String.fromCharCode(...new Uint8Array(hash))) === files[path]) {
        await store.put(key(path), response);
      }
    }
    await caches.delete(name);
  }
}

self.addEventListener('install', event => event.waitUntil(self.skipWaiting()));
self.addEventListener('activate', event => {
  event.waitUntil((async () => {
    try { await maintain(); } catch (e) { console.warn('Atlas cache maintenance:', e); }
    await self.clients.claim();
  })());
});

// A connection can repeatedly drop just before the end of a large file.
// Only the last interactive mesh retry uses ranges. Keep the whole transfer
// on one deadline and never serve or cache an unverified partial response.
async function recoverMesh(url, digest, signal) {
  const step = 1024 * 1024;
  const limit = 64 * step;
  let bytes, offset = 0;
  do {
    const end = Math.min(offset + step, bytes?.length ?? limit) - 1;
    const response = await fetch(url, {
      headers: {Range: `bytes=${offset}-${end}`}, cache: 'no-store', signal,
    });
    // Static hosts may ignore Range. Validate the full file in that case too.
    if (response.status === 200 && !offset) {
      if (Number(response.headers.get('Content-Length')) > limit) throw new Error('Oversize mesh');
      bytes = new Uint8Array(await response.arrayBuffer());
      if (bytes.length > limit) throw new Error('Oversize mesh');
      break;
    }
    const range = /^bytes (\d+)-(\d+)\/(\d+)$/.exec(response.headers.get('Content-Range') || '');
    if (response.status !== 206 || !range) throw new Error('Missing mesh range');
    const [, first, last, total] = range.map(Number);
    if (first !== offset || total <= offset || total > limit ||
        last !== Math.min(end, total - 1) || (bytes && bytes.length !== total)) {
      throw new Error('Inconsistent mesh range');
    }
    const chunk = new Uint8Array(await response.arrayBuffer());
    if (chunk.length !== last - first + 1) throw new Error('Incomplete mesh range');
    bytes ??= new Uint8Array(total);
    bytes.set(chunk, offset);
    offset += chunk.length;
  } while (offset < bytes.length);
  const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
  if (btoa(String.fromCharCode(...hash)) !== digest) throw new Error('Mesh content changed');
  return new Response(bytes, {headers: {
    'Content-Type': 'application/octet-stream', 'Content-Length': String(bytes.length),
  }});
}

async function download(store, path, background, keep, ranges = false) {
  const url = new URL(path, root);
  // Interactive geometry and shader retries (including decoder fallback)
  // belong to Rust. The worker retries only unattended transfers and boot assets.
  const retries = !background && /\.(mesh|surface|wgsl)$/.test(path) ? 0 : 2;
  for (let attempt = 0; ; attempt++) {
    try {
      // Check the decoded response against the manifest before caching it.
      // This also rejects truncated transfers and mixed deployment versions.
      const signal = typeof AbortSignal.timeout === 'function' ? AbortSignal.timeout(90000) : undefined;
      const response = ranges ? await recoverMesh(url, files[path], signal) : await fetch(url, {
        integrity: `sha256-${files[path]}`,
        priority: background ? 'low' : 'auto',
        cache: attempt ? 'reload' : 'no-cache',
        signal,
      });
      if (response.status !== 200) throw new Error(`HTTP ${response.status}`);
      if (!store) return response;
      const save = store.put(key(path), response.clone());
      if (background) {
        try {
          await save;
        } catch (error) {
          throw error;
        }
        return response;
      }
      // Hand the foreground response to the page at once; the cache copy
      // finishes in parallel, kept alive by the fetch event's waitUntil.
      keep(save);
      return response;
    } catch (error) {
      if (error.name === 'QuotaExceededError' || attempt >= retries) throw error;
    }
  }
}

async function load(path, background, retry, keep = () => {}, hit = () => {}, ranges = false) {
  let store, saved;
  try {
    store = await caches.open(cacheName);
    if (!retry) saved = await store.match(key(path), {ignoreVary:true});
  } catch (error) {
    if (background) throw error;
    store = null;
  }
  if (saved && !retry) {
    hit();
    return saved;
  }
  // A foreground request can join a transfer already in progress. Only a
  // failed decode should force a new transfer for the same object.
  let entry = pending.get(path);
  if (!entry || retry) {
    const next = { promise: null, saved: null };
    next.promise = download(store, path, background, save => {
      // Share the transfer until the cache write becomes visible. A foreground
      // reader needs the response now; an offline check needs the write result.
      next.saved = save;
      keep(save.catch(() => {}));
    }, ranges);
    pending.set(path, next);
    const remove = () => {
      if (pending.get(path) === next) pending.delete(path);
    };
    next.promise.then(() => next.saved).then(remove, remove);
    entry = next;
  }
  const response = await entry.promise;
  if (background && entry.saved) await entry.saved;
  return response.clone();
}

self.addEventListener('fetch', event => {
  const request = event.request;
  const url = new URL(request.url);
  if (request.method !== 'GET' || url.origin !== root.origin ||
      !url.pathname.startsWith(root.pathname) || request.headers.has('Range')) return;
  const path = url.pathname.slice(root.pathname.length) || 'index.html';
  if (path === 'offline-step') {
    const asset = url.searchParams.get('asset');
    if (!known(asset)) {
      event.respondWith(new Response(null, {status:400}));
      return;
    }
    const headers = {'Cache-Control':'no-store'};
    event.respondWith(load(asset, true, false, undefined, () => { headers['X-Atlas-Hit'] = '1'; })
      .then(() => new Response(null, {status:204, headers}))
      .catch(e => new Response(null, {status:e.name === 'QuotaExceededError' ? 507 : 503})));
    return;
  }
  // version.json and the worker update check always go to the server.
  if (!known(path)) return;
  const retry = request.cache === 'no-store' || Number(url.searchParams.get('attempt')) > 0 ||
    Number(url.searchParams.get('r')) > 0;
  const waits = [];
  let release;
  const keepAlive = new Promise(resolve => { release = resolve; });
  event.waitUntil(keepAlive);
  const ranges = path.endsWith('.mesh') && url.searchParams.get('attempt') === '2';
  const response = load(path, false, retry, save => waits.push(Promise.resolve(save)), undefined, ranges)
    .catch(() => new Response(null, {status:503, headers:{'Cache-Control':'no-store'}}));
  event.respondWith(response);
  Promise.resolve(response).then(
    () => Promise.allSettled(waits).then(release),
    () => release()
  );
});
