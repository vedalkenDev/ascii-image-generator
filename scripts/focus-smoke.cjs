// NODE_PATH=<dir containing playwright-core> node scripts/focus-smoke.cjs <dist>
const assert = require("node:assert/strict");
const smoke = require("./auto-adjust-smoke.cjs");

async function check(page) {
  const recipe = () => page.getAttribute("#ca-studio", "data-recipe");
  const applied = value => page.waitForFunction(expected =>
    document.querySelector("#ca-studio").dataset.recipe === expected, value);
  const set = async (key, value) => {
    const field = page.locator("#ca-" + key + "-number");
    await field.fill(String(value));
    await field.press("Enter");
    await page.waitForFunction(field =>
      document.querySelector("#ca-studio").dataset.recipe.split("|").includes(field), key + "=" + value);
  };
  await page.click('[data-glyph="colour"]');
  await page.fill("#ca-columns-number", "64");
  await page.press("#ca-columns-number", "Enter");
  await page.waitForFunction(() => document.querySelector("#ca-studio").dataset.recipe.includes("|colour|64|"));
  const original = await recipe();
  await page.click("#ca-adjust");
  await page.click("#ca-focus-controls summary");
  assert.equal(await page.locator("#ca-focus").evaluate(el => el.valueAsNumber), 0);
  await set("focus-radius", 0.25);
  await set("focus-x", 0.75);
  await set("focus-y", 0.25);
  const positioned = await recipe();
  await page.locator("#ca-focus").press("End");
  await page.waitForFunction(() => document.querySelector("#ca-studio").dataset.recipe.includes("|focus=1|"));
  const focused = await recipe();
  await page.keyboard.press("Escape");
  await page.click("#ca-undo");
  await applied(positioned);
  await page.click("#ca-redo");
  await applied(focused);
  await page.click("#ca-adjust");
  await page.fill("#ca-recipe-name", "Portrait");
  await page.click("#ca-recipe-save");
  const saved = page.getByRole("button", {name:"Apply Portrait", exact:true});
  await saved.waitFor();
  await page.click("#ca-reset");
  await applied(original);
  await page.reload();
  await page.waitForSelector("#ca-studio[data-source]:enabled", {state:"attached"});
  await page.click("#ca-adjust");
  await saved.click();
  await applied(focused);
  for (const [key, expected] of [["focus", 1], ["focus-radius", 0.25], ["focus-x", 0.75], ["focus-y", 0.25]]) {
    assert.equal(await page.locator("#ca-" + key).evaluate(el => el.valueAsNumber), expected);
  }

  // Use the same checkerboard at the subject and in the background.
  const changes = await page.evaluate(async recipes => {
    const pixels = new Uint8Array(64 * 64 * 4);
    for (let i = 0; i < 64 * 64; i++) {
      const grey = ((i % 64 + Math.floor(i / 64)) % 2) * 255;
      pixels.set([grey, grey, grey, 255], i * 4);
    }
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 256;
    const ctx = canvas.getContext("2d", {willReadFrequently:true});
    async function render(recipe) {
      const png = window.wasmBindings.studio_render(pixels, 64, 64, recipe, 256);
      const bitmap = await createImageBitmap(new Blob([png], {type:"image/png"}));
      ctx.drawImage(bitmap, 0, 0, 256, 256);
      bitmap.close();
      return ctx.getImageData(0, 0, 256, 256).data;
    }
    const [base, off, on] = await Promise.all(recipes.map(render));
    const changed = (x, y) => {
      for (let row = y; row < y + 32; row++) {
        const start = 4 * (row * 256 + x);
        for (let i = start; i < start + 4 * 32; i++) {
          if (on[i] !== base[i]) return true;
        }
      }
      return false;
    };
    return {off:base.some((v, i) => v !== off[i]), subject:changed(176, 48), background:changed(48, 176)};
  }, [original, positioned, await recipe()]);
  assert.deepEqual(changes, {off:false, subject:false, background:true});
  console.log("Focus pixels, placement, history, reset and saved look reload passed.");
}

smoke(check).catch(error => { console.error(error); process.exitCode = 1; });
