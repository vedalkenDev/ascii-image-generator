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
  const art = async () => {
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
    return page.screenshot({clip:{x:510, y:260, width:260, height:200}});
  };
  const original = await recipe();
  await click("#ca-adjust");
  await click('[aria-controls="adjust-shape"]');
  await click("#ca-placement summary");
  const ramp = page.locator("#ca-ramp");
  await page.getByRole("button", {name:/Binary/}).press("Enter");
  await applied("ramp=203031");
  assert.equal(await ramp.inputValue(), " 01");
  await page.getByLabel("Follow contours").check();
  await applied("directional=true");
  assert.match(await page.innerText("#ca-direction-help"), /no line characters/);
  assert.equal(await ramp.inputValue(), " 01");
  await click("#ca-directional");
  await click("#ca-ramp-reset");
  assert.equal(await ramp.inputValue(), "");
  await applied(original);
  await ramp.fill("☃");
  await page.waitForSelector('#ca-ramp[aria-invalid="true"]');
  assert.equal(await recipe(), original);
  await ramp.fill("");
  const characters = " .-|/\\o1h?\"'<>&# ";
  await ramp.pressSequentially(characters);
  await applied("ramp=" + Buffer.from(characters).toString("hex"));
  assert.equal(await ramp.inputValue(), characters);
  assert(await ramp.evaluate(el => document.activeElement === el && el.getAttribute("aria-invalid") === "false"));
  const tones = await art();
  await click("#ca-directional");
  await applied("directional=true");
  assert(!tones.equals(await art()), "line glyphs should change the live canvas");
  await page.fill("#ca-edge-number", "0.78");
  await page.press("#ca-edge-number", "Enter");
  await applied("edge=0.78");
  await click('[aria-controls="adjust-colour"]');
  await click('input[name=colour][value="8"]');
  await applied("|Gradient|");
  const beforeGradient = await recipe();
  await click('button[name=gradient][value="0"]');
  for (const stop of ["shadows=#200d24", "midtones=#d3452b", "highlights=#ffe79a"]) await applied(stop);
  await page.keyboard.press("Escape");
  await click("#ca-undo");
  await applied(beforeGradient);
  await click("#ca-redo");
  await applied("midtones=#d3452b");
  await click("#ca-adjust");
  for (const [name, hex] of [["shadows","#102030"], ["midtones","#cc5522"], ["highlights","#ffeed1"]]) {
    await page.locator('input[name=' + name + ']').evaluate((el, hex) => {
      el.value = hex;
      el.dispatchEvent(new Event("input", {bubbles:true}));
    }, hex);
    await applied(name + "=" + hex);
  }
  await click('[aria-controls="adjust-texture"]');
  for (const [index, method] of ["Medium default", "Off", "Ordered Bayer", "Floyd–Steinberg", "Atkinson"].entries()) {
    await click('input[name=dither][value="' + index + '"]');
    await applied("dither=" + method);
    if (index >= 2) assert((await page.innerText("#ca-dither-help")).includes(method));
  }
  const custom = await recipe();
  assert.equal(await page.evaluate(r => window.wasmBindings.studio_canonical(r), custom), custom);
  await page.fill("#ca-recipe-name", "Contours");
  await click("#ca-recipe-save");
  await page.getByText("Saved “Contours”.").waitFor();
  await page.keyboard.press("Escape");
  await click("#ca-undo");
  await applied("dither=Floyd–Steinberg");
  await click("#ca-redo");
  await applied(custom);
  await click("#ca-adjust");
  await click("#ca-reset");
  await applied(original);
  await page.keyboard.press("Escape");
  await click("#ca-undo");
  await applied(custom);
  await page.reload();
  await ready();
  await click("#ca-adjust");
  await click('.ca-look[aria-label="Apply Contours"]');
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
  console.log("Character controls, keyboard, history, reset, recipe reload, Studio, text and SVG passed.");
}

(async () => {
  const browser = await chromium.launch({ headless:true, executablePath:process.env.CHROME, args:["--enable-unsafe-swiftshader"] });
  try { await check(browser, process.argv[2] || "dist"); }
  finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
