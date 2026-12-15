// NODE_PATH=<playwright-core parent> node scripts/crop-smoke.cjs <Trunk dist>
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const {chromium} = require("playwright-core");

async function run(browser) {
  const page = await browser.newPage({viewport:{width:1280,height:800},hasTouch:true});
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  await page.route("https://archive.test/**", route => {
    const file = path.join(process.argv[2], new URL(route.request().url()).pathname.slice(1) || "index.html");
    return fs.existsSync(file) ? route.fulfill({path:file}) : route.abort();
  });
  await page.goto("https://archive.test");
  await page.waitForSelector("#ca-crop:enabled");
  const data = await page.evaluate(() => {
    const canvas = document.createElement("canvas");
    const ctx = canvas.getContext("2d");
    ctx.fillStyle = "red";
    ctx.fillRect(0,0,150,150);
    ctx.fillStyle = "blue";
    ctx.fillRect(150,0,150,150);
    return canvas.toDataURL().split(",")[1];
  });
  const load = async name => {
    await page.setInputFiles("#still-input",{name,mimeType:"image/png",buffer:Buffer.from(data,"base64")});
    await page.waitForSelector(`#ca-studio[data-name="${name}"]:enabled`);
  };
  const frame = async cropped => {
    await page.waitForSelector(`#ca-studio[data-width="${cropped ? 150 : 300}"][data-height="150"]`);
    const colors = await page.evaluate(() => {
      const pixels = window.wasmBindings.studio_pixels();
      return [[...pixels.slice(0,4)],[...pixels.slice(-4)],pixels.byteLength];
    });
    assert.deepEqual(colors,[cropped ? [0,0,255,255] : [255,0,0,255],[0,0,255,255],(cropped?150:300)*150*4]);
  };
  await page.click("#ca-inbox");
  await page.check("#library-recovery input");
  await page.click("#inbox-close");
  await load("split.png");
  await frame(false);
  const picture = await page.getAttribute("#ca-studio","data-picture");
  await page.click("#ca-crop");
  const image = await page.locator(".crop-image").boundingBox();
  const corner = await page.locator('[data-corner="nw"]').boundingBox();
  await page.mouse.move(corner.x+corner.width/2,corner.y+corner.height/2);
  await page.mouse.down();
  await page.mouse.move(image.x+image.width/2,image.y,{steps:8});
  await page.mouse.up();
  const resized = await page.locator(".crop-box").boundingBox();
  assert(Math.abs(resized.width-image.width/2)<4,"corner drag selects half the picture");
  await page.click("#crop-cancel");
  await frame(false);
  await page.click("#ca-crop");
  await page.selectOption("#crop-dialog select","1");
  const box = await page.locator(".crop-box").boundingBox();
  await page.mouse.move(box.x+box.width/2,box.y+box.height/2);
  await page.mouse.down();
  await page.mouse.move(image.x+image.width,box.y+box.height/2,{steps:8});
  await page.mouse.up();
  await page.click("#crop-apply");
  await frame(true);
  assert.equal(await page.getAttribute("#ca-studio","data-picture"),picture);
  await page.click("#ca-undo");
  await frame(false);
  await page.click("#ca-redo");
  await frame(true);
  await page.waitForFunction(async()=> (await (await import("/studio/archive.js")).read("draft"))?.crop?.join(",")==="150,0,150,150");
  await page.reload();
  await frame(true);
  await page.click("#ca-adjust");
  await page.click("#ca-focus-controls summary");
  await page.click("#ca-pick-focus");
  await page.locator(".ca-focus-area").waitFor({state:"visible"});
  const bounds = await page.locator(".ca-focus-area").boundingBox();
  assert(Math.abs(bounds.width-bounds.height)<2);
  await page.mouse.click(bounds.x+0.2*bounds.width,bounds.y+0.8*bounds.height);
  await page.waitForFunction(()=>document.querySelector("#ca-studio").dataset.recipe.includes("focus-x=0.2|focus-y=0.8"));
  await frame(true);
  const files = async () => {
    await page.click("#ca-studio");
    await page.click("#studio [aria-label=Files]");
  };
  await files();
  const [download] = await Promise.all([page.waitForEvent("download"),
    page.getByRole("button",{name:"Save project file"}).click()]);
  await page.click("#ca-studio");
  await load("replacement.png");
  await frame(false);
  await files();
  await page.setInputFiles("#controls input[type=file]",{
    name:"split.cosmic",mimeType:"application/octet-stream",buffer:fs.readFileSync(await download.path())
  });
  await frame(true);
  await page.click("#ca-studio");
  await page.setViewportSize({width:375,height:740});
  await page.tap("#ca-crop");
  assert.equal(await page.locator(".crop-image canvas").evaluate(c=>c.width),300);
  assert.equal(await page.locator("#crop-dialog output").textContent(),"150 × 150 px");
  await page.tap("#crop-reset");
  await page.tap("#crop-apply");
  await frame(false);
  assert.deepEqual(errors,[]);
  console.log("Crop, history, replacement, project restore and mobile full frame passed.");
}

(async()=>{
  const browser = await chromium.launch({executablePath:process.env.CHROME,args:["--enable-unsafe-swiftshader"]});
  try { await run(browser); } finally { await browser.close(); }
})().catch(error=>{ console.error(error); process.exitCode=1; });
