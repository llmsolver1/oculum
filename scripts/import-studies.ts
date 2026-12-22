#!/usr/bin/env bun
// Rebuilds the MRI volumes, the knee exam and the teaching films from their publishers' files.
//   bun scripts/import-studies.ts exams|scans|films [--from FOLDER] [--write]
// Without --write it only compares with the files in apps/web/anatomy. Every source is checked by
// SHA-256 first. Sources and licences: the README.md beside each result. --from uses files that
// were downloaded before; a download is kept in memory only.
import { createHash } from 'node:crypto';
import { readdir } from 'node:fs/promises';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { gunzipSync, inflateRawSync } from 'node:zlib';
import { launch } from './browser.ts';

const { values: opt, positionals: [what] } = parseArgs({ allowPositionals: true, options: { from: { type: 'string' }, write: { type: 'boolean', default: false } } });
const OUT = join(import.meta.dir, '../apps/web/anatomy');
const hash = (bytes: Uint8Array) => createHash('sha256').update(bytes).digest('hex');
type Three = [number, number, number];

async function local(digest: string): Promise<Uint8Array | null> {
  for (const name of opt.from ? await readdir(opt.from) : []) {
    const bytes = await Bun.file(join(opt.from!, name)).bytes();
    if (hash(bytes) === digest) return bytes;
  }
  return null;
}
async function source(url: string, digest: string, length?: number): Promise<Uint8Array> {
  const have = await local(digest);
  if (have) return have;
  const headers: Record<string, string> = { 'User-Agent': 'image-import/1.0' };
  if (length) headers.Range = `bytes=0-${length - 1}`;
  let response = await fetch(url, { headers });
  // Wait as long as a busy server asks for.
  for (let tries = 0; response.status === 429 && tries < 3; tries++) {
    const pause = Math.min(180, Number(response.headers.get('retry-after')) || 60);
    console.log(`${new URL(url).host} asks for a pause of ${pause} s`);
    await Bun.sleep(pause * 1000);
    response = await fetch(url, { headers });
  }
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
  const bytes = (await response.bytes()).subarray(0, length);
  if (hash(bytes) !== digest) throw new Error(`${url}: the source has changed. Review its pixels, licence and landmarks first`);
  return bytes;
}

/** Compares with the shipped file, or writes the new one. */
async function put(path: string, bytes: Uint8Array) {
  const file = Bun.file(join(OUT, path));
  const old = await file.exists() ? await file.bytes() : new Uint8Array();
  let differ = 0, most = 0;
  for (let i = 0; i < Math.min(old.length, bytes.length); i++) {
    const d = Math.abs(old[i] - bytes[i]);
    if (d) { differ++; most = Math.max(most, d); }
  }
  const size = old.length === bytes.length ? '' : `, size ${bytes.length} instead of ${old.length}`;
  console.log(`${path}: ${differ ? `${(100 * differ / bytes.length).toFixed(3)} % of values differ, by at most ${most}` : 'same values'}${size}`);
  if (opt.write) await Bun.write(file, bytes);
}

const round = (v: number) => { const f = Math.floor(v), d = v - f; return d > 0.5 || (d === 0.5 && f % 2 !== 0) ? f + 1 : f; }; // half to even
// The first import computed in 32-bit floats, so this does too.
const f = Math.fround;
const byte = (v: number) => Math.max(0, Math.min(255, round(v)));

