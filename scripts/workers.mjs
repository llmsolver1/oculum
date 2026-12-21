// Measure the background anatomy worker architecture in a real browser.
//
//   node scripts/workers.mjs [--url http://localhost:5199/] [--out .tmp/workers]
//
// Set CHROME / PLAYWRIGHT_CORE if the defaults are not present. By default the
// headless Chromium flags select SwiftShader (software WebGPU) so the body
// worker is deliberately slow and main-thread isolation is easy to measure.
// Set OCULUM_HARDWARE=1 to drop those flags and benchmark a real GPU.
//
// Checks:
//   1. body frames are produced by the worker (`body-worker-ready`, `body-frame-worker`)
//      and applying a finished frame on the main thread stays cheap (`body-worker-apply`).
//   2. a new worker frame (same camera/view, triggered by changing model style) reuses
//      cached label anchors (`label-anchors` does not increase) and keeps every label
//      rectangle fixed.
//   3. clicking a system and toggling annotations *while a worker job is in flight*
//      updates the Rune UI within the latency budget; long tasks are reported.
//   4. if the body worker is blocked, the page falls back to the window renderer
//      and still renders and responds to input.
//
// Exits non-zero when any measured assertion fails. Writes report.json + screenshots.
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import { parseArgs } from 'node:util';

const { values: opt } = parseArgs({ options: {
  url: { type: 'string' }, out: { type: 'string' },
  'latency-budget': { type: 'string' }, 'apply-budget': { type: 'string' },
  'settle-timeout': { type: 'string' }, scenario: { type: 'string' }, help: { type: 'boolean' },
} });
if (opt.help) {
  console.log('node scripts/workers.mjs [--url http://localhost:5199/] [--out .tmp/workers] [--latency-budget 2000] [--apply-budget 150] [--settle-timeout 90000]');
  process.exit(0);
}
const url = opt.url || process.env.OCULUM_URL || 'http://localhost:5199/';
const out = opt.out || '.tmp/workers';
const latencyBudget = Number(opt['latency-budget'] || 2000);
const applyBudget = Number(opt['apply-budget'] || 150);
const settleTimeout = Number(opt['settle-timeout'] || 90000);
const scenario = opt.scenario || 'all';
const logStarted = Date.now();
const log = (...args) => console.log(`[${((Date.now() - logStarted) / 1000).toFixed(1)}s]`, ...args);
const hardware = process.env.OCULUM_HARDWARE === '1';
const home = process.env.HOME;
const { chromium } = await import(process.env.PLAYWRIGHT_CORE ||
  `${home}/.bun/install/cache/playwright-core@1.66.0@@@1/index.mjs`);
const executablePath = process.env.CHROME ||
  `${home}/.cache/puppeteer/chrome/linux-159.0.8154.107/chrome-linux64/chrome`;
const gpuArgs = hardware ? [] : [
  '--enable-unsafe-swiftshader', '--enable-features=Vulkan', '--use-vulkan=swiftshader',
  '--use-angle=vulkan', '--ignore-gpu-blocklist',
];
fs.mkdirSync(out, { recursive: true });
let browser = null;
const launchBrowser = async () => {
  browser = await chromium.launch({ executablePath, headless: true, args: [
    '--no-sandbox', '--disable-dev-shm-usage', '--enable-unsafe-webgpu',
    '--disable-background-timer-throttling', '--disable-renderer-backgrounding',
    '--disable-backgrounding-occluded-windows', '--disable-gpu-watchdog', ...gpuArgs,
  ] });
  return browser;
};

const sleep = ms => new Promise(r => setTimeout(r, ms));
async function closeBrowser() {
  const current = browser;
  browser = null;
  if (!current) return;
  // A browser whose GPU process is still finishing a software frame can take a
  // long time to tear down; do not let teardown hold the report or exit code.
  const closed = await Promise.race([
    current.close().then(() => true, () => true),
    sleep(4000).then(() => false),
  ]);
  if (!closed) {
    try { current.process()?.kill('SIGKILL'); } catch {}
  }
}
const summary = page => page.evaluate(() => Object.fromEntries(
  Object.entries(window.__oculum?.summary || {}).map(([k, v]) => [k, { n: v.n, last: v.last, max: v.max, first: v.first || 0 }])));
