// NODE_PATH=<dir containing playwright-core> node scripts/place-focus-smoke.cjs <dist>
const assert = require("node:assert/strict");
const smoke = require("./auto-adjust-smoke.cjs");

async function check(page, mobile) {
  const activate = selector => mobile ? page.tap(selector) : page.click(selector);
  const point = (x, y) => mobile ? page.touchscreen.tap(x, y) : page.mouse.click(x, y);
  const area = page.locator(".ca-focus-area");
  const recipe = () => page.getAttribute("#ca-studio", "data-recipe");
  const applied = value => page.waitForFunction(expected =>
    document.querySelector("#ca-studio").dataset.recipe === expected, value);
  const pick = async () => {
    await activate("#ca-adjust");
    if (!await page.locator("#ca-focus-controls[open]").count()) await activate("#ca-focus-controls summary");
    await activate("#ca-pick-focus");
    await area.waitFor();
  };
  const placed = async (x, y) => {
    await area.waitFor({state:"hidden"});
    await page.waitForFunction(([x, y]) =>
      Math.abs(document.querySelector("#ca-focus-x").valueAsNumber - x) < 0.015 &&
      Math.abs(document.querySelector("#ca-focus-y").valueAsNumber - y) < 0.015 &&
      document.querySelector("#ca-focus").valueAsNumber > 0, [x, y]);
  };

  const png = await page.evaluate(() => {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 128;
    const ctx = canvas.getContext("2d");
    ctx.fillStyle = "white";
    ctx.fillRect(0, 0, 128, 128);
    return canvas.toDataURL().split(",")[1];
  });
  await page.setInputFiles("#still-input", {name:"square.png", mimeType:"image/png", buffer:Buffer.from(png, "base64")});
  await page.waitForSelector('#ca-studio[data-name="square.png"]:enabled', {state:"attached"});
  // Use solid cells so a scanline through a gap between letters cannot miss the square.
  await activate('[data-glyph="colour"]');
  await page.waitForFunction(() => document.querySelector("#ca-studio").dataset.recipe.includes("|Blocks|Shaded|"));
  await page.fill("#ca-columns-number", "80");
  await page.press("#ca-columns-number", "Enter");
  await page.waitForFunction(() => document.querySelector("#ca-studio").dataset.recipe.includes("|80|"));
  const original = await recipe();
  // Measure the rendered square independently of the picker and device scale.
  const screenshot = await page.screenshot({scale:"css"});
  const rendered = await page.evaluate(async data => {
    const image = await createImageBitmap(await (await fetch("data:image/png;base64,"+data)).blob());
    const ctx = new OffscreenCanvas(image.width, image.height).getContext("2d");
    ctx.drawImage(image, 0, 0);
    image.close();
    const box = document.querySelector("#the_canvas_id").getBoundingClientRect();
    const y = Math.floor(box.y + box.height / 2);
    const row = ctx.getImageData(0,y,innerWidth,1).data;
    const lit = [...Array(innerWidth).keys()].filter(x => row[x*4] > 150);
    return {left:lit[0], width:lit.at(-1)-lit[0]+1};
  }, screenshot.toString("base64"));
  assert(rendered.width > 0);
  await pick();
  await activate("#ca-focus-picker button");
  await area.waitFor({state:"hidden"});
  await applied(original);
  await pick();
  // The phone drawer temporarily shrinks the stage. Wait for the square to fit again.
  await page.waitForFunction(rendered => {
    const r = document.querySelector(".ca-focus-area").getBoundingClientRect();
    return Math.abs(r.width - r.height) < 2 && Math.abs(r.width-rendered.width) < 2 && Math.abs(r.x-rendered.left) < 2;
  }, rendered);
  const fit = await area.boundingBox();
  const cx = fit.x + fit.width / 2, cy = fit.y + fit.height / 2;
  await point(fit.x - 8, cy);
  assert(await area.isVisible());
  await point(cx + fit.width / 4, cy - fit.height / 4);
  await placed(0.75, 0.25);
  const focused = await recipe();
  await activate("#ca-undo");
  await applied(original);
  await activate("#ca-redo");
  await applied(focused);
  if (mobile) return;

  await page.click('button[name=zoom][value=in]');
  await page.waitForFunction(() => document.querySelector("#ca-fit").textContent === "150%");
  await page.mouse.move(cx, cy);
  await page.mouse.down();
  const frame = () => page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await frame();
  await page.mouse.move(cx, cy + 60, {steps:6});
  await frame();
  await page.mouse.up();
  await pick();
  await page.keyboard.press("Escape");
  await area.waitFor({state:"hidden"});
  await applied(focused);
  await pick();
  await point(cx, cy - fit.height * 0.15 + 60);
  await placed(0.5, 0.4);
  assert.equal(await page.textContent("#ca-fit"), "150%");
  await page.click("#ca-undo");
  await applied(focused);
}

(async () => {
  await smoke(page => check(page, false));
  await smoke(page => check(page, true), {
    viewport:{width:390,height:844}, deviceScaleFactor:3, hasTouch:true, isMobile:true
  });
  console.log("Mouse and touch Focus placement, padding, cancel, zoom, pan and undo passed.");
})().catch(error => { console.error(error); process.exitCode = 1; });