// ---- NIfTI-1 volumes
type Volume = { size: Three; axes: [number, number][]; data: Float32Array };
function nifti(bytes: Uint8Array): Volume {
  const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (v.getInt32(0, true) !== 348) throw new Error('not a little-endian NIfTI-1 file');
  const size = [1, 2, 3].map(i => v.getInt16(40 + i * 2, true)) as Three;
  const kind = v.getInt16(70, true), at = v.getFloat32(108, true), slope = v.getFloat32(112, true) || 1, shift = v.getFloat32(116, true);
  const read: Record<number, [number, (o: number) => number]> = {
    2: [1, o => v.getUint8(o)], 4: [2, o => v.getInt16(o, true)], 8: [4, o => v.getInt32(o, true)],
    16: [4, o => v.getFloat32(o, true)], 64: [8, o => v.getFloat64(o, true)], 256: [1, o => v.getInt8(o)], 512: [2, o => v.getUint16(o, true)],
  };
  const [step, get] = read[kind] ?? (() => { throw new Error(`NIfTI data type ${kind}`); })();
  const n = size[0] * size[1] * size[2], data = new Float32Array(n);
  for (let i = 0; i < n; i++) data[i] = get(at + i * step) * slope + (Number.isFinite(shift) ? shift : 0);
  // Direction of each voxel axis: which world axis (R, A, S) it follows, and its sign.
  let m: number[][];
  if (v.getInt16(254, true) > 0) m = [280, 296, 312].map(o => [0, 1, 2].map(i => v.getFloat32(o + i * 4, true)));
  else {
    const [b, c, d] = [256, 260, 264].map(o => v.getFloat32(o, true)), a = Math.sqrt(Math.max(0, 1 - b * b - c * c - d * d));
    const q = v.getFloat32(76, true) < 0 ? -1 : 1, p = [1, 2, 3].map(i => v.getFloat32(76 + i * 4, true));
    m = [[a * a + b * b - c * c - d * d, 2 * (b * c - a * d), 2 * (b * d + a * c)], [2 * (b * c + a * d), a * a + c * c - b * b - d * d, 2 * (c * d - a * b)],
      [2 * (b * d - a * c), 2 * (c * d + a * b), a * a + d * d - b * b - c * c]].map(r => [r[0] * p[0], r[1] * p[1], r[2] * p[2] * q]);
  }
  const axes = [0, 1, 2].map(i => {
    const column = m.map(r => r[i]), world = [0, 1, 2].reduce((x, y) => Math.abs(column[y]) > Math.abs(column[x]) ? y : x);
    return [world, Math.sign(column[world])] as [number, number];
  });
  return { size, axes, data };
}
const letters = (v: Volume) => v.axes.map(([w, s]) => (s > 0 ? 'RAS' : 'LPI')[w]).join('');

/** Reorder so that x runs from right to left, y from front to back and z from top to bottom. */
function screen(v: Volume): { size: Three; data: Float32Array } {
  const from = [0, 1, 2].map(world => v.axes.findIndex(([w]) => w === world));
  const size = from.map(i => v.size[i]) as Three, step = [1, v.size[0], v.size[0] * v.size[1]];
  const data = new Float32Array(v.data.length);
  let o = 0;
  for (let z = 0; z < size[2]; z++) for (let y = 0; y < size[1]; y++) for (let x = 0; x < size[0]; x++) {
    let i = 0;
    [x, y, z].forEach((n, w) => { const a = from[w]; i += (v.axes[a][1] > 0 ? size[w] - 1 - n : n) * step[a]; });
    data[o++] = v.data[i];
  }
  return { size, data };
}

async function exams() {
  const root = 'http://archive.simtk.org/oks/MRI_JointMech/mri/mri-oks003/';
  const stacks: [string, string, number, string][] = [
    ['axial', 'LPS', 22, '2f2fb3c60ebeb99923a6673cb365daa1435406473f9f7c689a23515f59fae01a'],
    ['coronal', 'LIP', 25, '17d650a195d7a6ab3d4c520e2adde73f17db51fef19ca5bcb48189b7f225596a'],
    ['sagittal', 'PIR', 25, '1dc5177b42f465755be9596bc1a0e2fcd21ba1ad6fe1c03c5d3a593d5b55a88b'],
  ];
  let names: string[] | null = null;
  for (const [name, axes, mid, digest] of stacks) {
    let bytes = await local(digest);
    if (!bytes) {
      names ??= [...(await (await fetch(root)).text()).matchAll(/href="([0-9.]+\.nii)"/g)].map(m => m[1]).sort().slice(-3);
      for (const file of names) { const b = await (await fetch(root + file)).bytes(); if (hash(b) === digest) { bytes = b; break; } }
    }
    if (!bytes) throw new Error(`${name}: source missing or changed`);
    const v = nifti(bytes);
    if (letters(v) !== axes) throw new Error(`${name}: axes ${letters(v)}`);
    const [w, h] = v.size;
    // 35 slices around the middle, first the upper or the right one. The third axis is the slice.
    const out = new Uint8Array(480 * 480 * 35);
    for (let s = 0; s < 35; s++) {
      const slice = mid + (name === 'coronal' ? 1 : -1) * (s - 17);
      // Rows of 512 values, 16 cut at each end; columns of 432, padded with 24 at each side.
      const long = name === 'axial' ? w : h, short = name === 'axial' ? h : w;
      if (long !== 512 || short !== 432) throw new Error(`${name}: ${w} x ${h}`);
      for (let a = 0; a < 480; a++) for (let b = 0; b < 432; b++) {
        const [x, y] = name === 'axial' ? [a + 16, b] : [b, a + 16];
        const value = byte(f(f(v.data[x + w * (y + h * slice)] - 140) * f(0.065)));
        const [row, column] = name === 'axial' ? [b + 24, a] : [a, b + 24];
        out[(s * 480 + row) * 480 + column] = value;
      }
    }
    await put(`exams/${name}.bin`, out);
  }
}