const counter = (s, k) => s[k]?.n || 0;
let activePage = null;
async function waitSettledWorker(page) {
  // Worker idle + intro flight finished for a couple of Rune frames. Under
  // SwiftShader a single Rune frame can take seconds, so allow time.
  let lastFrames = -1, quiet = 0;
  for (let i = 0; i < Math.ceil(settleTimeout / 400); i++) {
    const s = await summary(page);
    const frames = counter(s, 'body-frame-worker');
    const done = frames + counter(s, 'body-worker-release') + counter(s, 'body-worker-error');
    const arrived = (s['mesh-flight']?.last ?? 1) >= 1;
    if (arrived && done === counter(s, 'body-worker-job') && frames === lastFrames) quiet++;
    else quiet = 0;
    lastFrames = frames;
    if (quiet >= 5) return true;
    await sleep(400);
  }
  return false;
}

async function open(blockBodyWorker) {
  const page = await browser.newPage({ viewport: { width: 900, height: 650 }, deviceScaleFactor: 1, serviceWorkers: 'block' });
  page.setDefaultTimeout(settleTimeout);
  if (blockBodyWorker) {
    await page.addInitScript(() => {
      const Real = window.Worker;
      window.Worker = class extends Real {
        constructor(src, options) {
          if (options && options.name === 'OCULUM body renderer') {
            window.__blockedBodyWorkers = (window.__blockedBodyWorkers || 0) + 1;
            throw new Error('blocked for fallback test');
          }
          super(src, options);
        }
      };
    });
  }
  await page.addInitScript(() => {
    window.__longTasks = [];
    window.__loopLag = [];
    try {
      new PerformanceObserver(list => {
        for (const entry of list.getEntries()) window.__longTasks.push({ start: Math.round(entry.startTime), ms: Math.round(entry.duration) });
      }).observe({ entryTypes: ['longtask'] });
    } catch {}
    let last = performance.now();
    setInterval(() => {
      const now = performance.now();
      window.__loopLag.push({ at: Math.round(now), ms: Math.round(now - last) });
      last = now;
    }, 25);
  });
  page.on('pageerror', error => console.error('pageerror:', error.message.slice(0, 240)));
  page.on('console', message => {
    if (message.type() === 'error') console.error('console.error:', message.text().slice(0, 240));
  });
  await page.goto(url, { waitUntil: 'domcontentloaded' });
  await page.waitForFunction(() => window.__oculumRevealed && window.__oculum.firstBodyMs > 0);
  activePage = page;
  return page;
}

async function press(page, label) {
  const box = await page.getByRole('button', { name: label, exact: true }).first().boundingBox();
  assert(box, `button not visible: ${label}`);
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
}

async function waitButton(page, name, timeout = latencyBudget + 5000) {
  const locator = typeof name === 'string'
    ? page.getByRole('button', { name, exact: true })
    : page.getByRole('button', { name });
  await locator.first().waitFor({ state: 'visible', timeout });
}

async function clickAndWaitForButton(page, from, to) {
  const metricStart = Date.now();
  await page.evaluate(() => { window.__longTasks = []; window.__loopLag = []; });
  await press(page, from);
  await waitButton(page, to);
  const response = Date.now() - metricStart;
  const metrics = await page.evaluate(() => ({
    longTasks: window.__longTasks,
    lagMax: Math.max(0, ...window.__loopLag.map(x => x.ms)),
  }));
  return { response, ...metrics };
}

