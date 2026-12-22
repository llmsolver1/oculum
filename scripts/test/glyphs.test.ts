// The app embeds only its own fonts. Every character it can show must be in one of them.
import { expect, test } from 'bun:test';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { brotliDecompressSync } from 'node:zlib';

const root = join(import.meta.dir, '../..');
// Drawn with the reader's own system fonts. Do not add to these: use an icon or another sign.
const SYSTEM = '⌀⏸❚↺⌄⇅◐☰';

/** Characters of a WOFF2 font, from its cmap table (formats 4 and 12). */
function characters(file: string): Set<number> {
  const b = readFileSync(file);
  const tables = b.readUInt16BE(12), packed = b.readUInt32BE(20);
  let at = 48, offset = 0, cmap: [number, number] | null = null;
  const base128 = () => { let n = 0; for (;;) { const x = b[at++]; n = n * 128 + (x & 127); if (x < 128) return n; } };
  for (let i = 0; i < tables; i++) {
    const flags = b[at++], known = flags & 63;
    const tag = known === 63 ? b.toString('latin1', at, (at += 4)) : known === 0 ? 'cmap' : known === 10 ? 'glyf' : known === 11 ? 'loca' : '';
    const size = base128();
    const version = flags >> 6;
    const stored = (tag === 'glyf' || tag === 'loca' ? version !== 3 : version !== 0) ? base128() : size;
    if (tag === 'cmap') cmap = [offset, stored];
    offset += stored;
  }
  const data = brotliDecompressSync(b.subarray(at, at + packed)).subarray(cmap![0], cmap![0] + cmap![1]);
  const out = new Set<number>();
  for (let i = 0; i < data.readUInt16BE(2); i++) {
    const t = data.subarray(data.readUInt32BE(4 + i * 8 + 4));
    const format = t.readUInt16BE(0);
    if (format === 12) {
      for (let g = 0; g < t.readUInt32BE(12); g++) for (let c = t.readUInt32BE(16 + g * 12); c <= t.readUInt32BE(20 + g * 12); c++) out.add(c);
    } else if (format === 4) {
      const n = t.readUInt16BE(6);
      for (let s = 0; s < n; s += 2) {
        const end = t.readUInt16BE(14 + s), start = t.readUInt16BE(16 + n + s), delta = t.readUInt16BE(16 + 2 * n + s);
        const at = 16 + 3 * n + s, range = t.readUInt16BE(at);
        for (let c = start; c <= end && c !== 0xffff; c++) {
          const glyph = range ? t.readUInt16BE(at + range + (c - start) * 2) : c;
          if (glyph && (glyph + delta) & 0xffff) out.add(c);
        }
      }
    }
  }
  return out;
}

const walk = (dir: string): string[] => readdirSync(join(root, dir)).flatMap(n => statSync(join(root, dir, n)).isDirectory() ? walk(join(dir, n)) : [join(dir, n)]);

/** String and character literals of a Rust file, without comments and test modules. */
function literals(source: string): string[] {
  const code = source.replace(/#\[cfg\(test\)\]\s*mod \w+ \{[\s\S]*$/, '').replace(/^\s*\/\/.*$/gm, '');
  return [...code.matchAll(/"((?:[^"\\]|\\.)*)"/g)].map(m => m[1].replace(/\\u\{([0-9a-fA-F]+)\}/g, (_, h) => String.fromCodePoint(parseInt(h, 16))));
}

test('our fonts have every character of the interface and the packs', () => {
  const fonts = 'crates/oculum/assets/fonts';
  const have = new Set(readdirSync(join(root, fonts)).filter(f => f.endsWith('.woff2')).flatMap(f => [...characters(join(root, fonts, f))]));
  expect(have.has('A'.codePointAt(0)!)).toBe(true);
  const missing = new Map<string, string>();
  const look = (file: string, text: string) => {
    for (const c of text) if (c.codePointAt(0)! > 126 && !SYSTEM.includes(c) && !have.has(c.codePointAt(0)!) && !missing.has(c)) missing.set(c, `${file}: ${text.slice(0, 60)}`);
  };
  for (const file of walk('apps/web/packs').filter(f => f.endsWith('.json'))) {
    const visit = (v: unknown) => { if (typeof v === 'string') look(file, v); else if (v && typeof v === 'object') Object.values(v).forEach(visit); };
    visit(JSON.parse(readFileSync(join(root, file), 'utf8')));
  }
  for (const dir of ['crates/oculum/src', 'crates/oculum-core/src', 'crates/oculum-vision/src', 'crates/oculum-optics/src']) {
    for (const file of walk(dir).filter(f => f.endsWith('.rs') && !/test/.test(f))) for (const s of literals(readFileSync(join(root, file), 'utf8'))) look(file, s);
  }
  look('reader.md', readFileSync(join(root, 'crates/oculum/assets/content/reader.md'), 'utf8'));
  expect([...missing].map(([c, where]) => `${c} U+${c.codePointAt(0)!.toString(16)} ${where}`)).toEqual([]);
});
