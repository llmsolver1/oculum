// Runs the real sw.js against a fake host, cache and tabs.
import { describe, expect, test } from 'bun:test';
import { createHash } from 'node:crypto';
import vm from 'node:vm';

const source = await Bun.file(new URL('../../apps/web/sw.js', import.meta.url)).text();
const origin = 'https://x.test/oculum/';
const sha = (s: string) => createHash('sha256').update(s).digest('base64');
type Files = Record<string, string>;
const code = (path: string) => !/^(index\.html$|anatomy\/|packs\/)/.test(path);

/** A site: one host, one browser profile, any number of tabs and service worker versions. */
class Site {
  host: Record<string, string> = {};
  requests: string[] = [];
  urls: string[] = [];
  stores = new Map<string, Map<string, Response>>();
  tabs: { build: string | null }[] = [];
  registration: any = { scope: origin, active: null, waiting: null };
  truncate: string | null = null;

  list = (files: Files) => JSON.stringify({ files: Object.fromEntries(Object.entries(files).map(([p, b]) => [p, [sha(b), b.length]])) });
  deploy(build: string, files: Files) {
    this.host = { [`b/${build}/files.json`]: this.list(files) };
    for (const [path, body] of Object.entries(files)) this.host[code(path) ? `b/${build}/${path}` : path] = body;
  }
  caches = {
    open: async (name: string) => {
      if (!this.stores.has(name)) this.stores.set(name, new Map());
      const m = this.stores.get(name)!;
      const href = (k: any) => (typeof k === 'string' ? k : k.url);
      return {
        match: async (k: any) => m.get(href(k))?.clone(),
        put: async (k: any, r: Response) => { m.set(href(k), r); },
        keys: async () => [...m.keys()].map(url => ({ url })),
        delete: async (k: any) => m.delete(href(k)),
      };
    },
    keys: async () => [...this.stores.keys()],
    delete: async (name: string) => this.stores.delete(name),
  };
  fetch = async (input: any, init: any = {}) => {
    const url = new URL(typeof input === 'string' ? input : input.url ?? input.href);
    const path = url.pathname.replace('/oculum/', '') || 'index.html';
    this.requests.push(path);
    this.urls.push(url.href.slice(origin.length));
    const body = this.host[path];
    if (body === undefined) return new Response('', { status: 404 });
    const range = /bytes=(\d+)-(\d+)/.exec(init.headers?.Range ?? '');
    if (range) {
      const [from, to] = [Number(range[1]), Math.min(Number(range[2]), body.length - 1)];
      return new Response(body.slice(from, to + 1), { status: 206, headers: { 'Content-Range': `bytes ${from}-${to}/${body.length}` } });
    }
    return new Response(this.truncate === path ? body.slice(0, -1) : body, { status: 200 });
  };
  worker(build: string) {
    const handlers: Record<string, (e: any) => void> = {};
    const state = { skipped: false };
    const self: any = {
      registration: this.registration, navigator: {},
      addEventListener: (type: string, f: any) => { handlers[type] = f; },
      skipWaiting: async () => { state.skipped = true; },
      clients: {
        claim: async () => {},
        matchAll: async () => this.tabs.map(tab => ({
          postMessage: (_: string, [port]: MessagePort[]) => { if (tab.build) port.postMessage(tab.build); },
        })),
      },
    };
    vm.runInNewContext(source.replace('__BUILD_ID__', build), {
      self, caches: this.caches, fetch: this.fetch, crypto, URL, Map, Set, Response, Promise, Object, Number, String,
      Uint8Array, AbortController, MessageChannel, btoa, console, Error, setTimeout: (f: any, ms: number) => setTimeout(f, ms > 1000 ? 30 : ms), clearTimeout,
    });
    const event = async (type: string, extra: any = {}) => {
      const waits: Promise<unknown>[] = [];
      let reply: Promise<Response> | undefined;
      handlers[type]({ ...extra, waitUntil: (p: any) => waits.push(p), respondWith: (p: any) => { reply = Promise.resolve(p); } });
      const response = await reply;
      const text = response ? await response.text() : null;
      await Promise.all(waits);
      return { status: response?.status, text, headers: response?.headers };
    };
    const get = (path: string, init: any = {}) => event('fetch', {
      request: { url: origin + path, method: 'GET', headers: new Headers(init.headers), cache: init.cache ?? 'default' }, isReload: init.isReload,
    });
    return { event, get, state };
  }
  kept = () => [...(this.stores.get(`oculum-files-${origin}`)?.keys() ?? [])].map(k => new URL(k).pathname.replace('/oculum/', ''));
}

const A: Files = { 'index.html': 'page A', 'app.js': 'app A', 'app_bg.wasm': 'wasm A', 'render.js': 'render A', 'anatomy/x.mesh': 'mesh A', 'anatomy/same.mesh': 'same' };
const B: Files = { ...A, 'index.html': 'page B', 'app.js': 'app B', 'app_bg.wasm': 'wasm B', 'render.js': 'render B', 'anatomy/x.mesh': 'mesh B' };
const v = (body: string) => `?v=${encodeURIComponent(sha(body))}`;

async function openA(site: Site) {
  site.deploy('A', A);
  const a = site.worker('A');
  await a.event('install');
  await a.event('activate');
  site.registration.active = a;
  site.tabs.push({ build: 'A' });
  expect((await a.get('')).text).toBe('page A');
  expect((await a.get('b/A/app.js')).text).toBe('app A');
  expect((await a.get('anatomy/x.mesh' + v('mesh A'))).text).toBe('mesh A');
  return a;
}

