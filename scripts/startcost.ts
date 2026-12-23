#!/usr/bin/env bun
// What the start costs on the window thread, in CPU time: a busy machine does not change it.
//   bun scripts/startcost.ts DIR [--screen phone,desktop] [--gpu none|soft] [--limit MS] [--names]
//        [--net 4g] [--json FILE]
// --limit  fail when one task needs more CPU time than this
// --names  which functions the long tasks ran. Needs a build with names (dev, or release --names)
import { parseArgs } from 'node:util';
import { launch } from './browser.ts';
import { type NETS, prepare, serve } from './pages.ts';

const { values: opt, positionals: [dir] } = parseArgs({ allowPositionals: true, options: {
  screen: { type: 'string', default: 'phone,desktop' }, gpu: { type: 'string', default: 'none' }, limit: { type: 'string' },
  threads: { type: 'boolean', default: false }, names: { type: 'boolean', default: false }, net: { type: 'string', default: '4g' }, json: { type: 'string' }, port: { type: 'string', default: '5494' },
  after: { type: 'string', default: '6' },
} });
if (!dir) { console.error('usage: bun scripts/startcost.ts DIR [--screen phone,desktop] [--gpu none|soft] [--limit MS] [--names]'); process.exit(2); }
const SCREENS: Record<string, object> = {
  phone: { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true },
  desktop: { viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1 },
};
const LONG = 50;
type Event = { name: string; cat: string; ph: string; ts: number; dur?: number; tdur?: number; pid: number; tid: number; args: any };
await prepare(dir);

async function measure(screen: string) {
  const server = serve(dir, Number(opt.port), opt.net as keyof typeof NETS), browser = await launch(opt.gpu !== 'none');
  try {
    const page = await (await browser.newContext({ ...SCREENS[screen], serviceWorkers: 'block' })).newPage();
    const trace = await browser.newBrowserCDPSession(), cdp = await page.context().newCDPSession(page);
    const errors: string[] = [];
    page.on('pageerror', (e: Error) => errors.push(e.message.slice(0, 200)));
    await trace.send('Tracing.start', { transferMode: 'ReturnAsStream', traceConfig: { recordMode: 'recordAsMuchAsPossible',
      includedCategories: ['toplevel', 'devtools.timeline', 'v8', 'v8.wasm', 'disabled-by-default-v8.wasm.detailed', 'blink.user_timing', '__metadata'] } });
    if (opt.names) { await cdp.send('Profiler.enable'); await cdp.send('Profiler.setSamplingInterval', { interval: 500 }); await cdp.send('Profiler.start'); }
    // Marks in the trace: performance.mark names of the page and the app.
    await page.addInitScript(() => {
      let app = false, gone = false;
      const look = () => {
        const w = window as any;
        if (!app && w.__oculum?.frames > 0) { app = true; performance.mark('app-frame'); }
        if (!gone && w.__oculumRevealed) { gone = true; performance.mark('revealed'); }
        if (!gone) setTimeout(look, 20);
      };
      performance.mark('begin');
      look();
    });
    await page.goto(`http://localhost:${opt.port}/`, { waitUntil: 'commit' });
    await page.waitForFunction(() => (window as any).__oculumRevealed, undefined, { timeout: 400000, polling: 250 });
    await Bun.sleep(Number(opt.after) * 1000);
    const profile = opt.names ? (await cdp.send('Profiler.stop')).profile : null;
    const done = new Promise<string>(resolve => trace.on('Tracing.tracingComplete', (e: any) => resolve(e.stream)));
    await trace.send('Tracing.end');
    const handle = await done;
    let text = '';
    for (;;) {
      const part = await trace.send('IO.read', { handle, size: 1 << 20 });
      text += part.base64Encoded ? Buffer.from(part.data, 'base64').toString() : part.data;
      if (part.eof) break;
    }
    const log = await (await fetch(`http://127.0.0.1:${opt.port}/__log`)).json() as { path: string; bytes: number; start: number; end: number }[];
    return { events: JSON.parse(text).traceEvents as Event[], profile, log, errors };
  } finally {
    await Promise.race([browser.close(), Bun.sleep(8000)]);
    browser.process?.()?.kill?.('SIGKILL');
    server.stop(true);
  }
}

