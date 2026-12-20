// Production imaging sweep. Rune mirrors its canvas controls as transparent DOM
// nodes; use their live bounds for pointer input, not synthetic DOM clicks.
import fs from 'node:fs';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { parseArgs } from 'node:util';

const { values: opt } = parseArgs({ options: {
  ...Object.fromEntries(['url', 'out', 'width', 'height', 'timeout'].map(k => [k, { type: 'string' }])),
  list: { type: 'boolean' }, help: { type: 'boolean' }, resume:{type:'boolean'},
} });
if (opt.help) {
  console.log(`node scripts/imaging.mjs [--url http://localhost:5199/] [--out .tmp/imaging]
  --width 1200 --height 840 --timeout 60000
  --list   print expected studies from the local Rust catalogs without launching
  --resume retain matching verified captures and retry remaining studies
Set PLAYWRIGHT_CORE and CHROME as for scripts/review.mjs.`);
  process.exit(0);
}
const url = opt.url ?? 'http://localhost:5199/';
const out = opt.out ?? '.tmp/imaging';
const file = path.join(out, 'manifest.json');
const viewport = { width: Number(opt.width ?? 1200), height: Number(opt.height ?? 840) };
const timeout = Number(opt.timeout ?? 60000);
const source = name => fs.readFileSync(new URL(`../crates/oculum/src/body/${name}.rs`, import.meta.url), 'utf8');

// Keep expected labels independent of what the served bundle happens to expose.
const ct = [...source('volumes/points').matchAll(/title:\s*"([^"]+)"/g)]
  .map(([, title]) => ({ title, label: `CT · ${title} ▾` }));
const mri = [...source('scans').matchAll(/name:\s*"([^"]+)"[^}]*?landmarks:\s*&\[\s*\("([^"]+)"/g)]
  .map(([, title, landmark]) => ({ title, label: `MRI · ${landmark}` }));
const xray = [...source('radiograph/collection').matchAll(/region:\s*"([^"]+)",\s*projection:\s*"([^"]+)",\s*file:\s*"([^"]+)"/g)]
  .map(([, region, projection, id]) => ({
    region, projection, title: `${region} ${projection}`,
    label: id === 'lumbar' ? 'Lumbar · Lateral' :
      `${['flexion', 'extension'].includes(id) ? 'Cervical' : region} · ${projection}`,
  }));
