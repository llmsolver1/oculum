#!/usr/bin/env bun
// Builds the static site.
//   bun scripts/build.ts dev|release [--out DIR] [--features LIST] [--names] [--profile NAME]
//
// Worktrees that share one target folder overwrite each other's crates. Give each its own
// --profile name for dev builds, which is also the name of its subfolder.
//
//   <out>/index.html, sw.js, version.json
//   <out>/b/<build>/   program files; the folder name changes with every build
//   <out>/anatomy, packs   data, asked for as <path>?v=<sha-256>
//
// A tab therefore never mixes two builds: a program file of an old build is found or missing,
// and data that does not match its hash is refused (apps/web/loader.js, apps/web/sw.js).
import { $ } from 'bun';
import { createHash } from 'node:crypto';
import { cp, mkdir, readdir, rename, rm, stat } from 'node:fs/promises';
import { dirname, join, relative } from 'node:path';
import { parseArgs } from 'node:util';
import { brotliCompressSync, constants, gzipSync } from 'node:zlib';
import { dataFiles, namedFiles } from './files.ts';
import { LIMITS } from './limits.ts';

const { values: opt, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    out: { type: 'string', default: 'apps/web/dist' }, features: { type: 'string' }, profile: { type: 'string', default: 'web-dev' },
    names: { type: 'boolean', default: false }, help: { type: 'boolean', default: false },
  },
});
const mode = positionals[0] ?? 'dev';
if (opt.help || !['dev', 'release'].includes(mode) || positionals.length > 1) {
  console.log('usage: bun scripts/build.ts dev|release [--out DIR] [--features LIST] [--names]');
  process.exit(opt.help ? 0 : 2);
}
const release = mode === 'release';
const root = join(import.meta.dir, '..');
process.chdir(root);
const out = opt.out!;
const web = 'apps/web';
const next = join(out, '.next');
const started = performance.now();
const say = (text: string) => console.log(`${((performance.now() - started) / 1000).toFixed(0).padStart(4)} s  ${text}`);

type Package = { name: string; dependencies: { name: string; path?: string; kind: string | null }[] };
const meta: { packages: Package[]; target_directory: string } = await $`cargo metadata --format-version 1 --no-deps`.json();
const target = meta.target_directory, small = process.env.OCULUM_SMALL_TARGET || null;

/** Runs cargo and copies the file it made. Where several worktrees share one target folder,
 * OCULUM_BUILD_LOCK names a lock file: it is held for this and nothing else, so no other worktree
 * replaces the file in between, and nobody waits for the long steps that follow. The small crates
 * of the preview go to OCULUM_SMALL_TARGET, if that is set, and need no lock. */
async function cargo(args: string[], env: Record<string, string | undefined>, from: string, to: string) {
  const lock = env.CARGO_TARGET_DIR === small ? undefined : process.env.OCULUM_BUILD_LOCK;
  // Cargo goes by file dates, so newer dates keep it from taking a crate of another worktree.
  const touch = lock ? 'find crates apps/web/src -name "*.rs" -exec touch {} +; ' : '';
  const run = ['bash', '-c', `${touch}from=$1 to=$2; shift 2; cargo "$@" && cp "$from" "$to"`, 'cargo', from, to, ...args];
  await $`${lock ? ['flock', lock, ...run] : run}`.env(env);
}

/** The workspace crates the web app is made of, without the app itself. */
function members(): string[] {
  const all = new Map(meta.packages.map(p => [p.name, p]));
  const seen = new Set<string>(), todo = ['oculum-web'];
  for (let name = todo.pop(); name; name = todo.pop()) {
    for (const d of all.get(name)!.dependencies) {
      if (d.path && d.kind === null && all.has(d.name) && !seen.has(d.name)) { seen.add(d.name); todo.push(d.name); }
    }
  }
  return [...seen].sort();
}