// ---- resampling as scipy does it: gaussian_filter, then zoom(order=1, grid_mode=True, mode="nearest")
function alongAxis(data: Float32Array, size: Three, axis: number, length: number, make: (line: Float32Array, out: Float32Array) => void) {
  const to = [...size] as Three; to[axis] = length;
  const out = new Float32Array(to[0] * to[1] * to[2]);
  const step = (s: Three) => [1, s[0], s[0] * s[1]][axis];
  const line = new Float32Array(size[axis]), made = new Float32Array(length);
  const [u, w] = [0, 1, 2].filter(a => a !== axis);
  const at = (s: Three, i: number, j: number) => { const p = [0, 0, 0]; p[u] = i; p[w] = j; return p[0] + s[0] * (p[1] + s[1] * p[2]); };
  for (let j = 0; j < size[w]; j++) for (let i = 0; i < size[u]; i++) {
    const a = at(size, i, j), b = at(to, i, j);
    for (let k = 0; k < line.length; k++) line[k] = data[a + k * step(size)];
    make(line, made);
    for (let k = 0; k < length; k++) out[b + k * step(to)] = made[k];
  }
  return { data: out, size: to };
}
function resample(input: { size: Three; data: Float32Array }, size: Three): Float32Array {
  let v = input;
  for (const axis of [0, 1, 2]) {
    const sigma = (v.size[axis] / size[axis] - 1) / 2;
    if (sigma <= 1e-15) continue;
    const radius = Math.floor(4 * sigma + 0.5), k = Array.from({ length: 2 * radius + 1 }, (_, i) => Math.exp(-0.5 * ((i - radius) / sigma) ** 2));
    const sum = k.reduce((a, b) => a + b, 0), n = v.size[axis];
    const mirror = (i: number) => { const p = ((i % (2 * n)) + 2 * n) % (2 * n); return p < n ? p : 2 * n - 1 - p; };
    v = alongAxis(v.data, v.size, axis, n, (line, out) => { for (let i = 0; i < n; i++) { let s = 0; for (let j = -radius; j <= radius; j++) s += line[mirror(i + j)] * k[j + radius]; out[i] = s / sum; } });
  }
  for (const axis of [0, 1, 2]) {
    const n = v.size[axis], m = size[axis];
    if (n === m) continue;
    v = alongAxis(v.data, v.size, axis, m, (line, out) => {
      for (let i = 0; i < m; i++) { const c = Math.max(0, Math.min(n - 1, (i + 0.5) * n / m - 0.5)), f = Math.floor(c), t = c - f; out[i] = line[f] * (1 - t) + line[Math.min(n - 1, f + 1)] * t; }
    });
  }
  return v.data;
}

