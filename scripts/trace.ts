// Reads a recording of the browser's trace.
export type TraceEvent = { name: string; pid: number; tid: number; dur?: number; tdur?: number; args?: { name?: string } };

/** Events worth keeping while a recording arrives. */
export const wanted = (e: TraceEvent) => e.name === 'thread_name' || e.name === 'FireAnimationFrame' || (e.dur ?? 0) > 5_000;

/** The longest the page computed at a stretch, in ms of CPU time, so that a busy machine does not
 * count. The page's thread is the main thread that runs the most display frames: workers have
 * display frames too, and other pages have main threads. Fails when there is none, or no CPU time. */
export function longestTask(events: TraceEvent[]): number {
  const key = (e: TraceEvent) => `${e.pid}:${e.tid}`;
  const mains = new Set(events.filter(e => e.name === 'thread_name' && e.args?.name === 'CrRendererMain').map(key));
  const frames = new Map<string, number>();
  for (const e of events) if (e.name === 'FireAnimationFrame' && mains.has(key(e))) frames.set(key(e), (frames.get(key(e)) ?? 0) + 1);
  const page = [...frames].sort((a, b) => b[1] - a[1])[0]?.[0];
  if (!page) throw new Error('the trace does not show the thread of the page');
  const tasks = events.filter(e => key(e) === page && e.name === 'ThreadControllerImpl::RunTask');
  if (tasks.length && tasks.every(e => e.tdur === undefined)) throw new Error('the trace has no CPU times');
  return Math.round(Math.max(0, ...tasks.map(e => e.tdur ?? 0)) / 1000);
}
