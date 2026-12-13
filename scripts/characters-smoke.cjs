// NODE_PATH=<dir containing playwright-core> node scripts/characters-smoke.cjs <dist>
const { chromium } = require("playwright-core");
const assert = require("node:assert/strict");
const path = require("node:path");
const fs = require("node:fs");

async function check(browser, dist) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  page.setDefaultTimeout(15000);
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  await page.route("**/*", route => {
    const url = new URL(route.request().url());
    const file = path.join(dist, url.pathname.slice(1) || "index.html");
    return url.origin === "https://archive.test" && fs.existsSync(file)
      ? route.fulfill({ path: file }) : route.abort();
  });
  const click = selector => page.locator(selector).click();
  const ready = () => page.waitForSelector("#ca-studio[data-recipe]:enabled");
  const recipe = () => page.locator("#ca-studio").getAttribute("data-recipe");
  const applied = part => page.waitForFunction(value =>
    document.querySelector("#ca-studio").dataset.recipe.includes(value), part);
  await page.goto("https://archive.test/");
  await ready();
  await page.fill("#ca-columns-number", "96");
  await page.press("#ca-columns-number", "Enter");
  await applied("|96|");
  const original = await recipe();
  await click("#ca-pin");
  await click(".ca-more");
  await click("#ca-placement summary");
  const ramp = page.locator("#ca-ramp");
  await ramp.fill("☃");
  await page.waitForSelector('#ca-ramp[aria-invalid="true"]');
  assert.equal(await recipe(), original);
  await ramp.fill("");
  const characters = " .-|/\\o1h?\"'<>&# ";
  await ramp.pressSequentially(characters);
  await applied("ramp=" + Buffer.from(characters).toString("hex"));
  assert.equal(await ramp.inputValue(), characters);
  assert(await ramp.evaluate(el => document.activeElement === el && el.getAttribute("aria-invalid") === "false"));
  await click("#ca-directional");
  await applied("directional=true");
  await page.fill("#ca-edge-number", "0.78");
  await page.press("#ca-edge-number", "Enter");
  await applied("edge=0.78");
  await click('input[name=colour][value="8"]');
  for (const [name, hex] of [["shadows","#102030"], ["midtones","#cc5522"], ["highlights","#ffeed1"]]) {
    await page.locator('input[name=' + name + ']').evaluate((el, hex) => {
      el.value = hex;
      el.dispatchEvent(new Event("input", {bubbles:true}));
    }, hex);
    await applied(name + "=" + hex);
  }
  for (const [index, method] of ["Medium default", "Off", "Ordered Bayer", "Floyd–Steinberg", "Atkinson"].entries()) {
    await click('input[name=dither][value="' + index + '"]');
    await applied("dither=" + method);
  }
  const custom = await recipe();
  assert.equal(await page.evaluate(r => window.wasmBindings.studio_canonical(r), custom), custom);
  await click("#ca-save-recipe");
  await page.waitForSelector('#ca-save-recipe[aria-disabled=true]');
  await page.keyboard.press("Escape");
  await click("#ca-undo");
  await applied("dither=Floyd–Steinberg");
  await click("#ca-redo");
  await applied(custom);
  await click("#ca-compare");
  await applied(original);
  await click("#ca-compare");
  await applied(custom);
  await page.reload();
  await ready();
  await click(".ca-more");
  await click("#ca-apply-recipe");
  await applied(custom);
  assert.equal(await ramp.inputValue(), characters);
  assert(await page.locator("#ca-directional").isChecked());
  await page.keyboard.press("Escape");
  await click(".ca-caret");
  const proof = async ext => {
    await click('input[name=format][value="' + ext + '"]');
    await page.waitForFunction(ext => document.querySelector("#ca-proof").dataset.name.endsWith("." + ext), ext);
    return page.evaluate(() => new TextDecoder().decode(window.wasmBindings.preview_file()));
  };
  const txt = await proof("txt");
  assert(txt.includes("&") && txt.includes("<"));
  assert([...txt].every(c => c === "\n" || characters.includes(c)));
  const svg = await proof("svg");
  assert(svg.includes("&amp;") && svg.includes("&lt;"));
  const glyphs = await page.evaluate(xml => {
    const doc = new DOMParser().parseFromString(xml, "image/svg+xml");
    if (doc.querySelector("parsererror,script")) throw Error("Invalid SVG");
    return [...doc.querySelectorAll("tspan")].map(el => el.textContent).join("");
  }, svg);
  assert.equal(glyphs, txt.replace(/\s/g, ""));
  assert.deepEqual(errors, []);
  console.log("Character controls, keyboard, history, A/B, recipe reload, Studio, text and SVG passed.");
}

(async () => {
  const browser = await chromium.launch({ headless:true, executablePath:process.env.CHROME, args:["--enable-unsafe-swiftshader"] });
  try { await check(browser, process.argv[2] || "dist"); }
  finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
