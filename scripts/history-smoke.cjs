// NODE_PATH=<playwright-core parent> node scripts/history-smoke.cjs <Trunk dist>
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const {chromium} = require("playwright-core");

async function run(browser) {
  const page = await browser.newPage({viewport:{width:1280,height:800},hasTouch:true});
  const errors = [];
  page.on("pageerror",error => errors.push(error.message));
  await page.route("https://archive.test/**",route => {
    const file = path.join(process.argv[2],new URL(route.request().url()).pathname.slice(1) || "index.html");
    return fs.existsSync(file) ? route.fulfill({path:file}) : route.abort();
  });
  await page.goto("https://archive.test");
  await page.waitForSelector("#ca-history:enabled");
  async function load(name) {
    await page.evaluate(name => {
      const api = window.wasmBindings;
      const pixels = new Uint8Array(300*150*4);
      for (let i=0;i<300*150;i++) {
        pixels.set(i%300 < 150 ? [20,20,20,255] : [245,245,245,255],i*4);
      }
      api.studio_apply(api.studio_recipe(0,80),"",name,pixels,300,150);
    },name);
    await page.waitForSelector(`#ca-studio[data-name="${name}"]:enabled`);
  }
  const crop = rect => page.waitForSelector(`#ca-studio[data-crop="${rect}"]`);
  const cards = page.locator("#history-strip button");
  async function open() {
    await page.tap("#ca-history");
    await page.waitForSelector("#history-dialog[open] [aria-current=true]:focus");
  }
  await load("split.png");
  for (const x of [0,150]) {
    await page.evaluate(x => window.wasmBindings.studio_crop(
      +document.getElementById("ca-studio").dataset.picture,x,0,150,150),x);
    await crop(`${x},0,150,150`);
  }
  await open();
  assert.equal(await cards.count(),3);
  async function thumbnails() {
    await page.waitForFunction(() => [...document.querySelectorAll("#history-strip img")].every(img => img.naturalWidth));
    return cards.locator("img").evaluateAll(images => images.map(img => {
      const canvas = document.createElement("canvas");
      canvas.width = img.naturalWidth;
      canvas.height = img.naturalHeight;
      canvas.getContext("2d").drawImage(img,0,0);
      return canvas.toDataURL();
    }));
  }
  const images = await thumbnails();
  assert.notEqual(images[1],images[2],"opposite crops must render different pixels");
  await cards.first().click();
  await crop("");
  await open();
  assert.deepEqual(await thumbnails(),images,"reopening must preserve each crop's pixels");
  assert.match(await cards.last().innerText(),/Redo/);
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await crop("150,0,150,150");
  await page.click("#ca-undo");
  await crop("0,0,150,150");
  await page.click("#ca-redo");
  await crop("150,0,150,150");
  await page.keyboard.press("Control+z");
  await crop("0,0,150,150");
  await page.setViewportSize({width:320,height:680});
  assert(await page.locator(".ca-tools").evaluate(el => el.scrollWidth <= el.clientWidth));
  await open();
  assert.match(await cards.first().innerText(),/Undo/);
  assert.match(await cards.nth(1).innerText(),/Current/);
  assert(await page.locator("#history-dialog").evaluate(el => el.getBoundingClientRect().right <= innerWidth));
  await page.keyboard.press("Escape");
  await page.waitForSelector("#ca-history:focus");
  await page.keyboard.press("2");
  await page.waitForSelector("#ca-redo:disabled");
  await open();
  assert.equal(await cards.count(),3);
  assert.doesNotMatch(await page.innerText("#history-strip"),/Redo/);
  await cards.first().tap();
  await crop("");
  await load("another.png");
  await open();
  assert.equal(await cards.count(),1);
  assert(await page.isDisabled("#ca-undo") && await page.isDisabled("#ca-redo"));
  await page.keyboard.press("Escape");
  // Five source pixels per sample. Alternating lines should average to flat grey.
  await page.setViewportSize({width:1280,height:800});
  async function sample(name,grey) {
    await page.evaluate(({name,grey}) => {
      const api = window.wasmBindings;
      const pixels = new Uint8Array(1920*200*4);
      for (let i=0;i<pixels.length;i+=4) {
        const v = grey ?? (i/4 % 2)*255;
        pixels.set([v,v,v,255],i);
      }
      api.studio_apply(api.studio_recipe(0,80),"",name,pixels,1920,200);
    },{name,grey});
    await page.waitForSelector(`#ca-studio[data-name="${name}"]:enabled`);
    await open();
    const [image] = await thumbnails();
    await page.keyboard.press("Escape");
    return image;
  }
  const lines = await sample("lines.png");
  assert(lines !== await sample("black.png",0),"replacing a picture must discard cached previews");
  assert(lines === await sample("flat.png",128),"fine stripes should resolve to grey");
  await page.click("#ca-studio");
  await page.waitForSelector("#studio:not([hidden])");
  assert(await page.isHidden("#ca-history"));
  assert.deepEqual(errors,[]);
  console.log("Visual history, crops, branching, replacement, keyboard and touch passed.");
}

(async()=>{
  const browser = await chromium.launch({executablePath:process.env.CHROME,args:["--enable-unsafe-swiftshader"]});
  try { await run(browser); } finally { await browser.close(); }
})().catch(error=>{ console.error(error); process.exitCode=1; });
