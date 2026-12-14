const engines = require("playwright-core");
const fs = require("node:fs");
const path = require("node:path");
const assert = require("node:assert/strict");
const [dist, out, engine = "chromium"] = process.argv.slice(2);

async function run(browser) {
  const page = await browser.newPage({viewport:{width:1280,height:800}});
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  await page.route("https://archive.test/**", route => {
    const url = new URL(route.request().url());
    const file = path.join(dist, url.pathname.slice(1) || "index.html");
    return fs.existsSync(file) ? route.fulfill({path:file}) : route.abort();
  });
  await page.goto("https://archive.test");
  const thumbnails = async () => {
    await page.waitForFunction(() => {
      const styles = [...document.querySelectorAll(".ca-style[data-glyph]")];
      return styles.length === 8 && styles.every(label => label.querySelector("img")?.naturalWidth > 0);
    });
    return page.locator(".ca-style img").evaluateAll(images => images.map(img => img.src));
  };
  const demo = await thumbnails();
  assert(new Set(demo).size >= 6, "style previews look identical");
  await page.locator("#still-input").setInputFiles(path.resolve("sample.png"));
  await page.waitForSelector('#ca-studio[data-name="sample.png"]:enabled');
  const sample = await thumbnails();
  assert(sample.every((src, i) => src !== demo[i]), "a style kept the demo");
  const number = page.locator("#ca-columns-number");
  await number.fill("120");
  await number.press("Enter");
  await page.waitForFunction(() => document.querySelector("#ca-columns").value === "120");
  await page.locator('[data-glyph="terminal"]').click();
  await page.waitForSelector('[data-glyph="terminal"] input:checked', {state:"attached"});
  await page.mouse.move(600, 360);
  await page.keyboard.down("Alt");
  await page.mouse.wheel(0, -100);
  await page.mouse.wheel(0, -100);
  await page.keyboard.up("Alt");
  await page.waitForFunction(() => document.querySelector("#ca-columns-number").value === "140");
  assert.equal(await page.locator("#ca-fit").textContent(), "100%");
  await page.locator("#ca-undo").click();
  await page.waitForFunction(() => document.querySelector("#ca-columns-number").value === "120");

  const original = on => page.waitForSelector('#ca-original[aria-pressed="' + on + '"]',{state:"attached"});
  await page.mouse.move(600, 360);
  await page.mouse.down();
  await original(true);
  await page.mouse.up();
  await original(false);
  await page.mouse.down();
  await original(true);
  await page.locator("#the_canvas_id").dispatchEvent("pointercancel", {pointerType:"mouse"});
  await original(false);
  await page.mouse.up();
  await page.keyboard.down("o");
  await original(true);
  await page.keyboard.up("o");
  await original(false);
  await page.mouse.wheel(0, -280);
  await page.waitForFunction(() => document.querySelector("#ca-fit").textContent !== "100%");
  const art = () => page.screenshot({clip:{x:350,y:200,width:540,height:230}});
  const before = await art();
  await page.mouse.down();
  await page.mouse.move(490, 310, {steps:8});
  await page.waitForTimeout(500);
  await original(false);
  await page.mouse.up();
  assert(!before.equals(await art()), "drag did not pan the zoomed artwork");
  await page.mouse.dblclick(580, 330);
  await page.waitForFunction(() => document.querySelector("#ca-fit").textContent === "100%");

  await page.setViewportSize({width:375,height:740});
  await page.keyboard.press("8");
  await page.waitForFunction(() => {
    const selected = document.querySelector('.ca-style:has(input[value="7"]:checked)');
    if (!selected) return false;
    const {left, right} = selected.getBoundingClientRect();
    return left >= 0 && right <= innerWidth;
  });
  if (out) await page.screenshot({path:path.join(out, engine + "-artwork.png")});
  assert.deepEqual(errors, []);
  console.log("Artwork thumbnails, source replacement, detail undo, hold, zoom and narrow selection passed.");
}

(async () => {
  const browser = await engines[engine].launch(engine === "chromium" ?
    {executablePath:process.env.CHROME, args:["--enable-unsafe-swiftshader"]} : {});
  try { await run(browser); } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
