// NODE_PATH=<dir containing playwright-core> node scripts/brush-smoke.cjs <dist>
const assert = require("node:assert/strict");
const smoke = require("./auto-adjust-smoke.cjs");

async function check(page, mobile) {
  const activate = selector => mobile ? page.tap(selector) : page.click(selector);
  const recipe = () => page.getAttribute("#ca-studio", "data-recipe");
  const applied = value => page.waitForFunction(expected =>
    document.querySelector("#ca-studio").dataset.recipe === expected, value);
  const png = await page.evaluate(() => {
    const canvas = document.createElement("canvas");
    canvas.width = 128;
    canvas.height = 64;
    const ctx = canvas.getContext("2d");
    for (let y = 0; y < 64; y++) for (let x = 0; x < 128; x++) {
      ctx.fillStyle = (x + y) % 2 ? "white" : "black";
      ctx.fillRect(x, y, 1, 1);
    }
    return canvas.toDataURL().split(",")[1];
  });
  await page.setInputFiles("#still-input", {name:"private.png", mimeType:"image/png", buffer:Buffer.from(png, "base64")});
  await page.waitForSelector('#ca-studio[data-name="private.png"]:enabled', {state:"attached"});
  await page.evaluate(() => window.wasmBindings.studio_crop(+document.querySelector("#ca-studio").dataset.picture, 32, 0, 64, 64));
  await page.waitForSelector('#ca-studio[data-width="64"]', {state:"attached"});
  if (!mobile) await activate('[data-glyph="colour"]');
  await page.fill("#ca-columns-number", "64");
  await page.press("#ca-columns-number", "Enter");
  await page.waitForFunction(() => document.querySelector("#ca-studio").dataset.recipe.split("|")[2] === "64");
  const base = await recipe();
  const open = async () => {
    await activate("#ca-adjust");
    if (!await page.locator("#ca-focus-controls[open]").count()) await activate("#ca-focus-controls summary");
    await activate("#ca-brush-focus");
    await page.waitForSelector(".ca-focus-area");
  };
  await open();
  const area = page.locator(".ca-focus-area");
  const cdp = await page.context().newCDPSession(page);
  async function stroke(y) {
    const before = await recipe();
    const r = await area.boundingBox();
    const point = x => ({x:r.x + r.width * x, y:r.y + r.height * y});
    if (mobile) {
      const send = (type, ...touchPoints) => cdp.send("Input.dispatchTouchEvent", {type, touchPoints});
      await send("touchStart", point(.2));
      await send("touchMove", point(.8));
      await send("touchEnd");
    } else {
      await page.mouse.move(point(.2).x, point(.2).y);
      await page.mouse.down();
      await page.mouse.move(point(.8).x, point(.8).y, {steps:12});
      assert(await area.locator("i").isVisible());
      assert.equal(await recipe(), before);
      await page.mouse.up();
    }
    await page.waitForFunction(old => {
      const next = document.querySelector("#ca-studio").dataset.recipe;
      return next !== old && next.includes("|brush=");
    }, before);
    return recipe();
  }
  const one = await stroke(.25);
  const two = await stroke(.75);
  await activate("#ca-focus-picker button[autofocus]");
  await area.waitFor({state:"hidden"});
  for (const [button, expected] of [["undo", one], ["undo", base], ["redo", one], ["redo", two]]) {
    await activate("#ca-" + button);
    await applied(expected);
  }
  await open();
  await activate("#ca-focus-picker button[type=button]");
  await applied(base);
  await page.keyboard.press("Escape");
  await area.waitFor({state:"hidden"});
  await activate("#ca-undo");
  await applied(two);
  if (mobile) return;

  const result = await page.evaluate(async ([base, one, two]) => {
    const api = window.wasmBindings;
    const {pack, unpack} = await import("/studio/files.js");
    const {fragment, readLook} = await import("/studio/look-format.js");
    const link = fragment(two);
    const source = {name:"private.png", w:128, h:64, pixels:new Blob([api.studio_original()])};
    const file = pack({source, recipe:two, layout:{}, crop:[32, 0, 64, 64]}, false);
    const restored = await unpack(file, {}, api.studio_canonical);
    async function exportPixels(recipe) {
      const png = api.studio_export(api.studio_pixels(), 64, 64, recipe, 0, 256, 256, false, false);
      const bitmap = await createImageBitmap(new Blob([png], {type:"image/png"}));
      const ctx = new OffscreenCanvas(256, 256).getContext("2d");
      ctx.drawImage(bitmap, 0, 0);
      bitmap.close();
      return ctx.getImageData(0, 0, 256, 256).data;
    }
    const [original, first, both] = await Promise.all([base, one, restored.recipe].map(exportPixels));
    function changed(data, y) {
      for (let row = y - 8; row < y + 8; row++) {
        const start = (row * 256 + 120) * 4;
        for (let i = start; i < start + 64; i++) if (data[i] !== original[i]) return true;
      }
      return false;
    }
    return {
      shared:link.length <= 4096 && !link.includes(source.name) && readLook(link, api.studio_canonical) === two,
      restored:restored.recipe === two, crop:restored.crop,
      first:[64, 192].map(y => changed(first, y)),
      both:[64, 128, 192].map(y => changed(both, y))
    };
  }, [base, one, two]);
  assert.deepEqual(result, {shared:true, restored:true, crop:[32, 0, 64, 64], first:[false,true], both:[false,true,false]});
}

(async () => {
  await smoke(page => check(page, false));
  await smoke(page => check(page, true), {viewport:{width:390,height:844}, deviceScaleFactor:3, hasTouch:true, isMobile:true});
  console.log("Focus brush mouse, touch, history, crop, saved look and exported PNG pixels passed.");
})().catch(error => { console.error(error); process.exitCode = 1; });