async function program(stage: string) {
  const home = process.env.HOME ?? '';
  const env: Record<string, string | undefined> = { ...process.env };
  const args = ['build', '--locked', '-p', 'oculum-web', '--lib', '--target', 'wasm32-unknown-unknown'];
  if (opt.features) args.push('--features', opt.features);
  if (release) {
    args.push('--release');
    // Size first: the wasm is most of the first download.
    Object.assign(env, {
      CARGO_PROFILE_RELEASE_OPT_LEVEL: 'z', CARGO_PROFILE_RELEASE_LTO: 'fat', CARGO_PROFILE_RELEASE_CODEGEN_UNITS: '1',
      CARGO_PROFILE_RELEASE_PANIC: 'abort', CARGO_PROFILE_RELEASE_DEBUG: '0', CARGO_PROFILE_RELEASE_STRIP: 'debuginfo',
      // Panic messages carry source paths; keep the builder's home folder out of a public file.
      RUSTFLAGS: `-C target-feature=+simd128 -C link-arg=-zstack-size=2097152 --remap-path-prefix=${home}=/home --remap-path-prefix=${process.env.CARGO_HOME ?? `${home}/.cargo`}=/cargo`,
    });
  } else {
    // Dependencies at opt-level 1: an edit rebuilds only the app, and the rest stays usable.
    const profile = `profile.${opt.profile}`;
    args.push('--profile', opt.profile!, '--config', `${profile}.inherits="dev"`, '--config', `${profile}.debug=0`,
      '--config', `${profile}.package."*".opt-level=1`);
    for (const name of members()) if (name !== 'oculum-soft') args.push('--config', `${profile}.package."${name}".opt-level=1`);
  }
  // This crate draws pictures pixel by pixel. For size it would be several times slower.
  args.push('--config', `profile.${release ? 'release' : opt.profile}.package."oculum-soft".opt-level=3`);
  const wasm = join(next, 'app.wasm');
  await cargo(args, env, join(target, 'wasm32-unknown-unknown', release ? 'release' : opt.profile!, 'oculum_web.wasm'), wasm);
  say('compiled');
  const lock = Bun.TOML.parse(await Bun.file('Cargo.lock').text()) as { package: { name: string; version: string }[] };
  const version = lock.package.find(p => p.name === 'wasm-bindgen')!.version;
  const found = (await $`wasm-bindgen --version`.nothrow().text()).trim();
  if (found !== `wasm-bindgen ${version}`) {
    throw new Error(`Install the matching tool: cargo install wasm-bindgen-cli --version ${version} --locked`);
  }
  const strip = release && !opt.names ? ['--remove-name-section'] : [];
  await $`wasm-bindgen --target web --no-typescript --out-dir ${stage} --out-name app ${strip} ${wasm}`;
  if (release) {
    const features = ['bulk-memory', 'nontrapping-float-to-int', 'sign-ext', 'reference-types', 'simd', 'multivalue'].map(f => `--enable-${f}`);
    const file = join(stage, 'app_bg.wasm');
    await $`wasm-opt -Oz ${opt.names ? ['-g'] : []} ${features} ${file} -o ${file}.opt`;
    await rename(`${file}.opt`, file);
    say('optimised');
    // GitHub Pages serves gzip only. Browsers that can unpack Brotli themselves load this copy.
    const raw = await Bun.file(file).bytes();
    await Bun.write(`${file}.br`, brotliCompressSync(raw, { params: {
      [constants.BROTLI_PARAM_QUALITY]: 11, [constants.BROTLI_PARAM_LGWIN]: 24, [constants.BROTLI_PARAM_SIZE_HINT]: raw.length,
    } }));
    say('compressed');
  }
}