async function scans() {
  const oasis = 'https://templateflow.s3.amazonaws.com/tpl-OASIS30ANTs/tpl-OASIS30ANTs_res-1_desc-';
  const brain = screen(nifti(gunzipSync(await source(`${oasis}brain_T1w.nii.gz`, '3c3375b4ecc0cd89bf4336a1bc2a1b08e062f77be159f0c41565a6134a7e0184'))));
  // Store only the occupied span of each row: start, length, values.
  const packed: number[] = [];
  for (let z = 59; z < 188; z++) for (let y = 65; y < 235; y++) {
    const row = Array.from({ length: 133 }, (_, x) => byte(f(brain.data[44 + x + brain.size[0] * (y + brain.size[1] * z)] * 28)));
    const first = row.findIndex(Boolean), last = row.findLastIndex(Boolean) + 1;
    packed.push(Math.max(0, first), last - Math.max(0, first), ...row.slice(Math.max(0, first), last));
  }
  await put('scans/brain.bin', new Uint8Array(packed));
  // The first two studies stand at the start of a 15 GB archive.
  const zip = await source('https://zenodo.org/records/22688334/files/TotalsegmentatorMRI_dataset_v300.zip', '8c58267266efd5c90e38998fdb92a7380c24fec0b575e4bb24896f3b2eb4ea99', 19831727);
  const view = new DataView(zip.buffer, zip.byteOffset, zip.byteLength), images = new Map<string, Uint8Array>();
  for (let at = 0; at + 30 < zip.length && view.getUint32(at, true) === 0x04034b50;) {
    const [method, size, name, extra] = [view.getUint16(at + 8, true), view.getUint32(at + 18, true), view.getUint16(at + 26, true), view.getUint16(at + 28, true)];
    const path = new TextDecoder().decode(zip.subarray(at + 30, at + 30 + name)), body = zip.subarray(at + 30 + name + extra, at + 30 + name + extra + size);
    if (path.endsWith('/mri.nii.gz')) images.set(path.split('/').at(-2)!, gunzipSync(method === 8 ? inflateRawSync(body) : body));
    at += 30 + name + extra + size;
  }
  for (const [study, name, size, ceiling] of [['s0617', 'abdomen', [192, 144, 41], 1454], ['s0299', 'hip', [160, 160, 54], 1794]] as [string, string, Three, number][]) {
    await put(`scans/${name}.bin`, Uint8Array.from(resample(screen(nifti(images.get(study)!)), size), v => byte(f(f(v * 255) / ceiling))));
  }
}

