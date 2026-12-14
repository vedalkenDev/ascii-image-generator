// NODE_PATH=<dir containing playwright-core> node scripts/editor-smoke.cjs <dist> [screenshots]
const { chromium } = require("playwright-core");
const path = require("node:path");
const fs = require("node:fs");
const assert = require("node:assert/strict");

async function check(browser, dist, shots) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  page.setDefaultTimeout(12000);
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  const serve = tab => tab.route("**/*", route => {
    const url = new URL(route.request().url());
    if (url.origin !== "https://archive.test") return route.abort();
    const file = path.join(dist, url.pathname.slice(1) || "index.html");
    return fs.existsSync(file) ? route.fulfill({ path: file }) : route.abort();
  });
  await serve(page);
  const shot = async name => {
    if (!shots) return;
    await page.evaluate(() => Promise.all(document.getAnimations().filter(a => a.effect.getTiming().iterations !== Infinity).map(a => a.finished.catch(() => {}))));
    await page.screenshot({ path: path.join(shots, name + ".png") });
  };
  // Read decoded pixels, including the browser's final WebGL composition.
  const pixels = png => page.evaluate(async src => {
    const image = new Image();
    image.src = "data:image/png;base64," + src;
    await image.decode();
    const canvas = document.createElement("canvas");
    canvas.width = image.width;
    canvas.height = image.height;
    const ctx = canvas.getContext("2d");
    ctx.drawImage(image, 0, 0);
    const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
    let clear = 0, opaque = 0, warm = 0, peak = 0;
    for (let i = 0; i < data.length; i += 4) {
      if (data[i + 3] === 0) clear++;
      if (data[i + 3] === 255) opaque++;
      if (data[i] > data[i + 2] + 20) warm++;
      peak = Math.max(peak, data[i]);
    }
    return {clear, opaque, warm, peak};
  }, png.toString("base64"));
  const art = async () => {
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
    const {width, height} = page.viewportSize();
    return page.screenshot({clip:{x:width/4, y:height/3, width:width/2, height:height/4}});
  };
  const ready = () => page.waitForSelector('#ca-status[data-state="ready"]', {state:"attached"});
  const click = selector => page.locator(selector).first().click();
  const field = async (selector, value) => {
    const el = page.locator(selector);
    await el.fill(value);
    await el.press("Enter");
    await el.blur();
  };
  const state = value => page.waitForFunction(v => document.querySelector("#ca-state").textContent.includes(v), value);
  const value = (selector, wanted) => page.waitForFunction(([s,v]) => document.querySelector(s).value === v, [selector,wanted]);
  const close = () => page.keyboard.press("Escape");
  // Hold the real module request to make startup observable even on a warm cache.
  let start;
  const gate = new Promise(resolve => { start = resolve; });
  await page.route("**/*.wasm", async route => {
    await gate;
    await route.fallback();
  });
  await page.addInitScript(() => {
    window.startedAnimations = [];
    document.addEventListener("animationstart", e => window.startedAnimations.push(e.animationName));
  });
  await page.goto("https://archive.test/", {waitUntil:"commit"});
  await page.locator(".ca-boot").waitFor();
  await shot("intro");
  start();
  await ready();
  await state("Terminal");
  await page.waitForSelector('#ca-studio[data-name="Alpenglow.png"]');
  const auto = page.locator("#ca-auto-detail");
  assert.equal(await auto.getAttribute("aria-pressed"), "true");
  await page.locator(".ca-boot").waitFor({state:"hidden"});
  await shot("opening");
  await page.waitForFunction(() => ["orbit-trace","plate-in"].every(name => window.startedAnimations.includes(name)));
  for (const width of [760, 841, 981, 1121, 1280]) {
    await page.setViewportSize({width, height:800});
    assert(await page.locator(".ca-sample-status").isVisible());
    assert.equal(await page.locator(".ca-sample-status").innerText(), "Sample");
    assert(await page.locator("#ca-status").evaluate(el => el.scrollWidth <= el.clientWidth), "sample status clipped at "+width);
  }
  assert(await page.locator(".ca-title img").evaluate(el => el.naturalWidth > 0));
  assert.equal(await page.locator("#ca-pin,#ca-compare,.ca-sample-tip,.ca-cols-label small").count(), 0);
  assert.deepEqual(await page.locator('[name="columns"]').evaluateAll(fields => fields.map(f => [f.min, f.max])), [["16","700"],["16","700"]]);
  await page.keyboard.press("?");
  await page.locator("#ca-keys").waitFor();
  await close();
  await page.locator("#ca-keys").waitFor({state:"hidden"});
  const drag = async type => page.evaluate(type => {
    const dataTransfer = new DataTransfer();
    dataTransfer.setData("text/uri-list", "https://archive.test/sample.png");
    window.dispatchEvent(new DragEvent(type, {dataTransfer}));
  }, type);
  await drag("dragenter");
  await page.locator(".ca-drop .first").waitFor();
  await shot("drop");
  await drag("dragleave");
  await page.locator(".ca-drop").waitFor({state:"hidden"});
  await page.setViewportSize({width:390,height:844});
  await page.waitForFunction(() => Number(document.querySelector("#ca-columns").value) < 90);
  await field("#ca-columns-number","187");
  await value("#ca-columns","187");
  assert.equal(await auto.getAttribute("aria-pressed"), "false");
  await page.setViewportSize({width:1280,height:800});
  await art();
  assert.equal(await page.inputValue("#ca-columns"), "187");
  await auto.click();
  await page.waitForFunction(() => document.querySelector("#ca-auto-detail").getAttribute("aria-pressed")==="true" && document.querySelector("#ca-columns").value!=="187");
  await click('[data-glyph="colour"]');
  await state("Colour");
  const fittedDetail = await page.inputValue("#ca-columns");
  const slider = await page.locator("#ca-columns").boundingBox();
  await page.mouse.move(slider.x + 50, slider.y + slider.height / 2);
  await page.mouse.down();
  await page.mouse.move(slider.x + 24, slider.y + slider.height / 2, {steps:5});
  await page.mouse.up();
  await page.waitForFunction(() => Number(document.querySelector("#ca-columns-number").value) < 250);
  await click("#ca-undo");
  await value("#ca-columns", fittedDetail);
  assert.equal(await page.locator("#ca-suggest").count(), 0);
  await state("Colour");
  const [chooser] = await Promise.all([page.waitForEvent("filechooser"), click("#ca-open")]);
  assert(chooser.isMultiple());
  assert(!await page.isVisible("#ca-open-menu"));
  await chooser.setFiles(path.resolve("sample.png"));
  await state("sample.png");
  assert.equal(await page.locator("#ca-panel[data-demo]").count(), 0);
  assert(!await page.locator(".ca-sample-status").isVisible());
  assert(await page.locator("#ca-state").isVisible());
  await drag("dragenter");
  await page.locator(".ca-drop .replace").waitFor();
  await drag("dragleave");
  await field("#ca-columns-number","180");
  await state("180 ×");
  await click(".ca-more");
  await click('[aria-controls="adjust-shape"]');
  await click('input[name=medium][value="5"]');
  await page.waitForFunction(() => document.querySelector("#ca-style-note").textContent.includes("Lines"));
  await click('[aria-controls="adjust-texture"]');
  await field('#ca-grain-number', '0.37');
  await value("#ca-grain","0.37");
  await page.fill("#ca-recipe-name", "Lines");
  await click("#ca-recipe-save");
  await page.getByText("Saved “Lines”.").waitFor();
  await shot("adjust");
  await close();
  await click('[data-glyph="terminal"]');
  await state("Terminal");
  await page.keyboard.press("Control+z");
  await state("Colour (custom)");
  await value("#ca-grain", "0.37");
  await page.keyboard.press("Control+Shift+z");
  await state("Terminal");
  await click("#ca-undo");
  await state("Colour (custom)");
  const fitted = await art();
  await click('[name=zoom][value=in]');
  await page.getByText("150%",{exact:true}).waitFor();
  assert(!fitted.equals(await art()), "zoom should change the artwork");
  await click("#ca-fit");
  await page.getByText("100%", {exact:true}).waitFor();
  assert(fitted.equals(await art()), "fit should restore the artwork");
  await page.keyboard.down("o");
  await page.waitForSelector('#ca-original[aria-pressed=true]');
  assert(!fitted.equals(await art()), "original should show source pixels");
  await page.keyboard.up("o");
  await page.waitForSelector('#ca-original[aria-pressed=false]');
  assert(fitted.equals(await art()), "releasing original should restore the edit");
  await page.focus("#ca-original");
  for (const key of ["Space", "Enter"]) {
    await page.keyboard.down(key);
    await page.waitForSelector('#ca-original[aria-pressed=true]');
    await page.keyboard.up(key);
    await page.waitForSelector('#ca-original[aria-pressed=false]');
  }
  await page.emulateMedia({reducedMotion:"reduce"});
  await page.reload();
  await ready();
  await click(".ca-more");
  assert.deepEqual(await page.evaluate(() => document.getAnimations().map(a=>a.animationName)), []);
  assert.deepEqual(await page.evaluate(() => window.startedAnimations), []);
  await click('.ca-look[aria-label="Apply Lines"]');
  await page.waitForSelector('input[name=medium][value="5"]:checked', {state:"attached"});
  await state("180 ×");
  await value("#ca-grain","0.37");
  await close();
  await click('[data-glyph="stipple"]');
  await state("Stipple");
  await click(".ca-caret");
  await click('input[name=size][value="1600"]');
  await click('#ca-alpha');
  await page.waitForFunction(() => document.querySelector("#ca-dims").textContent.startsWith("1620×"));
  await shot("output");
  const [download] = await Promise.all([page.waitForEvent("download"), click("#ca-download")]);
  const png = fs.readFileSync(await download.path());
  assert.equal(png.readUInt32BE(16), 1620);
  assert.equal(png.readUInt32BE(20), 1017);
  assert.equal(png[25], 6);
  const alpha = await pixels(png);
  assert(alpha.clear && alpha.opaque, "expected both clear gutters and opaque dots");
  console.log("Stipple PNG", alpha);
  await close();
  await page.locator("#ca-toast-text a").waitFor();
  const link = page.locator("#ca-toast-text a");
  await link.hover();
  await link.focus();
  await page.mouse.move(0, 0);
  // Focus should keep the link reachable beyond its five-second timeout.
  await page.waitForTimeout(5200);
  assert(await link.isVisible(), "the focused download link expired");
  await click("[data-dismiss]");
  await page.locator("#ca-toast").waitFor({state:"hidden"});
  await click('[data-glyph="amber-crt"]');
  await state("Amber CRT");
  await field("#ca-columns-number","500");
  await state("500 ×");
  for (const width of [390,360,768]) {
    await page.setViewportSize({width, height:844});
    await page.waitForFunction(() => document.querySelector("canvas").clientWidth === innerWidth);
    await page.waitForFunction(() => {
      const selected = document.querySelector(".ca-style:has(:checked)").getBoundingClientRect();
      return selected.left >= 0 && selected.right <= innerWidth;
    });
    assert(await page.locator(".ca-bar").evaluate(el => el.scrollWidth <= el.clientWidth), "header overflow at "+width);
    const overflow = await page.locator(".ca-tools").evaluate(el => el.scrollWidth - el.clientWidth);
    assert.equal(overflow,0,"tools overflow at "+width);
    assert(await page.locator(".ca-tune").evaluate(el => {
      const a = el.getBoundingClientRect(), b = document.querySelector(".ca-tools").getBoundingClientRect();
      return a.right <= b.left || a.bottom <= b.top;
    }), "toolbars collide");
    const amber = await pixels(await art());
    console.log("Amber", width, amber);
    assert(amber.peak > 100 && amber.warm > 100, "Amber CRT lost its highlights or hue");
    await shot("width-"+width);
    await click(".ca-more");
    await shot("adjust-"+width);
    const bounds = await page.locator("#ca-options").boundingBox();
    assert(bounds.x >= 0 && bounds.x + bounds.width <= width && bounds.y >= 0 && bounds.y + bounds.height <= 844);
    await close();
  }
  await page.keyboard.press("1");
  await state("Colour");
  const strip = await page.evaluate(() => {
    const c = document.createElement("canvas");
    c.width = 1;
    c.height = 2048;
    return c.toDataURL().split(",")[1];
  });
  await page.locator("#still-input").setInputFiles({
    name: "strip.png", mimeType: "image/png", buffer: Buffer.from(strip, "base64")
  });
  await state("strip.png");
  await state("7 × 14336 cells");
  await value("#ca-columns", "500");
  assert.deepEqual(errors, []);
  const touch = await browser.newPage({hasTouch:true, isMobile:true, viewport:{width:320,height:640}});
  await serve(touch);
  await touch.goto("https://archive.test/");
  await touch.waitForSelector('#ca-status[data-state="ready"]', {state:"attached"});
  await touch.locator("#ca-open-more").tap();
  await touch.locator("#ca-open-menu [data-capture]").waitFor();
  assert(await touch.isVisible("#ca-picker"));
  assert(await touch.locator("#ca-open-menu").evaluate(el => {
    const box = el.getBoundingClientRect();
    return box.left >= 0 && box.right <= innerWidth && el.scrollWidth <= el.clientWidth;
  }), "import menu overflow");
  await touch.locator("#ca-open-more").tap();
  await touch.locator(".ca-hint-key").tap();
  await touch.locator("#ca-immersive").tap();
  await touch.locator("#ca-exit").tap();
  const original = await touch.locator("#ca-original").boundingBox();
  const cdp = await touch.context().newCDPSession(touch);
  await cdp.send("Input.dispatchTouchEvent", {type:"touchStart", touchPoints:[{x:original.x+5,y:original.y+5}]});
  await touch.waitForSelector('#ca-original[aria-pressed=true]');
  await cdp.send("Input.dispatchTouchEvent", {type:"touchEnd", touchPoints:[]});
  await touch.waitForSelector('#ca-original[aria-pressed=false]');
  assert(await touch.locator(".ca-tools").evaluate(el=>el.scrollWidth<=el.clientWidth),"toolbar overflow");
  assert(await touch.locator(".ca-tune").evaluate(el=>el.clientHeight<64),"Adjust wrapped");
  await touch.locator("#still-input").setInputFiles({
    name:"broken.png", mimeType:"image/png", buffer:Buffer.from("broken")
  });
  await touch.locator("#ca-toast[data-tone=error]").getByText(/Try a PNG/).waitFor();
  await touch.locator("#still-input").setInputFiles(path.resolve("sample.png"));
  await touch.locator('#ca-studio[data-name="sample.png"]').waitFor();
  await touch.locator(".ca-more").tap();
  await touch.locator("#ca-options").waitFor();
  assert(await touch.evaluate(() => [".ca-bar",".ca-tools","#ca-options"].every(s=>{
    const el=document.querySelector(s);
    return el.scrollWidth <= el.clientWidth;
  })), "touch overflow");
  await touch.locator("#ca-options .ca-link").first().tap();
  await touch.locator("#ca-options").waitFor({state:"hidden"});
  await touch.setViewportSize({width:390,height:844});
  assert(await touch.evaluate(() => [".ca-bar",".ca-tools",".ca-tune"].every(s=>{
    const el=document.querySelector(s);
    return el.scrollWidth <= el.clientWidth;
  })), "390px toolbar overflow");
  assert(await touch.locator(".ca-tools button, .ca-more, #ca-columns").evaluateAll(controls =>
    controls.every(el => el.getBoundingClientRect().height >= 44)), "short touch targets");
  await touch.close();
  console.log("Startup, reduced motion, drop hints, shortcuts, focused download, selected style and touch drawer passed.");
  console.log("Editor smoke passed, including saved recipe, split import, history, original, zoom, PNG and narrow layouts.");
}

(async () => {
  const browser = await chromium.launch({executablePath:process.env.CHROME, args:["--enable-unsafe-swiftshader"]});
  try { await check(browser, process.argv[2] || "dist", process.argv[3]); }
  finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