/** The preview renderer, the compact home survey and the poster. */
async function first(stage: string, data: string) {
  const folder = small ?? target, env = { ...process.env, CARGO_TARGET_DIR: folder };
  await cargo(['build', '--locked', '--profile', 'first', '-p', 'oculum-first', '--lib', '--target', 'wasm32-unknown-unknown'], env,
    join(folder, 'wasm32-unknown-unknown/first/oculum_first.wasm'), join(stage, 'first.wasm'));
  await cargo(['build', '--locked', '--profile', 'first', '-p', 'oculum-unpack', '--lib', '--target', 'wasm32-unknown-unknown'], env,
    join(folder, 'wasm32-unknown-unknown/first/oculum_unpack.wasm'), join(stage, 'unpack.wasm'));
  const prepare = join(next, 'prepare-first');
  await cargo(['build', '--locked', '--release', '-p', 'oculum-first', '--bin', 'prepare-first'], env, join(folder, 'release/prepare-first'), prepare);
  await mkdir(join(data, 'anatomy'), { recursive: true });
  const place = await $`${prepare} ${web}/anatomy/survey-home.mesh ${join(data, 'anatomy')}`.text();
  await rename(join(data, 'anatomy/poster.jpg'), join(stage, 'poster.jpg'));
  return place.trim().split(' ').map(Number);
}

const sha = (bytes: Uint8Array | string) => createHash('sha256').update(bytes).digest('base64');
async function walk(folder: string): Promise<string[]> {
  return (await readdir(folder, { recursive: true, withFileTypes: true })).filter(e => e.isFile())
    .map(e => relative(folder, join(e.parentPath, e.name)).replaceAll('\\', '/')).sort();
}

/** Shrinks each script by itself. Imports stay as they are. */
async function minify(folder: string) {
  for (const name of (await walk(folder)).filter(n => n.endsWith('.js'))) {
    const file = join(folder, name);
    const made = await Bun.build({ entrypoints: [file], minify: true, target: 'browser', external: ['*'], format: 'esm' });
    if (!made.success || made.outputs.length !== 1) throw new Error(`${name}: ${made.logs.join('\n')}`);
    await Bun.write(file, await made.outputs[0].text());
  }
}

/** Program modules the page needs at once, so the browser does not discover them one by one. */
async function modules(stage: string): Promise<string[]> {
  const seen = new Set<string>(), todo = ['app.js'];
  for (let file = todo.pop(); file; file = todo.pop()) {
    if (seen.has(file)) continue;
    seen.add(file);
    const text = await Bun.file(join(stage, file)).text();
    for (const [, path] of text.matchAll(/(?:from|import)\s*['"](\.[^'"]+)['"]/g)) todo.push(join(dirname(file), path));
  }
  return [...seen];
}

await rm(next, { recursive: true, force: true });
const stage = join(next, 'b'), data = join(next, 'data');
const paths = await dataFiles(web);
const absent = (await namedFiles(web)).filter(p => !paths.includes(p));
if (absent.length) throw new Error(`Named by a pack but not there: ${absent.join(', ')}`);
await mkdir(stage, { recursive: true });
await program(stage);
for (const file of ['first.js', 'render.js', 'vision.js', 'warm.js', 'program.js', 'loader.js']) await cp(join(web, file), join(stage, file));
if (release) await minify(stage);
const place = await first(stage, data);

// The list of files with their hashes. It decides the name of the build.
const files: Record<string, [string, number]> = {};
for (const name of await walk(stage)) {
  const bytes = await Bun.file(join(stage, name)).bytes();
  files[name] = [sha(bytes), bytes.length];
}
const source = async (path: string) => {
  const made = join(data, path);
  return await Bun.file(made).exists() ? made : join(web, path);
};
for (const path of paths) {
  const bytes = await Bun.file(await source(path)).bytes();
  files[path] = [sha(bytes), bytes.length];
}
const page = await Bun.file(join(web, 'index.html')).text();
const worker = await Bun.file(join(web, 'sw.js')).text();
const build = createHash('sha256').update(JSON.stringify([files, page, worker, place])).digest('hex').slice(0, 16);
const [left, top, width, height] = place;
// The systems, for the menu that works before the app is here.
const atlas = await Bun.file(join(web, 'packs/atlas/pack.json')).json(), words = await Bun.file(join(web, 'packs/atlas/text/en.json')).json();
const safe = (s: string) => s.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('"', '&quot;');
const systems = (atlas.atlas_systems as { key: string; title: string; color: string }[])
  .map(s => `<button data-wish="system:${safe(s.key)}"><i style="color:${safe(s.color)}"></i>${safe(s.title.startsWith('@') ? words[s.title.slice(1)] : s.title)}</button>`).join('');
