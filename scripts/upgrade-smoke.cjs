// node scripts/upgrade-smoke.cjs <previous release> <candidate release>
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { chromium } = require("playwright-core");

async function upgrade(browser, previous, candidate) {
  const page = await browser.newPage({viewport:{width:1280,height:800}});
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  let root = previous;
  await page.route("https://archive.test/**", route => {
    const file = path.join(root, new URL(route.request().url()).pathname.slice(1) || "index.html");
    return fs.existsSync(file) ? route.fulfill({path:file}) : route.abort();
  });
  const ready = () => page.waitForSelector("#ca-studio[data-recipe]:enabled");
  const artwork = () => page.evaluate(async () => {
    const {name,width,height,recipe,layout} = document.querySelector("#ca-studio").dataset;
    const pixels = window.wasmBindings.studio_pixels();
    const digest = Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",pixels)));
    return {name,width,height,recipe,caption:JSON.parse(layout || "{}").caption,digest};
  });
  await page.goto("https://archive.test");
  await ready();
  await page.click("#ca-inbox");
  await page.check("#library-recovery input");
  await page.click("#inbox-close");
  await page.setInputFiles("#still-input",path.resolve("sample.png"));
  await page.waitForSelector('#ca-studio[data-name="sample.png"]:enabled');
  await page.click('[data-glyph="terminal"]');
  await page.fill("#ca-columns-number","120");
  await page.press("#ca-columns-number","Enter");
  await page.click("#ca-adjust");
  await page.click("#ca-focus-controls summary");
  await page.fill("#ca-focus-number","0.7");
  await page.press("#ca-focus-number","Enter");
  await page.waitForFunction(()=>document.querySelector("#ca-studio").dataset.recipe.includes("|focus=0.7|"));
  await page.fill("#ca-recipe-name","Pre-upgrade");
  await page.click("#ca-recipe-save");
  await page.keyboard.press("Escape");
  await page.click("#ca-studio");
  await page.click("#studio [aria-label=Layout]");
  await page.click("#studio-type summary");
  await page.fill("#studio [name=caption]","First edition");
  await page.press("#studio [name=caption]","Tab");
  await page.waitForFunction(async () => (await (await import("/studio/archive.js")).read("draft"))?.layout.caption==="First edition");
  const original = await artwork();
  await page.click("#studio #save");
  await page.getByText("Edition saved in this browser.").waitFor();
  await page.click("#ca-inbox");
  const click = name => page.getByRole("button",{name,exact:true}).click();
  await click("Project and style files");
  const [project] = await Promise.all([page.waitForEvent("download"),click("Save project file")]);
  const buffer = fs.readFileSync(await project.path());

  // Keep the same origin and browser storage across the release boundary.
  root = candidate;
  await page.reload();
  await ready();
  await page.waitForSelector('#ca-studio[data-name="sample.png"]',{state:"attached"});
  assert.deepEqual(await artwork(),original);
  await page.click("#ca-adjust");
  const savedLook = page.getByRole("button",{name:"Apply Pre-upgrade",exact:true});
  await savedLook.scrollIntoViewIfNeeded();
  await savedLook.locator("img").waitFor();
  assert.equal(await savedLook.getAttribute("data-recipe"),original.recipe);
  await page.keyboard.press("Escape");
  await page.click('[data-glyph="spectrum"]');
  await page.waitForFunction(()=>document.querySelector("#ca-studio").dataset.recipe.includes("|spectrum|"));
  await page.click("#ca-studio");
  await page.click("#ca-inbox");
  await click("First edition");
  await page.waitForFunction(r=>document.querySelector("#ca-studio").dataset.recipe===r,original.recipe);
  assert.deepEqual(await artwork(),original);
  await page.click("#ca-studio");
  await page.setInputFiles("#still-input",{
    name:"replacement.png", mimeType:"image/png",
    buffer:await page.locator("#the_canvas_id").screenshot()
  });
  await page.waitForSelector('#ca-studio[data-name="replacement.png"]');
  assert.notDeepEqual((await artwork()).digest,original.digest);
  await page.click("#ca-studio");
  await page.click("#ca-inbox");
  await click("Project and style files");
  await page.locator("#controls input[type=file]").setInputFiles({name:"legacy.cosmic",buffer,mimeType:"application/octet-stream"});
  await page.getByText(/Restored. Save an edition/).waitFor();
  assert.deepEqual(await artwork(),original);
  assert.deepEqual(errors,[]);
  console.log("Draft, named look, edition and portable project survived upgrade with original pixels.");
}

(async()=>{
  const browser = await chromium.launch({headless:true,executablePath:process.env.CHROME,args:["--enable-unsafe-swiftshader"]});
  try { await upgrade(browser,...process.argv.slice(2)); } finally { await browser.close(); }
})().catch(error=>{console.error(error);process.exitCode=1});
