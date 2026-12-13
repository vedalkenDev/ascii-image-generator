const { chromium } = require("playwright-core");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

async function test(browser, dist) {
  const page = await browser.newPage({viewport:{width:1280,height:800}});
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  page.setDefaultTimeout(20000);
  await page.route("**/*", route => {
    const url = new URL(route.request().url());
    const file = path.join(dist, url.pathname.slice(1) || "index.html");
    return fs.existsSync(file) ? route.fulfill({path:file}) : route.abort();
  });
  await page.goto("https://archive.test/");
  const finish = page.locator("#ca-studio");
  const inspector = page.locator("#studio");
  const preview = page.locator("#stage canvas").first();
  const tab = name => inspector.getByRole("button",{name,exact:true}).click();
  const processShown = name => page.waitForSelector(`#stage canvas[data-process="${name}"]`);
  await page.waitForSelector("#ca-studio[data-recipe]:enabled");
  await finish.click();
  await processShown("Editor");
  assert.equal(await finish.getAttribute("aria-expanded"), "true");
  assert.equal(await page.locator("dialog[open]").count(), 0);
  for (const selector of ["#ca-inbox","#ca-undo","#ca-redo",".ca-dock","#print"]) {
    assert(await page.locator(selector).isVisible(), selector);
  }
  assert(await page.locator("#ca-export").isHidden());
  const art = await preview.boundingBox();
  const side = await inspector.boundingBox();
  assert(art.width > 0 && art.x + art.width <= side.x + 1);
  await tab("Layout");
  await inspector.locator("[name=size]").selectOption({index:4});
  await tab("Press");
  await tab("Riso");
  await processShown("Riso");
  await page.keyboard.press("3");
  await processShown("Editor");
  await page.waitForSelector('.ca-style input[value="2"]:checked',{state:"attached"});
  await page.click("#ca-undo");
  await processShown("Riso");
  await page.click("#ca-redo");
  await processShown("Editor");

  const visiblePrint = await preview.evaluate(async canvas => {
    const blob = await new Promise(resolve => canvas.toBlob(resolve));
    return Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", await blob.arrayBuffer())));
  });
  const [file] = await Promise.all([page.waitForEvent("download"), page.click("#print")]);
  assert.match(file.suggestedFilename(), /-print\.png$/);
  const png = fs.readFileSync(await file.path());
  assert.deepEqual([...require("node:crypto").createHash("sha256").update(png).digest()], visiblePrint);
  assert.deepEqual([png.readUInt32BE(16), png.readUInt32BE(20)], [1350,2400]);
  await page.click("#ca-inbox");
  await page.waitForSelector("#inbox[open][data-view=projects]");
  await page.click("#inbox-close");
  assert(await inspector.isVisible());

  await page.setViewportSize({width:360,height:640});
  await tab("Motion");
  assert(await page.locator("#print").isHidden());
  assert(await page.locator("#ca-export").isHidden());
  const mobile = await inspector.boundingBox();
  const image = await preview.boundingBox();
  assert(image.height > 0 && image.y + image.height <= mobile.y);
  assert(mobile.y + mobile.height <= 641);
  assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await tab("Play");
  await page.waitForSelector("#motion-preview:visible");
  await page.keyboard.press("Escape");
  assert.equal(await finish.getAttribute("aria-expanded"), "false");
  assert.equal(await page.locator("#motion-preview").count(), 0);
  assert(await page.locator("#ca-export").isVisible());
  assert(await inspector.isHidden());
  await finish.click();
  await tab("Layout");
  assert.equal(await inspector.locator("[name=size]").inputValue(), "Story · 9∶16");
  await finish.click();
  assert(await inspector.isHidden());
  assert.deepEqual(errors, []);
  console.log("Workspace, shared history, print export and compact motion controls passed.");
}

(async () => {
  const browser = await chromium.launch({executablePath:process.env.CHROME,args:["--enable-unsafe-swiftshader"]});
  try { await test(browser, process.argv[2]); } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
