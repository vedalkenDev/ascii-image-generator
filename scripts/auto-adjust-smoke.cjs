// NODE_PATH=<dir containing playwright-core> node scripts/auto-adjust-smoke.cjs <dist>
const { chromium } = require("playwright-core");
const assert = require("node:assert/strict");
const path = require("node:path");
const fs = require("node:fs");

async function smoke(check, options) {
  const browser = await chromium.launch({
    headless:true, executablePath:process.env.CHROME, args:["--enable-unsafe-swiftshader"]
  });
  try {
    const page = await browser.newPage({viewport:{width:1280,height:800}, ...options});
    const errors = [];
    page.on("pageerror", error => errors.push(error.message));
    await page.route("**/*", route => {
      const url = new URL(route.request().url());
      const file = path.join(process.argv[2], url.pathname.slice(1) || "index.html");
      return url.origin === "https://archive.test" && fs.existsSync(file)
        ? route.fulfill({path:file}) : route.abort();
    });
    await page.goto("https://archive.test");
    await page.waitForSelector("#ca-studio[data-source]:enabled", {state:"attached"});
    await check(page);
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
  }
}
module.exports = smoke;

async function check(page) {
  const recipe = () => page.getAttribute("#ca-studio", "data-recipe");
  const wait = fragment => page.waitForFunction(value =>
    document.querySelector("#ca-studio").dataset.recipe.includes(value), fragment);
  const open = async (name, color) => {
    const png = await page.evaluate(fill => {
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = 96;
      const ctx = canvas.getContext("2d");
      ctx.fillStyle = fill;
      ctx.fillRect(0, 0, 96, 96);
      return canvas.toDataURL().split(",")[1];
    }, color);
    await page.setInputFiles("#still-input", {name, mimeType:"image/png", buffer:Buffer.from(png, "base64")});
    await page.waitForSelector(`#ca-studio[data-name="${name}"]:enabled`, {state:"attached"});
  };
  assert.match(await recipe(), /\|terminal\|/);
  assert.equal(await page.locator("#ca-suggest, [name=suggest]").count(), 0);
  for (const [width,height] of [[360,700],[760,640],[1280,800]]) {
    await page.setViewportSize({width,height});
    const settled = () => page.waitForFunction(() => {
      const canvas = document.querySelector("#the_canvas_id");
      return Math.abs(canvas.width - canvas.clientWidth * devicePixelRatio) <= 1 &&
        Math.abs(canvas.height - canvas.clientHeight * devicePixelRatio) <= 1 &&
        document.querySelector("#ca-place-focus").dataset.bounds;
    });
    await settled();
    const before = await recipe();
    await page.click("#ca-adjust");
    await settled();
    const drawer = page.locator("#ca-options");
    assert(await drawer.evaluate(panel => {
      const rect = panel.getBoundingClientRect();
      const canvas = document.querySelector("#the_canvas_id");
      const box = canvas.getBoundingClientRect();
      const [x,y,w,h] = document.querySelector("#ca-place-focus").dataset.bounds.split(",").map(Number);
      return box.left + x * box.width / canvas.width >= rect.right ||
        box.top + (y+h) * box.height / canvas.height <= rect.top;
    }), "Adjust covers artwork at " + width);
    assert.equal(await recipe(),before,"opening Adjust changed the artwork");
    assert(await drawer.locator("#ca-brightness").isVisible());
    assert(await drawer.locator("#adjust-shape").isHidden());
    await drawer.locator("#ca-focus-controls summary").click();
    await drawer.evaluate(panel => panel.scrollTop = panel.scrollHeight);
    const done = drawer.getByRole("button",{name:"Done",exact:true});
    assert(await done.evaluate(button => {
      const rect = button.getBoundingClientRect();
      return document.elementFromPoint(rect.x+rect.width/2,rect.y+rect.height/2)===button;
    }),"Done must stay visible after scrolling");
    await drawer.locator("#ca-focus-controls summary").click();
    await done.click();
    await settled();
  }
  await page.fill("#ca-columns-number", "97");
  await page.press("#ca-columns-number", "Enter");
  await wait("|97|");
  await open("gray.png", "#808080");
  const automatic = await recipe();
  assert.match(automatic, /\|colour\|97\|Letters\|Chars\|Source\|/);
  await page.click("#ca-undo");
  await wait("|terminal|97|");
  await page.click("#ca-redo");
  await wait("|colour|97|");
  assert.equal(await recipe(), automatic);
  await open("red.png", "#ff0000");
  assert.match(await recipe(), /\|colour\|97\|Letters\|Chars\|Source\|/);
  await page.click('[data-glyph="colour"]');
  await wait("|Blocks|Shaded|");
  const selected = await recipe();
  await open("gray-again.png", "#808080");
  assert.equal(await recipe(), selected);

  await page.click('[data-glyph="stipple"]');
  await wait("|stipple|");
  await page.click("#ca-adjust");
  const visible = selector => page.locator(selector).waitFor({state:"visible"});
  const hidden = selector => page.locator(selector).waitFor({state:"hidden"});
  await page.click('[aria-controls="adjust-shape"]');
  await visible("#ca-letters");
  await hidden("#ca-placement");
  await hidden("[data-tune=strength]");
  await page.click('[aria-controls="adjust-colour"]');
  await page.locator("label:has(input[name=colour])").filter({hasText:"Duo"}).click();
  await visible("[data-tune=paper]");
  await hidden("[data-tune=ink]");
  await page.click('[aria-controls="adjust-shape"]');
  await page.click("#ca-letters");
  await visible("#ca-placement");
  await page.click('[aria-controls="adjust-colour"]');
  await visible("[data-tune=ink]");
  await page.click('[aria-controls="adjust-shape"]');
  await page.locator("label:has(input[name=medium])").filter({hasText:"Mosaic"}).click();
  await page.click('[aria-controls="adjust-texture"]');
  await visible("[data-tune=texture]");
  await page.locator('label:has(input[name=dither][value="2"])').click();
  await hidden("[data-tune=texture]");
  await page.locator("#ca-options-title + button").click();
  const edited = await recipe();
  await open("blue.png", "#0000ff");
  assert.equal(await recipe(), edited);
  console.log("Automatic imports, manual detail, undo, style ownership and Adjust passed.");
}

if (require.main === module) smoke(check).catch(error => { console.error(error); process.exitCode = 1; });