// ---- films. Chrome decodes the picture; grey values and Lanczos scaling follow Pillow.
type Box = [number, number, number, number];
function lanczos(data: Uint8Array, w: number, h: number, to: number, across: boolean): Uint8Array {
  const from = across ? w : h, lines = across ? h : w, scale = from / to, wide = Math.max(1, scale), support = 3 * wide;
  const sinc = (x: number) => x === 0 ? 1 : Math.sin(Math.PI * x) / (Math.PI * x);
  const out = new Uint8Array(to * lines);
  for (let i = 0; i < to; i++) {
    const centre = (i + 0.5) * scale, lo = Math.max(0, Math.trunc(centre - support + 0.5)), hi = Math.min(from, Math.trunc(centre + support + 0.5));
    let k = Array.from({ length: hi - lo }, (_, j) => { const x = (lo + j - centre + 0.5) / wide; return Math.abs(x) < 3 ? sinc(x) * sinc(x / 3) : 0; });
    const sum = k.reduce((a, b) => a + b, 0);
    k = k.map(v => Math.trunc(v / sum * 4194304 + (v < 0 ? -0.5 : 0.5)));
    for (let l = 0; l < lines; l++) {
      let s = 2097152;
      for (let j = 0; j < k.length; j++) s += k[j] * data[across ? l * w + lo + j : (lo + j) * w + l];
      out[across ? l * to + i : i * w + l] = Math.max(0, Math.min(255, Math.floor(s / 4194304)));
    }
  }
  return out;
}
async function films() {
  const cervical: [string, string] = ['d/da/Cervical_XRayFlexionExtension.jpg', '2e06bd4b4a290b85e51bafa578281912cd4b8da62d530c8a020835c5ab932732'];
  const list: { name: string; path: string; digest: string; mask?: Box; crop?: Box; height?: number }[] = [
    { name: 'chest', path: 'c/c8/Chest_Xray_PA_3-8-2010.png', digest: 'a43431b089a6dfab031c10eceef6c821e4f326913bf9015f73f4a1f0446d2be1', mask: [1986, 0, 2128, 239], height: 876 },
    { name: 'chest-lat', path: '8/8f/Normal_lateral_chest_radiograph_%28X-ray%29.jpg', digest: 'd22911286846412a02aa484ffb8140e46cd3f5a2aab4687b63645075fa4e793b' },
    // Two exposures on one film, without the face, the teeth and the labels.
    { name: 'flexion', path: cervical[0], digest: cervical[1], crop: [490, 430, 1370, 1450] },
    { name: 'extension', path: cervical[0], digest: cervical[1], crop: [1750, 430, 2630, 1450] },
    { name: 'lumbar', path: '3/34/Lateral_lumbar_x_ray.jpg', digest: '6e5558ae3d327472b5fa827bb7c602b7baeaf91aeb611a8bd70ecf158566bd65', crop: [280, 100, 1770, 1770] },
    { name: 'elbow-ap', path: '3/36/X-ray_of_normal_elbow_by_anteroposterior_projection.jpg', digest: '89cd1ca067ecfc2bf52f7b015b563043938b7801194df6cb993279ffae9dee38', mask: [650, 930, 820, 1050], crop: [0, 0, 849, 1080] },
    { name: 'elbow-lat', path: 'f/f5/X-ray_of_normal_elbow_by_lateral_projection.jpg', digest: '00f9e12ee716e59c709bd6beaf1a91ba52c6ea315394256979b65e40e7b35b63' },
    { name: 'hand', path: 'e/e2/X-ray_of_normal_hand_by_dorsoplantar_projection.jpg', digest: 'fc625315086c915ab0170a6bcb1fc93ffc58ab1cd2bdf331ec2710ee03192b35', mask: [0, 0, 180, 190] },
    { name: 'hand-obl', path: '8/8e/X-ray_of_normal_hand_by_oblique_projection.jpg', digest: 'c9f8c5a86b6567bc87345bca089708ed667429e857d3e03d39d1d663ec1135a5' },
    { name: 'knee-ap', path: '3/35/X-ray_of_a_normal_knee_by_anteroposterior_projection.jpg', digest: '12c6ea7926ce2b064208dfbb3dfa0b32212e3b966eb63b6166f5b4a210106400', mask: [0, 805, 120, 970] },
    { name: 'knee-lat', path: '0/09/X-ray_of_a_normal_knee_by_lateral_projection.jpg', digest: '47d94c6770b3dfe1eef7553e8723e829dfb1b4d7e92b425c366f064d2936d64f', mask: [110, 1130, 260, 1280] },
  ];
  const files = new Map<string, Uint8Array>();
  for (const { path, digest } of list) {
    if (files.has(path)) continue;
    if (opt.from) {
      const have = await local(digest);
      if (have) files.set(path, have); else console.log(`not in ${opt.from}: ${path}`);
      continue;
    }
    if (files.size) await Bun.sleep(3000);
    files.set(path, await source(`https://upload.wikimedia.org/wikipedia/commons/${path}`, digest));
  }
  const browser = await launch(false), page = await browser.newPage();
  for (const film of list) {
    const bytes = files.get(film.path);
    if (!bytes) continue;
    const { w, h, grey } = await page.evaluate(async (data: string) => {
      const image = await createImageBitmap(await (await fetch(data)).blob(), { colorSpaceConversion: 'none' });
      const g = new OffscreenCanvas(image.width, image.height).getContext('2d')!;
      g.drawImage(image, 0, 0);
      const p = g.getImageData(0, 0, image.width, image.height).data, out = new Uint8Array(image.width * image.height);
      for (let i = 0; i < out.length; i++) out[i] = (p[i * 4] * 19595 + p[i * 4 + 1] * 38470 + p[i * 4 + 2] * 7471 + 32768) >> 16;
      let text = '';
      for (let i = 0; i < out.length; i += 32768) text += String.fromCharCode(...out.subarray(i, i + 32768));
      return { w: image.width, h: image.height, grey: btoa(text) };
    }, `data:image/*;base64,${Buffer.from(bytes).toString('base64')}`);
    const data = new Uint8Array(Buffer.from(grey, 'base64'));
    if (film.mask) { const [l, t, r, b] = film.mask; for (let y = t; y < Math.min(b, h); y++) data.fill(0, y * w + l, y * w + Math.min(r, w)); }
    const [l, t, r, b] = film.crop ?? [0, 0, w, h], cw = r - l, ch = b - t;
    const cut = new Uint8Array(cw * ch);
    for (let y = 0; y < ch; y++) cut.set(data.subarray((y + t) * w + l, (y + t) * w + r), y * cw);
    const th = Math.min(film.height ?? 1200, ch), tw = round(cw * th / ch);
    await put(`radiograph/${film.name}.gray`, lanczos(lanczos(cut, cw, ch, tw, true), tw, ch, th, false));
  }
  await browser.close();
}

const jobs: Record<string, () => Promise<void>> = { exams, scans, films };
if (!jobs[what]) { console.error('usage: bun scripts/import-studies.ts exams|scans|films [--from FOLDER] [--write]'); process.exit(2); }
await jobs[what]();
process.exit(0);
