import { expect, test } from 'bun:test';
const { Bar, START, VIEW } = await import('../../apps/web/bar.js') as any;

/** One start: how long each step really takes, and how many signals it gives on the way. */
type Step = [name: string, ms: number, signals: number];
type Profile = { name: string; guess?: 'fast'; kind: 'fast' | 'slow' | 'cpu'; steps: Step[]; blocked?: number };
const PROFILES: Profile[] = [
  { name: 'fast connection, fast GPU', kind: 'fast', steps: [['download', 1200, 30], ['compile', 250, 0], ['interface', 700, 9], ['shaders', 400, 12], ['draw', 120, 3], ['sharp', 250, 4]] },
  { name: '4G, fast GPU', kind: 'fast', steps: [['download', 6200, 60], ['compile', 300, 0], ['interface', 900, 9], ['shaders', 500, 12], ['draw', 200, 3], ['sharp', 300, 4]] },
  { name: '4G, slow GPU', kind: 'slow', steps: [['download', 6200, 60], ['compile', 1200, 0], ['interface', 4500, 9], ['shaders', 8000, 12], ['draw', 3000, 8], ['sharp', 4000, 20]] },
  { name: 'warm cache, fast GPU', kind: 'fast', steps: [['download', 150, 2], ['compile', 80, 0], ['interface', 350, 9], ['shaders', 120, 12], ['draw', 80, 2], ['sharp', 150, 3]] },
  { name: 'a GPU that needs 25 s', kind: 'slow', steps: [['download', 1500, 20], ['compile', 900, 0], ['interface', 11000, 3], ['shaders', 14000, 4], ['draw', 1500, 4], ['sharp', 2500, 8]] },
  { name: '4G, without a GPU', kind: 'cpu', steps: [['download', 6500, 60], ['compile', 1100, 0], ['interface', 1500, 0], ['draw', 2500, 10], ['sharp', 6000, 20]] },
  { name: 'slow, taken for fast', kind: 'slow', guess: 'fast', steps: [['download', 2500, 30], ['compile', 1200, 0], ['interface', 7000, 9], ['shaders', 8000, 7], ['draw', 9000, 3], ['sharp', 9000, 6]] },
  { name: 'busy machine, no GPU', kind: 'cpu', steps: [['download', 12000, 60], ['compile', 1100, 0], ['interface', 2500, 0], ['draw', 5000, 0], ['sharp', 15000, 0]] },
];
/** Every number the reader sees, each 100 ms, and at the end the times for the next start. */
function run(p: Profile, first: number[]) {
  const bar = new Bar(START.steps, first, 0), seen: [number, number][] = [];
  let now = 0;
  for (const [name, ms, signals] of p.steps) {
    bar.report(name, 0, now);
    for (let t = 0, told = 0; t < ms; t += 100) {
      const done = Math.floor(t / ms * (signals + 1));
      if (signals && done > told) bar.report(name, (told = done) / (signals + 1), now + t);
      seen.push([now + t, Math.floor(bar.value(now + t))]);
    }
    bar.report(name, 1, now += ms);
  }
  return { seen, end: now, next: bar.finish(now) as number[], last: bar.shown };
}
function facts(seen: [number, number][], end: number) {
  let longest = 0, at = 0, back = 0, jump = 0, since = 0;
  seen.forEach(([t, v], i) => { const before = i ? seen[i - 1]![1] : 0; if (v < before) back++; jump = Math.max(jump, v - before); if (v !== before) since = t; const next = seen[i + 1]?.[0] ?? end; if (next - since > longest) { longest = next - since; at = v; } });
  return { longest, at, back, jump, high: seen.filter(s => s[1] > 97).length * 100, final: seen.at(-1)![1] };
}

for (const p of PROFILES) for (const round of ['first', 'next']) test(`${p.name}, ${round} start`, () => {
  let made = run(p, START[p.guess ?? p.kind]);
  if (round === 'next') made = run(p, run(p, made.next).next);
  const f = facts(made.seen, made.end);
  console.log(`${p.name.padEnd(26)} ${round.padEnd(5)} ${(made.end / 1000).toFixed(1).padStart(5)} s  longest at one per cent ${String(f.longest).padStart(5)} ms (${f.at} %)  largest step ${f.jump}  before the end ${f.final} %`);
  expect(f.back).toBe(0);
  expect(f.high).toBe(0);
  expect(f.longest).toBeLessThanOrEqual(2000);
  expect(f.jump).toBeLessThanOrEqual(10);
  expect(made.last).toBe(100);
});
test('steps that are not needed or come again do no harm', () => {
  const bar = new Bar(VIEW.steps, VIEW.fast, 0);
  let last = 0;
  [['shaders', .5], ['draw', .4], ['shaders', .1], ['unknown', 1], ['draw', NaN], ['draw', 2], ['sharp', 1]].forEach(([step, share], i) => {
    bar.report(step, share, i * 300);
    for (let t = 0; t < 300; t += 50) { const v = bar.value(i * 300 + t); expect(v).toBeGreaterThanOrEqual(last); expect(v).toBeLessThanOrEqual(97); last = v; }
  });
});
test('a guide made ready beside the body: every finished shader moves the number', () => {
  // The renderer compiles them one by one and says how many of all are finished.
  const bar = new Bar(VIEW.steps, VIEW.fast, 0), of = 29, each = 400;
  bar.report('upload', 1, 0);
  let now = 300, last = bar.value(now);
  for (let done = 0; done <= of; done++) {
    bar.report('shaders', done / of, now += each);
    // The number walks, so it is looked at a little later.
    const v = bar.value(now + 100);
    if (done) expect(v).toBeGreaterThan(last);
    expect(v).toBeLessThanOrEqual(97);
    last = v;
  }
  // The guide opens, and its picture goes on from there.
  bar.report('draw', .5, now += 200);
  expect(bar.value(now + 200)).toBeGreaterThanOrEqual(last);
});
