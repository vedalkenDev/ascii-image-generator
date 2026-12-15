// node scripts/motion-smoke.cjs <dist> [screenshots]
const { chromium } = require("playwright-core");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

async function check(browser, reduced) {
  const page = await browser.newPage({
    viewport: {width:1280, height:800},
    reducedMotion: reduced ? "reduce" : "no-preference"
  });
  page.setDefaultTimeout(12000);
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  await page.route("**/*", route => {
    const url = new URL(route.request().url());
    const file = path.join(process.argv[2],url.pathname.slice(1) || "index.html");
    return url.origin === "https://archive.test" && fs.existsSync(file)
      ? route.fulfill({path:file}) : route.abort();
  });
  const shot = async name => {
    if (!process.argv[3]) return;
    await page.evaluate(() => Promise.all(document.getAnimations()
      .filter(a => a instanceof CSSTransition).map(a => a.finished.catch(() => {}))));
    await page.screenshot({path:path.join(process.argv[3],name + (reduced ? "-reduced":"") + ".png")});
  };
  await page.goto("https://archive.test");
  await page.waitForSelector("#ca-studio[data-recipe]:enabled");
  await page.evaluate(() => {
    window.effects = [];
    document.addEventListener("animationstart",event => window.effects.push(event.animationName));
    document.addEventListener("input",event => {
      if (event.target.id === "ca-brightness" && event.target.valueAsNumber === 0) {
        window.pulse = document.querySelector("#ca-brightness-number").getAnimations()
          .some(animation => animation instanceof Animation && !(animation instanceof CSSTransition));
      }
    });
  });
  const title = page.locator(".ca-title");
  const bounds = await title.boundingBox();
  await title.hover();
  assert.deepEqual(await title.boundingBox(),bounds);
  assert.equal(await title.evaluate(el => getComputedStyle(el,"::after").animationName !== "none"), !reduced);

  const recipe = () => page.getAttribute("#ca-studio","data-recipe");
  // Keep Auto detail from changing the recipe on the phone resize.
  await page.fill("#ca-columns-number","96");
  await page.press("#ca-columns-number","Enter");
  await page.waitForFunction(() => document.querySelector("#ca-studio").dataset.recipe.includes("|96|"));
  const style = name => page.locator('[data-glyph="' + name + '"]');
  await page.waitForSelector(".ca-style img.ca-glyph");
  assert.equal(await page.locator("#ca-resolve").count(),0);
  // Hold a frame to make interruption deterministic even on a slow test machine.
  const freeze = await page.addStyleTag({content:"#ca-resolve { animation-play-state:paused; animation-delay:-50ms; }"});
  await page.locator("#ca-columns-number").blur();
  await page.keyboard.press("4");
  await page.waitForFunction(() => document.querySelector("#ca-studio").dataset.recipe.includes("|amber-crt|"));
  if (!reduced) {
    await page.waitForFunction(() => window.effects.includes("ca-resolve"));
    await shot("style-change");
  }
  await page.keyboard.press("Control+z");
  assert.equal(await page.locator("#ca-resolve").count(),0,"Undo must interrupt the transition");
  await freeze.evaluate(el => el.remove());
  await page.waitForFunction(() => document.querySelector("#ca-studio").dataset.recipe.includes("|terminal|"));
  for (const name of ["colour","spectrum","terminal","amber-crt"]) await style(name).click();
  await page.waitForFunction(() => document.querySelector("#ca-studio").dataset.recipe.includes("|amber-crt|"));
  const chosen = await recipe();
  const download = page.waitForEvent("download");
  await page.click("#ca-export");
  const bytes = fs.readFileSync(await (await download).path());
  assert.equal(bytes.toString("ascii",1,4),"PNG");
  await page.waitForSelector("#ca-toast[data-tone=done]");
  await page.waitForSelector("#ca-resolve",{state:"detached"});
  if (!reduced) await page.waitForFunction(() => window.effects.includes("render-check"));
  const effects = await page.evaluate(() => window.effects);
  assert.equal(effects.includes("ca-resolve"),!reduced,"Style transition");
  assert.equal(effects.includes("render-check"),!reduced,"Export confirmation");
  assert.equal(await recipe(),chosen);
  await page.click("#ca-undo");
  await page.waitForFunction(() => document.querySelector("#ca-studio").dataset.recipe.includes("|terminal|"));

  await page.click("#ca-adjust");
  const brightness = page.locator("#ca-brightness");
  await brightness.focus();
  for (const [key,value] of [["ArrowLeft",-.01],["ArrowRight",0],["ArrowRight",.01]]) {
    await brightness.press(key);
    assert.equal(Number(await brightness.inputValue()),value);
  }
  await page.keyboard.press("Escape");
  assert.equal(await page.evaluate(() => window.pulse),!reduced,"Neutral slider feedback");
  await page.waitForFunction(() => document.querySelector("#ca-studio").dataset.recipe.includes("brightness=0.01|"));
  const current = await recipe();
  const dt = await page.evaluateHandle(() => {
    const dataTransfer = new DataTransfer();
    dataTransfer.setData("text/uri-list","https://example.org/picture.png");
    document.body.dispatchEvent(new DragEvent("dragenter",{bubbles:true,dataTransfer}));
    return dataTransfer;
  });
  const save = page.locator("#ca-drop-save");
  await save.waitFor();
  const grid = selector => page.locator(selector).evaluate(el => getComputedStyle(el,"::before").animationName);
  assert.equal(await grid(".ca-drop-edit"),reduced ? "none":"drop-grid");
  await save.dispatchEvent("dragover",{dataTransfer:dt});
  await page.waitForSelector("#ca-app[data-drag-save]");
  assert.equal(await grid(".ca-drop-edit"),"none");
  assert.equal(await grid("#ca-drop-save"),reduced ? "none":"drop-grid");
  await shot("library-drop");
  await page.setViewportSize({width:360,height:660});
  await shot("phone-drop");
  assert(await save.evaluate(el => {
    const b = el.getBoundingClientRect();
    return document.elementFromPoint(b.x+b.width/2,b.y+b.height/2) === el;
  }));
  await page.dispatchEvent("body","dragend",{dataTransfer:dt});
  await save.waitFor({state:"hidden"});
  assert.equal(await recipe(),current);

  await page.click("#ca-inbox");
  const tab = name => page.click('#inbox nav [data-view="' + name + '"]');
  const illustration = page.locator('#inbox .library-art[aria-hidden=true]:visible');
  const drawings = new Set();
  for (const view of ["pictures","projects","looks"]) {
    await tab(view);
    await page.waitForSelector("#inbox[data-view=" + view + "]");
    await illustration.waitFor();
    drawings.add(await illustration.textContent());
    await shot("phone-" + view);
    assert(await page.locator("#inbox").evaluate(el => el.scrollWidth <= el.clientWidth + 1),view);
  }
  assert.equal(drawings.size,3);
  await page.fill("#ca-recipe-name","Night");
  await page.click("#ca-recipe-save");
  await page.locator("#library-looks .ca-look").first().waitFor();
  await illustration.waitFor({state:"hidden"});
  await tab("pictures");
  await page.setInputFiles("#inbox-files",path.resolve("sample.png"));
  await page.locator("#inbox-sheet .inbox-open").first().waitFor();
  await page.locator("#inbox-empty").waitFor({state:"hidden"});
  await page.locator("#inbox-sheet .inbox-open").first().click();
  await page.waitForSelector('#ca-studio[data-name="sample.png"]:enabled');
  await page.setViewportSize({width:1280,height:800});
  await page.click("#ca-studio");
  await page.click("#studio #save");
  await page.getByText("Edition saved in this browser.").waitFor();
  await page.click("#ca-inbox");
  await page.locator("#library-projects article").first().waitFor();
  await illustration.waitFor({state:"hidden"});
  assert.deepEqual(errors,[]);
  await page.close();
  return bytes;
}

(async () => {
  const browser = await chromium.launch({headless:true, executablePath:process.env.CHROME, args:["--enable-unsafe-swiftshader"]});
  try {
    const normal = await check(browser,false);
    const reduced = await check(browser,true);
    assert(normal.equals(reduced),"Motion must never change exported pixels");
    console.log("Style changes, undo, export parity, slider steps, drop targets and narrow Library passed.");
  } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
