// Runs the real loader.js against a fake site.
import { beforeEach, expect, test } from 'bun:test';
import { createHash } from 'node:crypto';
import { deflateSync, gzipSync } from 'node:zlib';

const sha = (b: Uint8Array) => createHash('sha256').update(b).digest('base64');
const text = (b: ArrayBuffer) => new TextDecoder().decode(b);
const mesh = new Uint8Array(gzipSync('mesh of this build'));
const list: Record<string, [string, number]> = {
  'anatomy/x.mesh': [sha(mesh), mesh.length],
  'anatomy/ct.ctz': [sha(new Uint8Array(deflateSync('slices'))), deflateSync('slices').length],
  'anatomy/plate.rgb': [sha(new Uint8Array([1, 2, 3, 4, 5, 6])), 6],
};
let replies: (() => Response)[] = [];
let asked: string[] = [];
globalThis.fetch = (async (input: any) => {
  const url = new URL(String(input));
  if (url.pathname.endsWith('files.json')) return Response.json({ build: 'A', files: list });
  asked.push(url.search);
  return (replies.length > 1 ? replies.shift()! : replies[0])();
}) as any;
const messages: unknown[] = [];
new BroadcastChannel('oculum').onmessage = (e: MessageEvent) => { messages.push(e.data); };
const { load, expect: await_ } = await import('../../apps/web/loader.js') as any;
beforeEach(() => { asked = []; messages.length = 0; });

test('unpacks a verified file and names the content it wants', async () => {
  replies = [() => new Response(mesh)];
  expect(text((await load('anatomy/x.mesh', 'gzip')).buffer)).toBe('mesh of this build');
  expect(asked).toEqual([`?v=${encodeURIComponent(sha(mesh))}`]);
  replies = [() => new Response(deflateSync('slices'))];
  expect(text((await load('anatomy/ct.ctz', 'deflate')).buffer)).toBe('slices');
  replies = [() => new Response(new Uint8Array([1, 2, 3, 4, 5, 6]))];
  expect([...new Uint8Array((await load('anatomy/plate.rgb', 'rgb')).buffer)]).toEqual([1, 2, 3, 255, 4, 5, 6, 255]);
});

test('a cut transfer is tried again', async () => {
  replies = [() => new Response(mesh.slice(0, -3)), () => new Response(mesh)];
  expect(text((await load('anatomy/x.mesh', 'gzip')).buffer)).toBe('mesh of this build');
  expect(asked[1]).toContain('attempt=1');
  expect(messages).toEqual([]);
});

test('content of another build is refused at once and reported', async () => {
  const other = new Uint8Array(mesh); other[mesh.length - 1] ^= 1; // Same length, other content.
  replies = [() => new Response(other)];
  expect(await load('anatomy/x.mesh', 'gzip').catch((e: any) => e.gone)).toBe(true);
  expect(asked.length).toBe(1);
  await Bun.sleep(20);
  expect(messages.length).toBe(1);
});

test('a file the site no longer has is reported, a broken connection is not', async () => {
  replies = [() => new Response('', { status: 404 })];
  expect(await load('anatomy/x.mesh', 'gzip').catch((e: any) => e.gone)).toBe(true);
  expect(await load('anatomy/unknown.mesh', 'gzip').catch((e: any) => e.gone)).toBe(true);
  await Bun.sleep(20);
  messages.length = 0;
  replies = [() => { throw new TypeError('network'); }];
  expect(await load('anatomy/x.mesh', 'gzip').catch((e: any) => !!e.gone)).toBe(false);
  await Bun.sleep(20);
  expect(messages).toEqual([]);
});

test('a file the page already has is not downloaded again', async () => {
  replies = [() => new Response(mesh)];
  await_('anatomy/x.mesh')(new TextEncoder().encode('from the page').buffer);
  expect(text((await load('anatomy/x.mesh', 'gzip')).buffer)).toBe('from the page');
  expect(asked).toEqual([]);
  await_('anatomy/x.mesh')(null); // The page had nothing to give.
  expect(text((await load('anatomy/x.mesh', 'gzip')).buffer)).toBe('mesh of this build');
});
