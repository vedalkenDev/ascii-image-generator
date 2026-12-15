// NODE_PATH=<dir containing playwright-core> node scripts/palette-smoke.cjs <dist>
const { chromium } = require("playwright-core");
const assert = require("node:assert/strict");
const path = require("node:path");
const fs = require("node:fs");

async function run(browser, dist) {
  const page = await browser.newPage({viewport:{width:1280, height:800}, hasTouch:true});
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  await page.route("**/*", route => {
    const url = new URL(route.request().url());
    const file = path.join(dist, url.pathname.slice(1) || "index.html");
    return url.origin === "https://archive.test" && fs.existsSync(file)
      ? route.fulfill({path:file}) : route.abort();
  });
  await page.goto("https://archive.test/");
  await page.locator("#still-input").setInputFiles(path.resolve("sample.png"));
  await page.waitForSelector('#ca-studio[data-name="sample.png"]:enabled');
  const recipe = () => page.locator("#ca-studio").getAttribute("data-recipe");
  const applied = part => page.waitForFunction(value =>
    document.querySelector("#ca-studio").dataset.recipe.includes(value), part);
  const colour = i => page.locator('input[name=colour][value="' + i + '"]');
  const gradient = page.locator('button[name=gradient][value="0"]');
  const art = async () => {
    await page.evaluate(() => new Promise(resolve =>
      requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
    return page.screenshot({clip:{x:790, y:270, width:160, height:180}});
  };
  const leave = () => page.mouse.move(900, 370);
  const open = async () => {
    await page.click("#ca-adjust");
    await page.click('[aria-controls="adjust-colour"]');
    await colour(8).scrollIntoViewIfNeeded();
    await leave();
    await page.evaluate(() => Promise.all(document.getElementById("ca-options")
      .getAnimations().map(animation => animation.finished)));
  };
  const undo = async expected => {
    await leave();
    await page.keyboard.press("Escape");
    await page.click("#ca-undo");
    await applied(expected);
    assert.equal(await recipe(), expected);
  };

  await page.fill("#ca-columns-number", "700");
  await page.press("#ca-columns-number", "Enter");
  await applied("|700|");
  await open();
  const original = await recipe();
  const before = await art();
  await colour(2).hover();
  await colour(8).hover();
  const preview = await art();
  assert(!preview.equals(before), "palette hover must recolour the canvas");
  assert.equal(await recipe(), original);
  await leave();
  assert(before.equals(await art()), "pointer leave must restore the canvas");
  await page.setViewportSize({width:1240, height:760});
  const resized = await art();
  await colour(8).hover();
  assert(!resized.equals(await art()), "preview must use the resized canvas");
  await leave();
  assert(resized.equals(await art()));
  await page.setViewportSize({width:1280, height:800});
  await colour(8).hover();
  await page.keyboard.press("Escape");
  assert(before.equals(await art()), "Escape must cancel without closing Adjust");
  assert(await colour(8).isVisible());
  await colour(8).click();
  await applied("|Gradient|");
  assert(preview.equals(await art()), "click must apply the last preview");
  const committed = await recipe();
  await gradient.hover();
  const preset = await art();
  assert(!preset.equals(preview), "gradient hover must recolour the canvas");
  assert.equal(await recipe(), committed);
  await leave();
  assert(preview.equals(await art()));
  await gradient.click();
  await applied("midtones=#d3452b");
  assert(preset.equals(await art()));
  await undo(committed);
  await page.click("#ca-undo");
  await applied(original);
  assert.equal(await recipe(), original);

  await open();
  await colour(7).focus();
  await page.keyboard.press("ArrowRight");
  assert(preview.equals(await art()), "arrow focus must preview without applying");
  assert.equal(await recipe(), original);
  await page.keyboard.press("Escape");
  assert(before.equals(await art()));
  await page.keyboard.press("Enter");
  await applied("|Gradient|");
  await page.keyboard.press("ArrowLeft");
  await page.waitForSelector("#ca-panel[data-colour-preview]");
  await page.keyboard.press("Control+z");
  await applied(original);
  assert.equal(await page.getAttribute("#ca-panel", "data-colour-preview"), null);
  assert(before.equals(await art()), "undo must dismiss a focused preview");
  await page.keyboard.press("Escape");

  await open();
  const cdp = await page.context().newCDPSession(page);
  const box = await colour(8).boundingBox();
  const point = {x:box.x + box.width / 2, y:box.y + box.height / 2};
  const touch = (type, touchPoints) => cdp.send("Input.dispatchTouchEvent", {type, touchPoints});
  await touch("touchStart", [point]);
  await page.waitForTimeout(450);
  assert(preview.equals(await art()), "touch hold must preview");
  assert.equal(await recipe(), original);
  await touch("touchEnd", []);
  assert(before.equals(await art()), "release must revert without a synthetic click");
  assert.equal(await recipe(), original);
  await colour(8).tap();
  await applied("|Gradient|");
  await undo(original);
  await page.keyboard.press("8");
  await applied("|stipple|");
  await open();
  const inks = await page.locator("input[name=colour] + span").evaluateAll(labels =>
    labels.slice(1, 7).map(label => getComputedStyle(label).backgroundImage));
  assert.equal(new Set(inks).size, 6, "Stipple must show six distinct built-in inks");
  assert(!inks.includes("none"), "every built-in ink needs a visible swatch");
  assert.deepEqual(errors, []);
  console.log("Palette and gradient canvas previews, cancellation, keyboard, touch and undo passed.");
}

(async () => {
  const browser = await chromium.launch({executablePath:process.env.CHROME, args:["--enable-unsafe-swiftshader"]});
  try { await run(browser, process.argv[2]); } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
