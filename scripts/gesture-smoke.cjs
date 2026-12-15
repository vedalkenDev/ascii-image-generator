// NODE_PATH=<playwright-core parent> CHROME=<executable> node scripts/gesture-smoke.cjs <Trunk dist>
const assert = require("node:assert/strict");
const {createHash} = require("node:crypto");
const fs = require("node:fs");
const smoke = require("./auto-adjust-smoke.cjs");

async function check(page) {
  const recipe = () => page.getAttribute("#ca-studio", "data-recipe");
  const ready = expected => page.waitForFunction(value =>
    document.querySelector("#ca-studio").dataset.recipe === value &&
    !document.querySelector("#ca-proof").disabled, expected);
  await page.fill("#ca-columns-number", "700");
  await page.press("#ca-columns-number", "Enter");
  await page.waitForFunction(() => document.querySelector("#ca-studio").dataset.recipe.includes("|700|"));
  const original = await recipe();
  await page.click("#ca-adjust");
  const slider = page.locator("#ca-brightness");
  await slider.scrollIntoViewIfNeeded();
  await page.evaluate(() => {
    window.rangeInputs = 0;
    document.querySelector("#ca-app").addEventListener("input", event => {
      if (event.target.id === "ca-brightness" && event.isTrusted) window.rangeInputs++;
    });
  });
  // Compare only artwork away from the drawer, toolbars and slider feedback.
  const artwork = async () => {
    await page.evaluate(() => new Promise(resolve =>
      requestAnimationFrame(() => requestAnimationFrame(resolve))));
    return createHash("sha256").update(await page.screenshot({
      clip: {x:550,y:250,width:410,height:300}
    })).digest("hex");
  };
  const before = await artwork();
  const box = await slider.boundingBox();
  await page.mouse.move(box.x + box.width * 0.3, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.8, box.y + box.height / 2);
  assert(await page.evaluate(() => window.rangeInputs > 0), "trusted input must reach Rust during drag");
  await page.waitForFunction(old => document.querySelector("#ca-studio").dataset.recipe !== old, original);
  const held = await artwork();
  assert.notEqual(held, before, "brightness must change the live canvas");
  await page.mouse.up();
  await page.waitForFunction(old => document.querySelector("#ca-studio").dataset.recipe !== old &&
    !document.querySelector("#ca-proof").disabled, original);
  assert.equal(await artwork(), held, "release must not replace a blurry draft");
  await page.keyboard.press("Control+z");
  await ready(original);
  await slider.focus();
  for (const interruption of ["lostpointercapture", "visibilitychange", "pointercancel", "close"]) {
    await slider.evaluate((field, interruption) => {
      const pointer = type => field.dispatchEvent(new PointerEvent(type, {pointerId:71, bubbles:true}));
      pointer("pointerdown");
      for (const value of [0.1, 0.2]) {
        field.valueAsNumber = value;
        field.dispatchEvent(new Event("input", {bubbles:true}));
      }
      if (interruption === "visibilitychange") document.dispatchEvent(new Event(interruption));
      else if (interruption === "close") document.querySelector("#ca-options").hidePopover();
      else pointer(interruption);
    }, interruption);
    assert.equal(await page.inputValue("#ca-gesture"), "false", interruption);
    await page.waitForFunction(() => document.querySelector("#ca-studio").dataset.recipe.includes("|brightness=0.2|")
      && !document.querySelector("#ca-proof").disabled);
    const edited = await recipe();
    if (interruption === "close") await page.click("#ca-adjust");
    await slider.press("ArrowRight");
    await page.waitForFunction(old => document.querySelector("#ca-studio").dataset.recipe !== old, edited);
    await page.keyboard.press("Control+z");
    await ready(edited);
    await page.keyboard.press("Control+z");
    await ready(original);
  }
  await page.keyboard.press("Control+Shift+z");
  await page.waitForFunction(old => document.querySelector("#ca-studio").dataset.recipe !== old &&
    !document.querySelector("#ca-proof").disabled, original);
  await page.keyboard.press("Escape");
  // Queue both commands in one event turn, before the next egui frame.
  const download = page.waitForEvent("download");
  const hash = await page.evaluate(async () => {
    const bytes = window.wasmBindings.preview_file();
    document.querySelector("#ca-export").click();
    document.querySelector("#ca-undo").click();
    return Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)));
  });
  const file = await download;
  await ready(original);
  const actual = createHash("sha256").update(fs.readFileSync(await file.path())).digest();
  assert.deepEqual([...actual], hash, "export must keep the proof pixels from the click");
  console.log("700-column interruption, keyboard history and export followed by undo passed");
}

smoke(check, {reducedMotion:"reduce"}).catch(error => { console.error(error); process.exitCode = 1; });