const plates = [...source('archive/catalog').matchAll(/plate!\(\s*(\d+),\s*"([^"]+)",\s*"([^"]+)"/g)]
  .map(([, number, region, title]) => ({ number, title, label: `${region.toUpperCase()} / FIG. ${number}` }));
const groups = { ct, mri, xray, plates };
const scenes = Object.entries(groups).flatMap(([group, entries]) =>
  entries.map((entry, index) => ({ group, index, ...entry, status: 'pending' })));
const counts = Object.fromEntries(Object.entries(groups).map(([k, v]) => [k, v.length]));
if (ct.length !== 13 || mri.length !== 3 || xray.length !== 11 || plates.length !== 48) {
  throw Error(`Check imaging catalog coverage: ${JSON.stringify(counts)}`);
}
if (opt.list) {
  console.log(JSON.stringify({ counts, scenes }, null, 2));
  process.exit(0);
}

fs.mkdirSync(out, { recursive: true });
if(opt.resume && fs.existsSync(file)){
  const prior=JSON.parse(fs.readFileSync(file,'utf8'));
  if(prior.url!==url || prior.viewport.width!==viewport.width || prior.viewport.height!==viewport.height)
    throw Error('Cannot reuse a different viewport or deployment');
  for(const scene of scenes){
    const saved=prior.scenes.find(r=>r.group===scene.group && r.index===scene.index && r.title===scene.title);
    if(saved?.status==='passed' && saved.screenshot && fs.existsSync(path.join(out,saved.screenshot))
       && createHash('sha256').update(fs.readFileSync(path.join(out,saved.screenshot))).digest('hex')===saved.sha256)
      Object.assign(scene,saved);
  }
}
const errors = [];
function save() {
  const failed = scenes.filter(s => s.status === 'failed').map(s => `${s.group}/${s.index}`);
  const passed = scenes.filter(s => s.status === 'passed').length;
  const pending = scenes.length - passed - failed.length;
  const report = { url, viewport, counts, passed, pending, failed, errors, scenes };
  fs.writeFileSync(file + '.tmp', JSON.stringify(report, null, 2) + '\n');
  fs.renameSync(file + '.tmp', file);
  return report;
}

let browser, page;
async function open() {
  const home = process.env.HOME;
  const { chromium } = await import(process.env.PLAYWRIGHT_CORE ??
    `${home}/.bun/install/cache/playwright-core@1.66.0@@@1/index.mjs`);
  browser = await chromium.launch({
    executablePath: process.env.CHROME ??
      `${home}/.cache/puppeteer/chrome/linux-159.0.8154.107/chrome-linux64/chrome`,
    args: ['--no-sandbox', '--disable-dev-shm-usage', '--disable-gpu-watchdog', '--enable-unsafe-webgpu',
      '--enable-unsafe-swiftshader', '--enable-features=Vulkan', '--use-vulkan=swiftshader',
      '--use-angle=vulkan', '--disable-background-timer-throttling', '--disable-renderer-backgrounding'],
  });
  page = await browser.newPage({ viewport, deviceScaleFactor: 1, serviceWorkers: 'block' });
  await page.route('**/version.json*', route => route.fulfill({ json:{build:'capture'} }));
  page.setDefaultTimeout(timeout);
  page.on('pageerror', e => errors.push(e.message.slice(0, 500)));
  await page.goto(url, { waitUntil: 'domcontentloaded' });
  await page.locator('#boot').waitFor({ state: 'detached',timeout:90000 }).catch(async e=>{
    const boot=await page.locator('#boot').innerText({timeout:2000}).catch(()=>'');
    throw Error(`${e.message.slice(0,100)} ${boot.slice(-240)}`);
  });
}

const text = label => page.getByText(label, { exact: true }).first();
const button = name => page.getByRole('button', { name, exact: true }).first();
async function click(target) {
  const locator = typeof target === 'string' ? button(target) : target;
  const box = await locator.boundingBox();
  if (!box) throw Error(`Missing bounds: ${locator}`);
  const x = box.x + box.width / 2, y = box.y + box.height / 2;
  if (x < 0 || y < 0 || x >= viewport.width || y >= viewport.height) {
    throw Error(`Offscreen control: ${locator} at ${x}, ${y}`);
  }
  await page.mouse.click(x, y);
}

const menus = {ct:'CT',mri:'MRI',xray:'Chest X-ray'};
async function enter(group) {
  if (await button('← Index').isVisible()) {
    await click('← Index');
    await button('← Explore').waitFor();
  }
  if (await button('← Explore').isVisible()) {
    await click('← Explore');
    await button('Imaging').waitFor();
  }
  if(group==='plates'){
    await click('Other');
    await click("Dissection · historical atlas");
    await button('← Explore').waitFor();
    return;
  }
  if(!await button('CT').isVisible()) await click('Imaging');
  await click(menus[group]);
}

async function select({ group, index, title, region, projection, number },start) {
  if (group === 'ct') {
    await click(button(/^CT · .*▾$/));
    await text('CHOOSE A CT STUDY').waitFor();
    await click(page.getByText(title).first());
  } else if (group === 'mri') {
    await click(title);
  } else if (group === 'xray') {
    if(start) {
      await click(region);
      if(xray.find(x=>x.region===region).projection!==projection) await click(projection);
    }else await click(xray[index - 1].region === region ? projection : region);
  } else if (group === 'plates') {
    if (start) {
      await click(page.getByText(new RegExp(`FIG\\. ${plates[0].number}\\b`)).first());
      for(let j=0;j<Math.min(index,plates.length-index);j++){
        await click(index>plates.length/2?'←':'→');
        await text(`${index>plates.length/2?plates.length-j:j+2} / ${plates.length}`).waitFor();
      }
    }
    else await click('→');
    await text(`${index + 1} / ${plates.length}`).waitFor();
    await text(title).waitFor();
  }
}

// Decode the actual screenshot: WebGPU canvas readback can be empty after
// presentation. Restrict measurement to the main image, excluding UI and notes.
function measure({ png, group }) {
  return createImageBitmap(new Blob([png], { type: 'image/png' })).then(bitmap => {
    const { width: w, height: h } = bitmap;
    let width, height, top;
    if (group === 'ct' || group === 'mri') {
      const mr = group === 'mri';
      width = w >= 730 ? w - 302 : w - 24;
      height = w >= 730 ? h - (mr ? 236 : 186) :
        mr ? Math.min(h - 304, width * 1.25) : Math.min(h * 0.43, width * 1.2);
      if (width >= (mr ? 650 : 680) && height >= (mr ? 350 : 360)) {
        width -= Math.min(width * (mr ? 0.31 : 0.3), 330) + 8;
      }
      top = mr ? 130 : 92;
    } else {
      const plate = group === 'plates';
      const side = w >= (plate ? 720 : 730);
      width = w - 24 - (side ? Math.min(w * 0.34, plate ? 340 : 328) + 16 : 0);
      height = (h - 62) * (side ? 1 : plate ? 0.57 : 0.52) - (plate ? 44 : 0);
      top = 52;
    }
    const ctx = new OffscreenCanvas(192, 192).getContext('2d');
    ctx.drawImage(bitmap, 12 + width * 0.15, top + height * 0.15,
      width * 0.7, height * 0.7, 0, 0, 192, 192);
    bitmap.close();
    const pixels = ctx.getImageData(0, 0, 192, 192).data;
    const bins = new Uint32Array(256);
    let edges = 0;
    for (let i = 0; i < pixels.length; i += 4) {
      bins[pixels[i + 1]]++;
      if (i % (192 * 4) && Math.abs(pixels[i + 1] - pixels[i - 3]) > 5) edges++;
    }
    return { varied: 192 ** 2 - Math.max(...bins), edges, pixels };
  });
}

const hash = data => createHash('sha256').update(data).digest('hex');
const seen = new Set(scenes.flatMap(s=>s.status==='passed' && s.stats ? [s.stats.imageHash]:[]));
async function capture(scene) {
  const { group, label } = scene;
  let observed=text(label);
  if(group==='ct') {
    observed=button(label);
    await page.getByRole('slider',{name:'Slice',exact:true}).first().waitFor();
  } else if(group==='mri') {
    observed=text(`${scene.title} MRI`);
    await page.getByRole('slider',{name:'MRI slice'}).first().waitFor();
  } else if(group==='xray'){
    const caption=scene.title==='Chest PA'?'Chest radiograph, posteroanterior view':
        scene.label.startsWith('Lumbar')?'Lumbar spine, lateral view':
        scene.label.startsWith('Cervical')?`Cervical spine, ${scene.projection.toLowerCase()}`:
        `${scene.region} radiograph, ${scene.projection} view`;
    observed=text(caption);
  }
  await observed.waitFor();
  await page.evaluate(() => new Promise(resolve =>
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
  const deadline = Date.now() + timeout;
  do {
    const png = await page.screenshot();
    const { varied, edges, pixels } = await page.evaluate(measure, { png: new Uint8Array(png), group });
    const imageHash = hash(pixels);
    scene.stats = { varied, edges, imageHash };
    if (varied > 1800 && edges > 400 && !seen.has(imageHash)) {
      scene.observed = group==='ct'?await observed.getAttribute('aria-label')||await observed.innerText():(await observed.innerText()).replace(/\s+/g, ' ').trim();
      if (!scene.observed) throw Error(`Missing study label: ${label}`);
      seen.add(imageHash);
      return png;
    }
    await page.waitForTimeout(150);
  } while (Date.now() < deadline);
  throw Error(`Blank or repeated image: ${JSON.stringify(scene.stats)}`);
}

save();
try {
  await open();
  let last;
  for (const scene of scenes) {
    if(scene.status==='passed')continue;
    const first=!last || last.group!==scene.group || last.index!==scene.index-1;
    const { group, index, title } = scene;
    const start = Date.now();
    let png;
    try {
      if(!page) await open();
      if (first) await enter(group);
      await select(scene,first);
      png = await capture(scene);
      scene.status = 'passed';
      last=scene;
    } catch (e) {
      scene.status = 'failed';
      scene.error = e.message.slice(0, 600);
      png = await page.screenshot({ timeout: 5000 }).catch(() => null);
      // Re-enter through the menu after a failed transfer or a lost context.
      last=null;
      await browser?.close().catch(()=>{});
      page=null;
    }
    if (png) {
      const slug = title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
      scene.screenshot = `${group}-${String(index).padStart(2, '0')}-${slug}.png`;
      fs.writeFileSync(path.join(out, scene.screenshot), png);
      scene.sha256 = hash(png);
    }
    scene.ms = Date.now() - start;
    save();
    console.log(`${group}/${index} ${title}: ${scene.error ?? scene.status} (${scene.ms} ms)`);
  }
} catch (e) {
  errors.push(e.message.slice(0, 600));
} finally {
  await browser?.close();
  const { passed, pending, failed } = save();
  console.log(`${file}: ${passed} passed, ${pending} pending, ${failed.length} failed`, failed);
  if (errors.length) console.error(errors);
  if (failed.length || pending || errors.length) process.exitCode = 1;
}