const html = page
  .replaceAll('__SYSTEMS__', systems)
  .replaceAll('__BUILD_ID__', build)
  .replaceAll('__MODULES__', (await modules(stage)).join(' '))
  .replaceAll('__SURVEY__', `anatomy/survey-home.mesh?v=${encodeURIComponent(files['anatomy/survey-home.mesh'][0])}`)
  .replaceAll('__POSTER_LEFT__', String(left)).replaceAll('__POSTER_TOP__', String(top))
  .replaceAll('__POSTER_WIDTH__', String(width)).replaceAll('__POSTER_HEIGHT__', String(height))
  .replaceAll('__SURVEY_BYTES__', String(files['anatomy/survey-home.mesh'][1]))
  .replaceAll('__WASM_BYTES__', String(files['app_bg.wasm'][1]))
  .replaceAll('__WASM_BR_BYTES__', String(files['app_bg.wasm.br']?.[1] ?? 0));
if (/__[A-Z_]+__/.test(html)) throw new Error(`Unfilled mark in index.html: ${/__[A-Z_]+__/.exec(html)![0]}`);
files['index.html'] = [sha(html), Buffer.byteLength(html)];
await Bun.write(join(stage, 'files.json'), JSON.stringify({ build, files }));

// Publish: new program folder and data first, then the page that names them, then clean up.
const home = join(out, 'b', build);
await rm(home, { recursive: true, force: true });
await mkdir(join(out, 'b'), { recursive: true });
await rename(stage, home);
for (const path of paths) {
  const from = await source(path), to = join(out, path);
  const [a, b] = await Promise.all([stat(from), stat(to).catch(() => null)]);
  if (b && a.size === b.size && b.mtimeMs >= a.mtimeMs) continue;
  await mkdir(dirname(to), { recursive: true });
  await cp(from, to);
}
await Bun.write(join(out, 'sw.js'), worker.replaceAll('__BUILD_ID__', build));
await Bun.write(join(out, 'index.html'), html);
await Bun.write(join(out, 'version.json'), JSON.stringify({ build }) + '\n');
await rm(next, { recursive: true, force: true });
const keep = new Set(['index.html', 'sw.js', 'version.json', ...paths, ...(await walk(home)).map(p => `b/${build}/${p}`)]);
for (const path of await walk(out)) if (!keep.has(path)) await rm(join(out, path));

// Sizes as sent. The first view needs these files and nothing else.
const sent = async (path: string) => {
  const bytes = await Bun.file(path).bytes();
  return /\.(js|json|html|wasm)$/.test(path) ? gzipSync(bytes, { level: 6 }).length : bytes.length;
};
const wasm = join(home, release ? 'app_bg.wasm.br' : 'app_bg.wasm');
const sizes: Record<string, number> = {
  'poster view': await sent(join(out, 'index.html')) + await sent(join(home, 'poster.jpg')),
  'preview': await sent(join(home, 'first.js')) + await sent(join(home, 'first.wasm')) + await sent(join(out, 'anatomy/survey-home.mesh')),
  'program': await sent(wasm) + await sent(join(home, 'unpack.wasm')),
  'program, gzip': await sent(join(home, 'app_bg.wasm')),
  'program scripts': (await Promise.all((await modules(home)).map(m => sent(join(home, m))))).reduce((a, b) => a + b, 0) + await sent(join(home, 'files.json')),
};
let over = false;
for (const [name, bytes] of Object.entries(sizes)) {
  const limit = LIMITS[name];
  if (release && !(bytes <= limit)) over = true;
  console.log(`${name.padEnd(16)} ${bytes.toLocaleString('en').padStart(12)} bytes${release ? `  limit ${limit?.toLocaleString('en')}${bytes <= limit ? '' : '  TOO LARGE'}` : ''}`);
}
say(`${mode} build ${build} in ${out}: ${Object.keys(files).length} files`);
if (over) { console.error('A download is larger than its limit in scripts/limits.ts.'); process.exit(1); }
