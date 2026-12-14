// node scripts/quality-bench.cjs DIST INPUT_DIR OUTPUT_DIR [60|112]
// INPUT_DIR contains stills/01-... through 25 and stills2/26-... through 50.
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const [dist, inputs, out, columns = '112', ...extra] = process.argv.slice(2);
if (!out || extra.length || !['60', '112'].includes(columns)) {
  console.error('Usage: node scripts/quality-bench.cjs DIST INPUT_DIR OUTPUT_DIR [60|112]');
  process.exit(1);
}
const { chromium } = require('playwright-core');
const origin = 'https://ascii.test/';
const recipe = `v5|colour|${columns}|Letters|Chars|Source|false|brightness=0|contrast=1|knob=1|grain=0|strength=0|ink=#242a30|paper=#f4f3e8|shift=0|range=1|mix=0|auto-levels=true|gamma=1|invert=false|texture=0.65|ramp=|directional=false|edge=0|dither=Medium default|shadows=#242a30|midtones=#3fb6af|highlights=#f4f3e8|focus=0|focus-radius=0.3|focus-x=0.5|focus-y=0.5|adaptive=true`;

async function run() {
  const files = require('./quality-sources.json').map(({file,sha256})=>{
    const full=path.join(inputs,file);
    assert.equal(require('node:crypto').createHash('sha256').update(fs.readFileSync(full)).digest('hex'),sha256,file);
    return full;
  });
  assert.equal(files.length,50);
  fs.mkdirSync(out,{recursive:true});
  const browser = await chromium.launch({headless:true, executablePath:process.env.CHROME});
  try {
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror',e => errors.push(e.message));
    await page.route('**/*',route => {
      const url = new URL(route.request().url());
      const file = path.join(dist,url.pathname==='/'?'index.html':url.pathname);
      return url.origin+'/'===origin && fs.existsSync(file) ? route.fulfill({path:file}) : route.abort();
    });
    await page.goto(origin);
    await page.waitForFunction(()=>window.wasmBindings?.studio_render !== undefined);
    for(let i=0;i<100;i++){
      const file=files[i];
      if(file) assert.equal(parseInt(path.basename(file),10),i+1);
      const mime = file && ({'.jpg':'jpeg','.svg':'svg+xml','.png':'png'})[path.extname(file)];
      const src = file && 'data:image/'+mime+';base64,'+fs.readFileSync(file,'base64');
      const result=await page.evaluate(async ({src,i,recipe})=>{
        const c=document.createElement('canvas'), ctx=c.getContext('2d');
        if(src){
          const image=new Image(); image.src=src; await image.decode();
          const scale=Math.min(1,1200/Math.max(image.width,image.height));
          c.width=Math.max(1,Math.round(image.width*scale)); c.height=Math.max(1,Math.round(image.height*scale));
          ctx.drawImage(image,0,0,c.width,c.height);
        }else{
          c.width=960;c.height=640;
          const variant=i%10, kind=Math.floor((i-50)/10);
          ctx.fillStyle='#080808';ctx.fillRect(0,0,960,640);
          ctx.strokeStyle=ctx.fillStyle='#ededed';ctx.lineWidth=3+variant;
          ctx.translate(480,320);
          if(kind===0){
            ctx.rotate(variant*Math.PI/10);
            for(let x=-216;x<=216;x+=54)ctx.fillRect(x,-245,12,490);
          }else if(kind===1){
            for(let r=40;r<300;r+=60){ctx.beginPath();ctx.ellipse(0,0,r*(1+variant/20),r,0,0,Math.PI*2);ctx.stroke();}
          }else if(kind===2){
            ctx.font=(85+variant*12)+'px monospace';ctx.textAlign='center';ctx.fillText('Aa 0&',0,45);
          }else if(kind===3){
            for(let j=0;j<16;j++){const v=variant*12+j*8;ctx.fillStyle='rgb('+v+','+v+','+v+')';ctx.fillRect(j*60-480,-320,60,640);}
          }else{
            let seed=1;
            for(let j=0;j<12000;j++){
              seed=(Math.imul(seed,1664525)+1013904223)>>>0;
              ctx.fillStyle='rgb(255 255 255 / '+((variant+1)/100)+')';
              ctx.fillRect(seed%960-480,(seed>>>12)%640-320,3,3);
            }
            ctx.fillStyle='#bcbcbc';ctx.fillRect(-105,-145,210,290);
          }
        }
        const pixels=ctx.getImageData(0,0,c.width,c.height).data;
        const bytes=window.wasmBindings.studio_render(new Uint8Array(pixels.buffer),c.width,c.height,recipe,1600);
        const png=await new Promise(resolve=>{const reader=new FileReader();reader.onload=()=>resolve(reader.result);reader.readAsDataURL(new Blob([bytes]));});
        return [c.toDataURL(),png].map(url=>url.split(',')[1]);
      },{src,i,recipe});
      const id=String(i+1).padStart(3,'0');
      for(const [j,prefix] of ['source','render'].entries())
        fs.writeFileSync(path.join(out,prefix+'-'+id+'.png'),Buffer.from(result[j],'base64'));
    }
    assert.deepEqual(errors,[]);
    console.log('100 source/render pairs saved');
  } finally {await browser.close();}
}
run().catch(error=>{console.error(error);process.exitCode=1;});