const report = { url, hardware, budget: { latencyBudget, applyBudget, settleTimeout }, startedAt: new Date().toISOString() };
let failed = false;
try {
  // ---------------------------------------------------------------- normal worker path
  if (scenario === 'all' || scenario === 'normal') {
    log('normal: open');
    await launchBrowser();
    const page = await open(false);
    let initial = await summary(page);
    assert(counter(initial, 'body-worker-ready') >= 1, 'body worker did not start');
    assert(counter(initial, 'body-worker-failed') === 0, 'body worker unexpectedly failed');
    assert(counter(initial, 'body-frame-worker') >= 1, 'no frame came from the body worker');
    // First mark timestamp relative to page navigation, not the time after open.
    const workerReadyMs = Math.round(initial['body-worker-ready'].first || 0);
    await sleep(300);

    // --- annotation stability across a new worker frame (same camera and view).
    // "Model style" changes the shader job key (so the worker renders a fresh
    // frame) without changing camera pose, view, size or selected part, so the
    // cached label anchors must be reused and the label rectangles stay put.
    log('normal: labels stability');
    await press(page, 'Show annotations');
    for (let i = 0; i < 120; i++) {
      if (await page.getByRole('button', { name: /^Identify / }).count() >= 2) break;
      await sleep(100);
    }
    const labelCount = await page.getByRole('button', { name: /^Identify / }).count();
    assert(labelCount >= 2, `annotations did not appear (got ${labelCount})`);
    // Wait until the worker has finished loading the home pack set: a later pack
    // arrival legitimately changes the picking geometry and rescans anchors once.
    await page.waitForFunction(() => (window.__oculum.summary?.['body-loading']?.last ?? 1) === 0,
      null, { timeout: settleTimeout });
    const software = await page.evaluate(() => (window.__oculum.summary?.['gpu-software']?.last || 0) > 0);
    if (software) await waitSettledWorker(page);
    const labels = () => page.getByRole('button', { name: /^Identify / }).evaluateAll(els => els.map(e => {
      const r = e.getBoundingClientRect();
      return [e.getAttribute('aria-label'), +r.x.toFixed(1), +r.y.toFixed(1), +r.width.toFixed(1), +r.height.toFixed(1)];
    }));
    await sleep(350);
    const labelsBefore = await labels();
    const before = await summary(page);
    const frameBefore = counter(before, 'body-frame-worker');
    const anchorBefore = counter(before, 'label-anchors');
    await press(page, 'More options');
    await waitButton(page, 'Model style');
    await press(page, 'Model style');
    await sleep(80);
    await press(page, 'More options'); // close the sheet, leaving the style applied
    await page.waitForFunction(n => (window.__oculum.summary['body-frame-worker']?.n || 0) > n,
      frameBefore, { timeout: settleTimeout });
    await sleep(350);
    const after = await summary(page);
    const labelsAfter = await labels();
    const labelFrames = counter(after, 'body-frame-worker') - frameBefore;
    const anchorRescans = counter(after, 'label-anchors') - anchorBefore;
    assert.equal(anchorRescans, 0, 'new worker frames must reuse cached label anchors instead of rescanning IDs');
    assert.deepEqual(labelsAfter, labelsBefore, 'label rectangles must stay fixed across worker frames');

    // --- click a system while a worker job is in flight, then toggle
    // annotations while the new system's worker job is in flight.
    log('normal: system interaction');
    const busyWait = () => page.waitForFunction(() =>
      (window.__oculum.summary['body-worker-job']?.n || 0) >
      (window.__oculum.summary['body-frame-worker']?.n || 0), null, { timeout: settleTimeout });
    if (software) {
      // On software WebGPU, installing new mesh packs while a readback is pending
      // can stall SwiftShader for a long time. Warm the system packs on a first
      // visit if they are not resident yet, return home, and settle the worker
      // before the busy-interaction test.
      const settled = await summary(page);
      if ((settled['body-packs']?.last ?? 0) < 12) {
        const before = counter(settled, 'body-worker-job');
        await press(page, 'Cardiovascular');
        await waitButton(page, 'Heart');
        await page.waitForFunction(n => (window.__oculum.summary?.['body-worker-job']?.n || 0) > n,
          before, { timeout: settleTimeout }).catch(() => {});
        await page.waitForFunction(() => (window.__oculum.summary?.['body-loading']?.last ?? 1) === 0,
          null, { timeout: settleTimeout });
        await waitSettledWorker(page);
        await press(page, 'Whole body');
        await waitButton(page, 'Cardiovascular');
        await waitSettledWorker(page);
      }
    }
    // Zoom in is a real camera control that asks the worker for a new frame
    // (automatic breathing is paused on software adapters).
    await press(page, 'Zoom in');
    await busyWait();
    const beforeClick = await summary(page);
    const jobsBeforeClick = counter(beforeClick, 'body-worker-job');
    const systemStart = Date.now();
    await page.evaluate(() => { window.__longTasks = []; window.__loopLag = []; });
    await press(page, 'Cardiovascular');
    await waitButton(page, 'Heart');
    const systemUiMs = Date.now() - systemStart;
    const systemUi = await page.evaluate(() => ({
      longTasks: window.__longTasks,
      lagMax: Math.max(0, ...window.__loopLag.map(x => x.ms)),
    }));
    // The new system's render job is submitted once the earlier in-flight job
    // returns; wait until it has actually been sent, then toggle during it.
    let jobSent = false;
    for (let i = 0; i < Math.ceil(settleTimeout / 500); i++) {
      const s = await summary(page);
      if (counter(s, 'body-worker-job') > jobsBeforeClick) { jobSent = true; break; }
      await sleep(500);
    }
    assert(jobSent, 'system render job was never submitted after the click');
    await busyWait();
    const showLocator = page.getByRole('button', { name: 'Show annotations', exact: true });
    const hideLocator = page.getByRole('button', { name: 'Hide annotations', exact: true });
    for (let i = 0; i < 80 && !(await showLocator.count()) && !(await hideLocator.count()); i++) await sleep(25);
    const busyBefore = await summary(page);
    const jobAtBusy = counter(busyBefore, 'body-worker-job');
    const busyAtToggle = jobAtBusy > counter(busyBefore, 'body-frame-worker');
    const annotStart = Date.now();
    const currentAnnotation = (await showLocator.count()) ? 'Show annotations' : 'Hide annotations';
    const nextAnnotation = currentAnnotation === 'Show annotations' ? 'Hide annotations' : 'Show annotations';
    await page.evaluate(() => { window.__longTasks = []; window.__loopLag = []; });
    await press(page, currentAnnotation);
    await waitButton(page, nextAnnotation);
    const busyInputMs = Date.now() - annotStart;
    const busyMetrics = await page.evaluate(() => ({
      longTasks: window.__longTasks,
      lagMax: Math.max(0, ...window.__loopLag.map(x => x.ms)),
    }));

    // Wait for the system frame to complete so the report includes its timing.
    await page.waitForFunction(n => (window.__oculum.summary['body-frame-worker']?.n || 0) >= n,
      jobAtBusy, { timeout: settleTimeout });
    // Rail previews are rendered by the same worker after the stage settles.
    await page.waitForFunction(() => (window.__oculum.summary['thumb-store']?.n || 0) >= 1,
      null, { timeout: settleTimeout });
    const final = await summary(page);
    const measure = {
      workerReadyMs,
      bodyWorkerJobs: counter(final, 'body-worker-job'),
      bodyWorkerFrames: counter(final, 'body-frame-worker'),
      lastWorkerDrawMs: final['body-frame-worker']?.last || 0,
      maxMainApplyMs: final['body-worker-apply']?.max || 0,
      systemUiResponseMs: systemUiMs,
      systemUiLongTasks: systemUi.longTasks,
      systemUiLagMaxMs: systemUi.lagMax,
      workerBusyAtSystemClick: jobsBeforeClick > counter(beforeClick, 'body-frame-worker'),
      workerBusyAtAnnotationToggle: busyAtToggle,
      busyAnnotationToggleMs: busyInputMs,
      busyAnnotationLagMaxMs: busyMetrics.lagMax,
      busyAnnotationLongTasks: busyMetrics.longTasks,
      labels: labelCount,
      labelCheckTrigger: 'model-style',
      workerFramesDuringLabelCheck: labelFrames,
      anchorRescansDuringLabelCheck: anchorRescans,
      thumbnailsRequested: counter(final, 'thumb-job'),
      thumbnailsStored: counter(final, 'thumb-store'),
      software: final['gpu-software']?.n ? true : false,
    };
    report.normal = { passed: false, ...measure };
    await page.screenshot({ path: path.join(out, 'normal.jpg'), type: 'jpeg', quality: 88 }).catch(() => {});
    log('normal: measures', JSON.stringify(measure));
    assert(systemUiMs <= latencyBudget,
      `system click UI response took ${systemUiMs} ms (budget ${latencyBudget} ms)`);
    assert(busyInputMs <= latencyBudget,
      `annotation toggle during worker render took ${busyInputMs} ms (budget ${latencyBudget} ms)`);
    assert(measure.maxMainApplyMs <= applyBudget,
      `applying a worker frame on main took ${measure.maxMainApplyMs} ms (budget ${applyBudget} ms)`);
    assert.equal(measure.workerBusyAtSystemClick, true,
      'system click was not measured while a worker job was in flight');
    assert.equal(measure.workerBusyAtAnnotationToggle, true,
      'annotation toggle was not measured while a worker job was in flight');
    assert(measure.thumbnailsStored >= 1,
      'rail preview thumbnails did not load after opening the system');
    if (measure.software && measure.lastWorkerDrawMs > latencyBudget) {
      assert(busyInputMs < measure.lastWorkerDrawMs,
        'UI response must not wait for the long worker frame on software WebGPU');
    }
    report.normal.passed = true;
    log('normal: passed');
    await page.close();
    await closeBrowser();
  }

  // ---------------------------------------------------------------- fallback with worker blocked
  if (scenario === 'all' || scenario === 'fallback') {
    log('fallback: open');
    await launchBrowser();
    const page = await open(true);
    const s = await summary(page);
    assert(counter(s, 'body-worker-failed') >= 1, 'blocked body worker was not reported as failed');
    assert(counter(s, 'body-frame') >= 1 || counter(s, 'first-body') >= 1, 'fallback renderer produced no frame');
    const click = await clickAndWaitForButton(page, 'Cardiovascular', 'Heart');
    const final = await summary(page);
    assert(click.response <= latencyBudget * 2,
      `fallback system click took ${click.response} ms (budget ${latencyBudget * 2} ms)`);
    await page.screenshot({ path: path.join(out, 'fallback.jpg'), type: 'jpeg', quality: 88 });
    log('fallback: clicked', click.response);
    report.fallback = {
      passed: true,
      blockedWorkers: await page.evaluate(() => window.__blockedBodyWorkers || 0),
      workerFailed: counter(final, 'body-worker-failed'),
      localFrames: counter(final, 'body-frame'),
      systemClickMs: click.response,
      longTasks: click.longTasks,
      lagMaxMs: click.lagMax,
    };
    await page.close();
    await closeBrowser();
  }
} catch (error) {
  failed = true;
  report.error = error.stack || String(error);
  if (activePage) {
    try { log('failure state', JSON.stringify(await summary(activePage))); } catch {}
  }
  console.error(error.stack || String(error));
} finally {
  await closeBrowser();
}
report.passed = !failed;
report.finishedAt = new Date().toISOString();
fs.writeFileSync(path.join(out, 'report.json'), JSON.stringify(report, null, 2) + '\n');
console.log(JSON.stringify(report, null, 2));
process.exit(failed ? 1 : 0);
