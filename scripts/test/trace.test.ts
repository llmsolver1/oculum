// A real recording, shortened: a page and its workers while systems were opened (Chrome 159).
import { expect, test } from 'bun:test';
import { longestTask, wanted, type TraceEvent } from '../trace';

const events: TraceEvent[] = await Bun.file(new URL('data/trace.json', import.meta.url)).json();
const task = (e: TraceEvent) => e.name === 'ThreadControllerImpl::RunTask';
const main = events.find(e => e.name === 'thread_name' && e.args?.name === 'CrRendererMain')!;

test('finds the longest task of the page', () => expect(longestTask(events)).toBe(150));
test('a worker with more display frames and longer tasks does not count', () => {
  const worker = events.find(e => e.name === 'FireAnimationFrame' && e.tid !== main.tid)!;
  const busy = Array.from({ length: 99 }, () => worker), long = { ...events.find(task)!, pid: worker.pid, tid: worker.tid, tdur: 9e6 };
  expect(longestTask([...events, ...busy, long])).toBe(150);
});
test('waiting for a core does not count', () => expect(longestTask(events.map(e => task(e) ? { ...e, dur: 9e6 } : e))).toBe(150));
test('fails rather than report nothing', () => {
  expect(() => longestTask(events.filter(e => e.name !== 'FireAnimationFrame'))).toThrow('thread of the page');
  expect(() => longestTask(events.map(e => ({ ...e, tdur: undefined })))).toThrow('no CPU times');
});
test('keeps what it needs while recording', () => expect(longestTask(events.filter(wanted))).toBe(150));