/** The call tree of the samples between two moments, down to 6% of the time. Chains of single
 * calls are shown by their last function, and by ours where there is one. */
function tree(profile: any, from: number, to: number, cpu: number): string[] {
  type Node = { name: string; time: number; next: Map<string, Node> };
  const nodes = new Map<number, any>(profile.nodes.map((n: any) => [n.id, n])), parent = new Map<number, number>();
  for (const n of profile.nodes) for (const c of n.children ?? []) parent.set(c, n.id);
  const root: Node = { name: '', time: 0, next: new Map() };
  let at = profile.startTime;
  profile.samples.forEach((id: number, i: number) => {
    at += profile.timeDeltas[i];
    if (at < from || at > to) return;
    const spent = profile.timeDeltas[i + 1] ?? 0, path: string[] = [];
    for (let n: number | undefined = id; n !== undefined; n = parent.get(n)) {
      const f = nodes.get(n)!.callFrame;
      path.push(short(f.functionName || `${f.url.split('/').pop()}:${f.lineNumber}`));
    }
    root.time += spent;
    let node = root;
    for (const name of path.reverse()) {
      let next = node.next.get(name);
      if (!next) node.next.set(name, next = { name, time: 0, next: new Map() });
      next.time += spent;
      node = next;
    }
  });
  const out: string[] = [], share = (t: number) => t / root.time * cpu;
  const walk = (node: Node, depth: number) => {
    const large = [...node.next.values()].filter(n => n.time > root.time * .06).sort((a, b) => b.time - a.time);
    for (const n of large) {
      // Skip a function that only passes the call on, unless it is one of ours.
      const only = [...n.next.values()].some(c => c.time > n.time * .93);
      if (!only || /oculum/.test(n.name)) { out.push(`${share(n.time).toFixed(0).padStart(5)}  ${'· '.repeat(depth)}${n.name}`); walk(n, depth + 1); }
      else walk(n, depth);
    }
  };
  walk(root, 0);
  return out;
}
const short = (name: string) => name.replace(/::h[0-9a-f]{16}$/, '').replace(/\[[0-9a-f]{16}\]/g, '').slice(0, 150);

