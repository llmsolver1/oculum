// Release QA: navigate Rune's actual pointer targets and save each teaching plate.
import fs from 'node:fs';
import path from 'node:path';
import { createHash } from 'node:crypto';
const out = process.argv[2] || '.tmp/illustrations';
const { chromium } = await import(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const browser = await chromium.launch({
  executablePath: process.env.CHROME,
  args: ['--disable-dev-shm-usage','--disable-gpu-watchdog','--enable-unsafe-webgpu','--enable-unsafe-swiftshader',
    '--enable-features=Vulkan','--use-vulkan=swiftshader','--use-angle=vulkan',
    '--disable-background-timer-throttling','--disable-renderer-backgrounding'],
});
const pages = name => JSON.parse(fs.readFileSync(`crates/oculum/src/body/micro/${name}.rs`,'utf8')
  .split('= &[')[1].split('];')[0].replace(/^/,'[').replace(/,\s*$/,'') + ']');
const groups = [
  ['Tooth structure',pages('detail').slice(0,2)],['Heart',pages('detail').slice(2)],
  ['Ear and hearing',pages('ear')],['Lobule and alveolus',pages('lung')],
  ['Intestinal wall',pages('digestive').slice(0,4)],['Hepatic lobule',pages('digestive').slice(4)],
  ['Kidney structure',pages('kidney')]
];
const results = [];
fs.mkdirSync(out,{recursive:true});
try {
  const page=await browser.newPage({viewport:{width:1024,height:740},serviceWorkers:'block'});
  const cdp=await page.context().newCDPSession(page);
  await page.route('**/version.json*',route=>route.abort());
  page.on('pageerror',err=>console.error(err.message.slice(0,200)));
  page.setDefaultTimeout(90000);
  await page.goto(process.env.OCULUM_URL || 'http://localhost:5199/');
  await page.locator('#boot').waitFor({state:'detached'});
  async function click(name){
    const locator=page.getByRole('button',{name,exact:true}).first();
    await locator.waitFor();
    const r=await locator.boundingBox();
    if(!r || r.y<0 || r.y+r.height>740) throw Error(`Offscreen control: ${name}`);
    await page.mouse.click(r.x+r.width/2,r.y+r.height/2);
  }
  await click('Other');await click('Illustrated sections');
  for(const [group,sections] of groups){
    if(results.length) await click(group);
    for (const [i,title] of sections.entries()){
      if(i) await click('Next section');
      await page.getByText(title,{exact:true}).first().waitFor();
      await click('Pause');
      await page.getByRole('button',{name:'Play',exact:true}).first().waitFor();
      await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r()))));
      const screenshot=path.join(out,`${String(results.length+1).padStart(2,'0')}.jpg`);
      const {data}=await cdp.send('Page.captureScreenshot',{format:'jpeg',quality:92,fromSurface:false});
      const bytes=Buffer.from(data,'base64');
      fs.writeFileSync(screenshot,bytes);
      const sha256=createHash('sha256').update(bytes).digest('hex');
      const status=bytes.length>10000 && !results.some(r=>r.sha256===sha256)?'passed':'failed';
      results.push({title,group,screenshot,status,sha256});
      fs.writeFileSync(path.join(out,'results.json'),JSON.stringify(results,null,2));
    }
  }
  console.log(results.length,'illustrations;',results.filter(s=>s.status!=='passed').length,'failures');
  if(results.length!==40 || results.some(s=>s.status!=='passed')) process.exitCode=1;
} finally { await browser.close(); }
