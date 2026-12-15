// NODE_PATH=<playwright-core parent> node scripts/share-look-smoke.cjs <Trunk dist>
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const {chromium} = require("playwright-core");

const base = "https://archive.test/tools/ascii/";
const errors = [];
async function profile(browser, url) {
  const page = await browser.newPage();
  page.on("pageerror", error => errors.push(error.message));
  await page.route("**/*", route => {
    const request = route.request();
    if (request.method() !== "GET" || !request.url().startsWith(base)) {
      errors.push(request.url());
      return route.abort();
    }
    const file = path.join(process.argv[2], new URL(request.url()).pathname.slice("/tools/ascii/".length) || "index.html");
    return fs.existsSync(file) ? route.fulfill({path:file}) : route.abort();
  });
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "clipboard", {value:{async writeText(text) {
      if (window.denyCopy) throw Error("Denied");
      window.copied = text;
    }}});
  });
  await page.goto(url);
  await page.waitForSelector("#ca-studio[data-recipe]:enabled");
  return page;
}

async function run(browser) {
  const sender = await profile(browser, base + "?private=1");
  const columns = await sender.inputValue("#ca-columns-number") === "167" ? "171" : "167";
  await sender.fill("#ca-columns-number", columns);
  await sender.press("#ca-columns-number", "Tab");
  await sender.waitForFunction(value => document.querySelector("#ca-studio").dataset.recipe.split("|")[2] === value, columns);
  const recipe = await sender.getAttribute("#ca-studio","data-recipe");
  await sender.click("#ca-adjust");
  await sender.fill("#ca-recipe-name", "Private name");
  await sender.click("#ca-recipe-save");
  await sender.click("#ca-share-look");
  await sender.click("#ca-copy-look");
  const link = await sender.evaluate(() => window.copied);
  assert.equal(link, base + "#ascii-look=1:" + encodeURIComponent(recipe));
  const download = sender.waitForEvent("download");
  await sender.click("#ca-look-dialog a[download]");
  const file = await download;
  assert.equal(file.suggestedFilename(), "look.cosmic-look");
  const buffer = fs.readFileSync(await file.path());
  assert.equal(buffer.toString(), new URL(link).hash);
  await sender.keyboard.press("Escape");
  if (await sender.isVisible("#ca-options")) await sender.keyboard.press("Escape");
  await sender.click("#ca-undo");
  await sender.waitForFunction(value => document.querySelector("#ca-studio").dataset.recipe !== value, recipe);
  await sender.click("#ca-inbox");
  await sender.click('#inbox nav [data-view="looks"]');
  await sender.getByRole("button", {name:"Share Private name"}).click();
  await sender.evaluate(() => window.denyCopy = true);
  await sender.click("#ca-copy-look");
  await sender.getByText("Copy the selected link manually.").waitFor();
  assert.equal(await sender.locator("#ca-look-dialog input").evaluate(el =>
    el.value.slice(el.selectionStart, el.selectionEnd)), link);
  await sender.close();

  const page = await profile(browser, link);
  const current = () => page.getAttribute("#ca-studio", "data-recipe");
  const waitFor = value => page.waitForFunction(value => document.querySelector("#ca-studio").dataset.recipe === value, value);
  const preview = () => page.waitForSelector("#ca-look-dialog figure[data-drawn] img");
  await preview();
  const original = await current();
  assert.notEqual(original, recipe);
  assert.equal(page.url(), base);
  const key = "cosmic.named-recipe.Local";
  const saved = () => page.evaluate(key => localStorage.getItem(key), key);
  assert.equal(await saved(), null);
  await page.fill('[aria-label="Local look name"]', "Local");
  await page.click("#ca-look-dialog form button");
  assert.equal(await saved(), recipe);
  assert.equal(await current(), original);
  await page.reload();
  await page.waitForSelector("#ca-studio[data-recipe]:enabled");
  assert.equal(await page.locator("#ca-look-dialog[open]").count(), 0);
  await page.evaluate(link => location.hash = new URL(link).hash, link);
  await preview();
  await page.click("#ca-look-apply");
  await waitFor(recipe);
  await page.click("#ca-undo");
  await waitFor(original);

  await page.evaluate(() => location.hash = "#ascii-look=1:bad");
  await page.getByText("Invalid or unsupported look link.").waitFor();
  await page.keyboard.press("Escape");
  await page.click("#ca-inbox");
  await page.click('#inbox nav [data-view="looks"]');
  await page.fill("#ca-recipe-name", "Original");
  await page.click("#ca-recipe-save");
  await page.click("#ca-import-look");
  const choose = buffer => page.setInputFiles("#ca-look-dialog input[type=file]",
    {name:"look.cosmic-look", mimeType:"text/plain", buffer});
  await choose(Buffer.alloc(5000));
  await page.getByText("Choose a valid .cosmic-look file.").waitFor();
  assert.equal(await current(), original);
  await choose(buffer);
  await preview();
  await page.fill('[aria-label="Local look name"]', "Original");
  await page.click("#ca-look-dialog form button");
  await page.getByText("That name is taken. Choose another.").waitFor();
  assert.equal(await page.evaluate(() => localStorage.getItem("cosmic.named-recipe.Original")), original);
  await page.keyboard.press("Escape");
  assert.equal(await current(), original);
  await page.click("#ca-import-look");
  await page.fill('[aria-label="Paste look link"]', link);
  await page.click("#ca-look-dialog form button");
  await preview();
  assert.equal(await current(), original);
  await page.click("#ca-look-apply");
  await waitFor(recipe);
  assert.deepEqual(errors, []);
  console.log("Cross-profile sharing, file and link previews, clipboard fallback, invalid input and undo passed.");
}

(async () => {
  const browser = await chromium.launch({headless:true, executablePath:process.env.CHROME, args:["--enable-unsafe-swiftshader"]});
  try { await run(browser); } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