describe('a tab never mixes builds', () => {
  test('after a deploy, an open tab keeps its files under the old and the new worker', async () => {
    const site = new Site();
    const a = await openA(site);
    site.deploy('B', B);
    const b = site.worker('B');
    await b.event('install');
    expect(b.state.skipped).toBe(false);
    expect((await a.get('b/A/app.js')).text).toBe('app A');
    // Another tab accepts the update: the new worker now also serves the old tab.
    await b.event('activate');
    expect((await b.get('b/A/app.js')).text).toBe('app A');
    expect((await b.get('anatomy/x.mesh' + v('mesh A'))).text).toBe('mesh A');
    expect((await b.get('b/B/app.js')).text).toBe('app B');
    expect((await b.get('anatomy/x.mesh' + v('mesh B'))).text).toBe('mesh B');
  });

  test('a file the old tab had not fetched yet fails, it is not replaced', async () => {
    const site = new Site();
    const a = await openA(site);
    site.deploy('B', B);
    site.stores.get(`oculum-files-${origin}`)!.delete(`${origin}anatomy/x.mesh?sha256=${encodeURIComponent(sha('mesh A'))}`);
    for (const worker of [a, site.worker('B')]) {
      const late = await worker.get('b/A/render.js');
      expect([late.status, late.text?.includes('render B')]).toEqual([410, false]);
      // Also when the old worker still controls the tab and the host has the new content.
      expect((await worker.get('anatomy/x.mesh' + v('mesh A'))).status).toBe(410);
    }
    const site2 = new Site();
    site2.deploy('B', B);
    const other = await site2.worker('B').get('anatomy/x.mesh' + v('mesh A'));
    expect(other.status).toBe(410);
    // Unchanged data still loads for the old tab.
    expect((await site2.worker('B').get('anatomy/same.mesh' + v('same'))).text).toBe('same');
  });

  test('old files go only when no tab uses them', async () => {
    const site = new Site();
    await openA(site);
    site.deploy('B', B);
    const b = site.worker('B');
    await b.event('install');
    await b.event('activate');
    expect(site.kept()).toContain('b/A/files.json');
    site.tabs[0].build = null; // A tab that does not answer may need anything.
    await b.event('message', { data: 'started' });
    expect(site.kept()).toContain('b/A/files.json');
    site.tabs = [{ build: 'B' }];
    await b.event('message', { data: 'started' });
    expect(site.kept()).not.toContain('b/A/files.json');
    expect((await b.get('anatomy/x.mesh' + v('mesh A'))).status).toBe(410);
    expect((await b.get('anatomy/x.mesh' + v('mesh B'))).text).toBe('mesh B');
  });
});

describe('taking over', () => {
  test('waits for the reader, except over the worker of the old design', async () => {
    const site = new Site();
    await openA(site);
    site.deploy('B', B);
    const b = site.worker('B');
    await b.event('install');
    expect(b.state.skipped).toBe(false);
    await b.event('message', { data: 'activate' });
    expect(b.state.skipped).toBe(true);

    const old = new Site();
    old.registration.active = {};
    old.deploy('B', B);
    const first = old.worker('B');
    await first.event('install');
    expect(first.state.skipped).toBe(true);
  });

  test('reloading the only tab lets a waiting build in, a second tab does not', async () => {
    const site = new Site();
    const a = await openA(site);
    const messages: string[] = [];
    site.registration.waiting = { postMessage: (m: string) => messages.push(m) };
    expect((await a.get('')).text).toBe('page A');
    expect(messages).toEqual([]);
    expect((await a.get('', { isReload: true })).headers?.get('Refresh')).toBe('0');
    expect(messages).toEqual(['activate']);
    site.tabs.push({ build: 'A' });
    expect((await a.get('', { isReload: true })).text).toBe('page A');
  });
});

describe('transfers', () => {
  test('a cut file is never stored, and the piecewise retry recovers it', async () => {
    const site = new Site();
    const a = await openA(site);
    site.truncate = 'anatomy/same.mesh';
    // 503: the loader tries again. 410 would mean that another try cannot help.
    expect((await a.get('anatomy/same.mesh' + v('same'))).status).toBe(503);
    expect(site.kept()).not.toContain('anatomy/same.mesh');
    expect((await a.get('anatomy/same.mesh' + v('same') + '&attempt=2')).text).toBe('same');
    expect(site.kept()).toContain('anatomy/same.mesh');
  });

  test('readers of one file share one transfer', async () => {
    const site = new Site();
    const a = await openA(site);
    site.requests = [];
    const [one, two, saved] = await Promise.all([
      a.get('anatomy/same.mesh' + v('same')), a.get('anatomy/same.mesh' + v('same')), a.get('offline-step?asset=anatomy/same.mesh'),
    ]);
    expect([one.text, two.text, saved.status]).toEqual(['same', 'same', 204]);
    expect(site.requests).toEqual(['anatomy/same.mesh']);
    expect((await a.get('offline-step?asset=anatomy/same.mesh')).headers?.get('X-Atlas-Hit')).toBe('1');
    expect((await a.get('offline-step?asset=nothing')).status).toBe(400);
  });

  test('saving a file asks for the address the page used, so the browser cache can answer', async () => {
    const site = new Site();
    const a = await openA(site);
    site.urls = [];
    await a.get('offline-step?asset=anatomy/same.mesh');
    expect(site.urls).toEqual(['anatomy/same.mesh' + v('same')]);
  });

  test('works offline from the copy', async () => {
    const site = new Site();
    const a = await openA(site);
    site.host = {};
    expect((await a.get('')).text).toBe('page A');
    expect((await a.get('b/A/app.js')).text).toBe('app A');
    expect((await a.get('version.json')).status).toBeUndefined();
  });
});
