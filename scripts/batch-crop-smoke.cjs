// NODE_PATH=<playwright-core parent> node scripts/batch-crop-smoke.cjs <Trunk dist>
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const {execFileSync} = require("node:child_process");
const {chromium} = require("playwright-core");

async function run(browser) {
  const page = await browser.newPage({viewport:{width:1280,height:900}});
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  await page.route("https://archive.test/**", route => {
    const file = path.join(process.argv[2], new URL(route.request().url()).pathname.slice(1) || "index.html");
    return fs.existsSync(file) ? route.fulfill({path:file}) : route.abort();
  });
  await page.goto("https://archive.test");
  await page.waitForSelector("#ca-studio[data-recipe]:enabled");
  const library = () => page.click("#ca-inbox");
  const names = ["left.png","large.png","whole.png"];
  const photos = await page.evaluate(() => [480,4096,640].map(width => {
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = width / 2;
    const ctx = canvas.getContext("2d");
    ctx.fillStyle = "orange";
    ctx.fillRect(0,0,width,width/2);
    ctx.fillStyle = "navy";
    ctx.fillRect(width/2,0,width/2,width/2);
    ctx.fillStyle = "white";
    for (let x = 0; x < width; x += 17) ctx.fillRect(x,x/5,7,width/6);
    return canvas.toDataURL().split(",")[1];
  }));
  await library();
  await page.setInputFiles("#inbox-files", photos.map((data,i) => ({
    name:names[i],mimeType:"image/png",buffer:Buffer.from(data,"base64"),
  })));
  await page.locator("#inbox-sheet [data-state=ready]").nth(2).waitFor();
  const waitCrop = rect => page.waitForFunction(value =>
    document.querySelector("#ca-studio").dataset.crop === value, rect.join(","));
  const edit = async i => {
    await page.selectOption("#inbox-style","");
    await page.getByRole("button",{name:"Edit "+names[i],exact:true}).click();
    await page.waitForSelector(`#ca-studio[data-name="${names[i]}"]:enabled`);
  };
  const crop = async rect => {
    await page.evaluate(rect => window.wasmBindings.studio_crop(
      +document.querySelector("#ca-studio").dataset.picture,...rect), rect);
    await waitCrop(rect);
  };
  const left = [23,10,180,210], right = [1100,120,800,540];
  await edit(0);
  const adaptive = await page.getAttribute("#ca-studio","data-recipe");
  assert.match(adaptive,/^v5\|.*adaptive=true/);
  await page.click("#ca-adjust");
  await page.fill("#ca-recipe-name","From another picture");
  await page.press("#ca-recipe-name","Enter");
  await page.getByRole("button",{name:"Apply From another picture",exact:true}).waitFor();
  await page.keyboard.press("Escape");
  await crop(left);
  await library();
  await edit(2);
  await crop(left);
  await page.click("#ca-undo");
  await waitCrop([]);
  await library();
  await edit(0);
  await waitCrop(left);
  await library();
  await edit(1);
  await crop(right);
  await library();
  await check([left,right,null],adaptive);
  await page.check("#library-recovery input");
  const saved = () => page.waitForSelector("#ca-studio[data-saved]",{state:"attached"});
  await saved();
  await edit(0);
  await waitCrop(left);
  await saved();
  await library();

  async function check(rects,look) {
    await page.click("#inbox-select");
    await page.click("#inbox-select-all");
    await page.selectOption("#inbox-style",look ? "cosmic.named-recipe.From another picture" : "3");
    const recipe = look || await page.evaluate(() =>
      window.wasmBindings.studio_recipe(3,document.querySelector("#ca-columns").valueAsNumber));
    await page.waitForFunction(recipe => {
      const cards = document.querySelectorAll("#inbox-sheet [data-drawn]");
      return cards.length === 3 && [...cards].every(card => card.dataset.drawn === recipe);
    },recipe);
    const hashes = await page.evaluate(async ({names,rects,recipe}) => {
      const api = window.wasmBindings;
      const records = await new Promise((resolve,reject) => {
        const db = indexedDB.open("cosmic-inbox");
        db.onsuccess = () => {
          const request = db.result.transaction("pictures").objectStore("pictures").getAll();
          request.onsuccess = () => resolve(request.result);
          request.onerror = () => reject(request.error);
          db.result.close();
        };
      });
      const hashes = {};
      for (const card of document.querySelectorAll("#inbox-sheet [data-drawn]")) {
        const {name,blob} = records.find(item => item.id === card.dataset.id);
        const image = await createImageBitmap(blob);
        const [x,y,w,h] = rects[names.indexOf(name)] || [0,0,image.width,image.height];
        const canvas = document.createElement("canvas");
        canvas.width = w;
        canvas.height = h;
        const ctx = canvas.getContext("2d");
        ctx.drawImage(image,x,y,w,h,0,0,w,h);
        image.close();
        const pixels = new Uint8Array(ctx.getImageData(0,0,w,h).data.buffer);
        const render = side => api.studio_render(pixels,w,h,recipe,side);
        const preview = await createImageBitmap(new Blob([render(640)],{type:"image/png"}));
        canvas.width = preview.width;
        canvas.height = preview.height;
        ctx.drawImage(preview,0,0);
        preview.close();
        if (canvas.toDataURL() !== card.querySelector("canvas").toDataURL())
          throw Error("Wrong selected preview for "+name);
        const hash = await crypto.subtle.digest("SHA-256",render(3200));
        hashes[name] = Array.from(new Uint8Array(hash), b => b.toString(16).padStart(2,"0")).join("");
      }
      return hashes;
    }, {names,rects,recipe});
    assert.equal(Object.keys(hashes).length,3);
    const download = page.waitForEvent("download");
    await page.click("#inbox-export");
    const file = await download;
    const actual = execFileSync("python3", ["-c", `
import hashlib, json, sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as archive:
    assert len(archive.namelist()) == 3
    print(json.dumps({name[4:]: hashlib.sha256(archive.read(name)).hexdigest() for name in archive.namelist()}))
`, await file.path()]);
    assert.deepEqual(JSON.parse(actual),hashes);
    await page.click("#inbox-select");
  }

  await page.reload();
  await waitCrop(left);
  await library();
  await check([left,right,null]);
  await edit(0);
  await waitCrop(left);
  await page.click("#ca-crop");
  await page.click("#crop-reset");
  await page.click("#crop-apply");
  await waitCrop([]);
  await library();
  await check([null,right,null]);
  assert.deepEqual(errors,[]);
  console.log("Mixed Library crop previews and ZIPs passed after undo, reload and full frame.");
}

(async () => {
  const browser = await chromium.launch({headless:true, executablePath:process.env.CHROME, args:["--enable-unsafe-swiftshader"]});
  try { await run(browser); } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
