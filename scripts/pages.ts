#!/usr/bin/env bun
// Serves a built site the way GitHub Pages does (gzip, ETag, 10 minutes of cache), at the speed
// of a slow connection. For measuring the start.
//   bun scripts/pages.ts DIR [--port 5480] [--net 4g|slow4g|none]
// GET /__log returns the requests so far and clears them. Every connection shares one link, so
// parallel downloads compete as they do on a phone.
import { createHash } from 'node:crypto';
import { join, normalize } from 'node:path';
import { parseArgs } from 'node:util';
import { gzipSync } from 'node:zlib';

export const NETS = {
  '4g': { mbit: 9, delay: 85 },
  slow4g: { mbit: 1.6, delay: 150 },
  none: { mbit: Infinity, delay: 0 },
} as const;
const TYPES: Record<string, string> = {
  html: 'text/html; charset=utf-8', js: 'text/javascript; charset=utf-8', json: 'application/json; charset=utf-8',
  wasm: 'application/wasm', jpg: 'image/jpeg', ttf: 'font/ttf', md: 'text/markdown; charset=utf-8',
};
const CHUNK = 16 * 1024;

export function serve(dir: string, port: number, net: keyof typeof NETS) {
  const { mbit, delay } = NETS[net];
  const perByte = 8 / (mbit * 1000); // ms
  let free = 0; // When the link has sent everything queued so far.
  let log: { path: string; bytes: number; status: number; start: number; end: number }[] = [];
  const packed = new Map<string, { body: Uint8Array; tag: string; type: string; gzip: boolean }>();
  const load = async (path: string) => {
    let entry = packed.get(path);
    if (!entry) {
      const file = Bun.file(join(dir, path));
      if (!await file.exists()) return null;
      const raw = await file.bytes();
      const type = TYPES[path.split('.').at(-1)!] ?? 'application/octet-stream';
      const gzip = /html|javascript|json|wasm|markdown/.test(type);
      entry = { body: gzip ? gzipSync(raw, { level: 6 }) : raw, tag: `"${createHash('sha1').update(raw).digest('hex').slice(0, 16)}"`, type, gzip };
      packed.set(path, entry);
    }
    return entry;
  };
  const server = Bun.serve({
    port, hostname: '127.0.0.1', idleTimeout: 0,
    async fetch(request) {
      const url = new URL(request.url);
      const path = normalize(decodeURIComponent(url.pathname)).replace(/^\/+/, '') || 'index.html';
      if (path === '__log') { const out = log; log = []; return Response.json(out); }
      const row = { path, bytes: 0, status: 200, start: performance.now(), end: 0 };
      log.push(row);
      await Bun.sleep(delay);
      const entry = await load(path);
      const finish = (status: number, headers: Record<string, string> = {}) => {
        Object.assign(row, { status, end: performance.now() });
        return new Response(null, { status, headers });
      };
      if (!entry) return finish(404);
      const headers: Record<string, string> = { 'Content-Type': entry.type, ETag: entry.tag, 'Cache-Control': 'max-age=600' };
      if (request.headers.get('if-none-match')?.includes(entry.tag)) return finish(304, headers);
      if (entry.gzip) headers['Content-Encoding'] = 'gzip';
      headers['Content-Length'] = String(entry.body.length);
      let at = 0;
      return new Response(new ReadableStream({
        async pull(controller) {
          const chunk = entry.body.subarray(at, at + CHUNK);
          const now = performance.now();
          free = Math.max(free, now) + chunk.length * perByte;
          if (free - now > 1) await Bun.sleep(free - now);
          at += chunk.length;
          row.bytes = at;
          if (chunk.length) controller.enqueue(chunk);
          if (at >= entry.body.length) { row.end = performance.now(); controller.close(); }
        },
      }), { headers });
    },
  });
  return server;
}

if (import.meta.main) {
  const { values, positionals } = parseArgs({ allowPositionals: true, options: { port: { type: 'string', default: '5480' }, net: { type: 'string', default: '4g' } } });
  if (!positionals[0] || !(values.net! in NETS)) { console.error('usage: bun scripts/pages.ts DIR [--port 5480] [--net 4g|slow4g|none]'); process.exit(2); }
  serve(positionals[0], Number(values.port), values.net as keyof typeof NETS);
  console.log(`http://localhost:${values.port}/ (${values.net})`);
}
