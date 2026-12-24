// The progress bar of the start page and of the app: one number from 0 to 100 over all steps that
// a view needs. Every step gets a part of the bar as wide as the time it takes on this device.
// Between two signals the number creeps on, slower and slower, but never past the step it is in. It
// never goes back, and only the finished view makes it 100.

/** ms of each step, measured: a fast GPU, a slow one, and drawing on the CPU. */
export const START = {
  steps: ['download', 'compile', 'interface', 'shaders', 'draw', 'sharp'],
  fast: [5000, 400, 1500, 1200, 500, 900],
  slow: [6000, 900, 5000, 7000, 2500, 3500],
  cpu: [6000, 900, 1200, 100, 1500, 2500],
};
export const VIEW = {
  steps: ['download', 'upload', 'shaders', 'draw', 'sharp'],
  fast: [2500, 300, 500, 200, 300],
  slow: [2500, 500, 7000, 2500, 3500],
  cpu: [2500, 300, 100, 1500, 2500],
};
const RUN = 200;  // ms
const MOST = 97, LEAST = 0.65, QUICK = 90;  // per cent; per cent a second

export class Bar {
  /** `times`: ms of each step. `now` in ms. */
  constructor(steps, times, now) {
    Object.assign(this, { steps, times: [...times], first: [...times], took: steps.map(() => 0), slower: 1, part: 0, pictures: 0, at: 0, share: 0, base: 0, from: 0, shown: 0, since: now, last: now });
  }
  /** What the step may reach: its part of all that is left. */
  get end() {
    const now = this.times[this.at], later = this.times.slice(this.at + 1).reduce((sum, ms) => sum + ms, 0) * this.slower;
    return this.from + (MOST - this.from) * now / (now + later);
  }
  /** `share` of `step` is done. A step that is not needed is never reported. */
  report(step, share, now) {
    const at = this.steps.indexOf(step);
    if (at < 0) return;
    this.value(now);
    if (at !== this.at) {
      this.took[this.at] += now - this.since;
      Object.assign(this, { at, from: this.shown, share: 0, base: 0, since: now });
    }
    // The last step draws several pictures, each finer than the one before. Every one fills half of
    // what is left.
    if (at === this.steps.length - 1) {
      if (share < this.part - .3) this.pictures++;
      this.part = share;
      share = 1 - .5 ** this.pictures * (1 - Math.min(share, 1) / 2);
    }
    if (share > this.share) this.share = Math.min(share, 1);
  }
  /** The device turns out to be of another kind. What is shown stays. */
  expect(times, now) {
    this.value(now);
    Object.assign(this, { times: [...times], first: [...times], slower: 1, from: this.shown, base: this.share });
  }
  /** Per cent, with a fraction. Call it often: the number walks to a far signal, it does not leap. */
  value(now) {
    const passed = Math.max(0, now - this.last) / 1000, time = now - this.since;
    this.last = now;
    // It takes longer than expected, so it is a larger part of all that is left.
    // The steps after it run on the same device, so they will be slower too. The download says nothing
    // about that.
    this.times[this.at] = Math.max(this.times[this.at], time * 1.25);
    if (this.at > 0) this.slower = Math.max(this.slower, Math.min(this.times[this.at] / this.first[this.at], 12));
    const { from, end } = this, creep = 1 - Math.exp(-time / this.times[this.at]);
    // Close to the end of the step it still moves a little, as long as there is room.
    const share = (this.share - this.base) / Math.max(1 - this.base, .001);
    const goal = Math.max(from + (end - from) * Math.max(share, creep * .92), this.shown + LEAST * passed);
    this.shown = Math.max(this.shown, Math.min(goal, end, this.shown + Math.max(QUICK * passed, 0)));
    return this.shown;
  }
  /** The view is there: the times of this device for the next one. Half of the old ones stays. */
  finish(now) {
    this.took[this.at] += now - this.since;
    this.shown = 100;
    return this.first.map((ms, i) => this.took[i] > 0 ? Math.round((ms + Math.min(Math.max(this.took[i], 30), 60000)) / 2) : ms);
  }
}

/** The stored times, or the first ones for this kind of device: `fast`, `slow` or `cpu`. */
export function times(plan, key, kind) {
  try {
    const kept = JSON.parse(localStorage.getItem(key))[kind];
    if (kept.length === plan.steps.length && kept.every(ms => ms >= 1 && ms <= 60000)) return kept;
  } catch {}
  return plan[kind];
}
export function keep(key, kind, list) {
  try { localStorage.setItem(key, JSON.stringify({ ...JSON.parse(localStorage.getItem(key) ?? '{}'), [kind]: list })); } catch {}
}

/** Shows a bar on the page: `bar` is the progressbar, `fill` moves, `text` has the words. The words
 * are not read out: they change too often. A screen reader asks the bar when its user wants to know. */
export class Shown {
  constructor({ bar, fill, text }, plan, key, kind) {
    Object.assign(this, { bar, fill, text, plan, key, kind, words: plan === START ? 'Loading the atlas' : 'Opening the view', seen: -1 });
    this.model = new Bar(plan.steps, times(plan, key, kind), performance.now());
    this.timer = setInterval(() => this.draw(), 100);
  }
  /** Another kind of device than thought. */
  expect(kind) {
    if (kind === this.kind) return;
    this.kind = kind;
    this.model.expect(times(this.plan, this.key, kind), performance.now());
  }
  report(step, share, words) {
    this.model.report(step, share, performance.now());
    if (words) this.words = words;
    this.draw();
  }
  draw(value = this.model.value(performance.now())) {
    const whole = Math.floor(value), said = `${whole} % · ${this.words}`;
    this.fill.style.transform = `scaleX(${value / 100})`;
    if (this.text.textContent !== said) this.text.textContent = said;
    if (whole === this.seen) return;
    this.seen = whole;
    this.bar.setAttribute('aria-valuenow', whole);
    this.bar.setAttribute('aria-valuetext', `${whole} %, ${this.words.split(' · ')[0]}`);
  }
  /** The view is there. The number runs up to 100 while the page fades: nothing waits for it.
   * `good`: the times are worth keeping. */
  end(good, after = () => {}) {
    clearInterval(this.timer);
    const began = performance.now(), from = this.model.shown, made = this.model.finish(began);
    if (good) keep(this.key, this.kind, made);
    const run = () => {
      const part = Math.min((performance.now() - began) / RUN, 1);
      this.model.shown = part < 1 ? from + (100 - from) * part : 100;
      this.draw(this.model.shown);
      if (part < 1) requestAnimationFrame(run); else after();
    };
    run();
  }
  /** Nothing came of it. */
  stop() { clearInterval(this.timer); }
}
export const count = (done, of) => of > 1 ? ` · ${done} of ${of}` : '';
export const mega = (share, bytes) => bytes ? ` · ${(share * bytes / 1e6).toFixed(1)} of ${(bytes / 1e6).toFixed(1)} MB` : '';
export const WORDS = {
  upload: 'Unpacking the model', shaders: 'Preparing the graphics', draw: 'Drawing the first picture', sharp: 'Making the picture sharp',
};