/** CPU time of every thread of the page between two moments, with its largest kinds of work. */
function threads(events: Event[], pid: number, from: number, to: number) {
  const names = new Map(events.filter(e => e.name === 'thread_name' && e.pid === pid).map(e => [e.tid, e.args.name as string])), by = new Map<string, Map<string, number>>();
  const last = new Map<number, number>();
  for (const e of events.filter(e => e.pid === pid && e.ph === 'X' && e.ts >= from && e.ts < to).sort((a, b) => a.ts - b.ts || (b.dur ?? 0) - (a.dur ?? 0))) {
    const who = (names.get(e.tid) ?? '?').replace(/\d+$/, ''), kinds = by.get(who) ?? by.set(who, new Map()).get(who)!;
    if (e.ts >= (last.get(e.tid) ?? 0)) { last.set(e.tid, e.ts + (e.dur ?? 0)); kinds.set('all', (kinds.get('all') ?? 0) + (e.tdur ?? 0) / 1000); }
    kinds.set(e.name, (kinds.get(e.name) ?? 0) + (e.tdur ?? 0) / 1000);
  }
  return [...by].map(([who, k]) => `${who}: ${[...k].sort((a, b) => b[1] - a[1]).slice(0, 7).filter(x => x[1] > 5).map(([n, t]) => `${n} ${t.toFixed(0)}`).join(', ')}`).filter(l => /\d/.test(l));
}
const report: Record<string, unknown> = {};
let failed = false;
for (const screen of opt.screen!.split(',')) {
  const { events, profile, log, errors } = await measure(screen);
  const mark = (name: string) => events.find(e => e.name === name && e.cat.includes('blink.user_timing'));
  const begin = mark('begin');
  if (!begin) throw new Error('No start mark in the trace');
  const { pid, tid } = begin, zero = begin.ts;
  // Everything the window thread did, by its outermost events: not each task has the same name.
  const tasks = events.filter(e => e.pid === pid && e.tid === tid && e.ph === 'X' && e.ts + (e.dur ?? 0) >= zero).sort((a, b) => a.ts - b.ts || (b.dur ?? 0) - (a.dur ?? 0));
  const outer: Event[] = [];
  for (const t of tasks) if (!outer.length || t.ts >= outer.at(-1)!.ts + (outer.at(-1)!.dur ?? 0)) outer.push(t);
  const cpu = (t: Event) => (t.tdur ?? 0) / 1000,
    lazy = (t: Event) => events.filter(e => e.pid === pid && e.tid === tid && e.name === 'wasm.CompileLazy' && e.ts >= t.ts && e.ts < t.ts + (t.dur ?? 0)).reduce((n, e) => n + (e.tdur ?? 0) / 1000, 0), at = (ts: number) => (ts - zero) / 1000;
  if (!outer.some(t => t.tdur)) throw new Error('The trace has no CPU times');
  const app = mark('app-frame')?.ts ?? Infinity, shown = mark('revealed')?.ts ?? Infinity;
  const sum = (from: number, to: number) => outer.filter(t => t.ts >= from && t.ts < to).reduce((n, t) => n + cpu(t), 0);
  const wasm = log.find(r => /app_bg\.wasm/.test(r.path)), bytes = log.reduce((n, r) => n + r.bytes, 0);
  const others = events.filter(e => e.pid === pid && e.tid !== tid && e.ph === 'X' && /wasm/.test(e.cat) && /[Cc]ompile/.test(e.name)).reduce((n, e) => n + (e.tdur ?? 0) / 1000, 0);
  const t0 = Math.min(...log.map(r => r.start));
  const result = {
    screen, megabytes: +(bytes / 1e6).toFixed(2), programDownloaded: wasm ? Math.round(wasm.end - t0) : null, compileThreads: Math.round(others),
    beforeApp: Math.round(sum(zero, app)), untilShown: Math.round(sum(app, shown)), after: Math.round(sum(shown, Infinity)),
    appFrameAt: Math.round(at(app)), shownAt: Math.round(at(shown)), longest: Math.round(Math.max(...outer.map(cpu))),
    long: outer.filter(t => cpu(t) > LONG).map(t => ({ at: Math.round(at(t.ts)), cpu: Math.round(cpu(t)), wall: Math.round((t.dur ?? 0) / 1000) })), errors,
  };
  report[screen] = result;
  console.log(`${screen} (${opt.net}, ${opt.gpu === 'none' ? 'no GPU' : 'software GPU'}): ${JSON.stringify({ ...result, long: undefined, screen: undefined })}`);
  for (const t of outer.filter(t => cpu(t) > LONG)) {
    console.log(`  at ${at(t.ts).toFixed(0).padStart(6)} ms  ${cpu(t).toFixed(0).padStart(5)} ms CPU  ${((t.dur ?? 0) / 1000).toFixed(0).padStart(5)} ms wall  ${lazy(t).toFixed(0).padStart(5)} ms of it compiling`);
    if (profile) for (const line of tree(profile, t.ts, t.ts + (t.dur ?? 0), cpu(t))) console.log(`        ${line}`);
  }
  if (opt.threads) for (const [name, from, to] of [['until the app draws', zero, app], ['after', app, Infinity]] as [string, number, number][]) { console.log(`  CPU time by thread, ${name}`); for (const l of threads(events, pid, from, to)) console.log(`        ${l}`); }
  if (errors.length || (opt.limit && result.longest > Number(opt.limit))) { failed = true; console.log(`FAILED ${screen}: longest task ${result.longest} ms CPU, limit ${opt.limit}${errors.length ? `; ${errors[0]}` : ''}`); }
}
if (opt.json) await Bun.write(opt.json, JSON.stringify(report, null, 1));
process.exit(failed ? 1 : 0);
