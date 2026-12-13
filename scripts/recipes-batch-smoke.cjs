// NODE_PATH=<playwright-core parent> node scripts/recipes-batch-smoke.cjs <Trunk dist>
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const {chromium} = require("playwright-core");

async function run(browser) {
  const page = await browser.newPage({viewport:{width:1280, height:800}});
  const errors = [];
  page.on("pageerror", error => { errors.push(error.message); console.error(error); });
  await page.route("https://archive.test/**", route => {
    const file = path.join(process.argv[2], new URL(route.request().url()).pathname.slice(1) || "index.html");
    return fs.existsSync(file) ? route.fulfill({path:file}) : route.abort();
  });
  const recipe = () => page.getAttribute("#ca-studio", "data-recipe");
  const waitRecipe = value => page.waitForFunction(value => document.querySelector("#ca-studio").dataset.recipe === value, value);
  const openRecipes = async () => {
    await page.click(".ca-more");
    if (!await page.isVisible("#ca-recipe-name")) await page.click("#ca-recipes summary");
  };
  const save = async name => {
    await page.fill("#ca-recipe-name", name);
    await page.press("#ca-recipe-name", "Enter");
    assert.equal(await page.innerText("#ca-recipe-list option:checked"), name);
  };
  await page.goto("https://archive.test");
  await page.waitForSelector("#ca-studio[data-recipe]:enabled");
  const first = await recipe();
  await openRecipes();
  await page.click("#ca-save-recipe");
  await save("Original");
  await page.keyboard.press("Escape");
  const cols = await page.inputValue("#ca-columns") === "166" ? "170" : "166";
  await page.fill("#ca-columns-number", cols);
  await page.press("#ca-columns-number", "Tab");
  await page.waitForFunction(first => document.querySelector("#ca-studio").dataset.recipe !== first, first);
  const second = await recipe();
  await openRecipes();
  await save("High detail");
  assert(await page.isEnabled("#ca-apply-recipe"), "named save preserved quick save");
  await page.reload();
  await page.waitForSelector("#ca-studio[data-recipe]:enabled");
  const initial = await recipe();
  const name = initial === second ? "Original" : "High detail";
  const target = initial === second ? first : second;
  await openRecipes();
  assert.equal(await page.locator("#ca-recipe-list option").count(), 2);
  await page.selectOption("#ca-recipe-list", {label:name});
  const layout = await page.getAttribute("#ca-studio", "data-layout");
  await page.click("#ca-recipe-apply");
  await waitRecipe(target);
  assert.equal(await page.getAttribute("#ca-studio", "data-layout"), layout);
  await page.keyboard.press("Escape");
  await page.click("#ca-undo");
  await waitRecipe(initial);
  await openRecipes();
  await page.selectOption("#ca-recipe-list", {label:"Original"});
  page.once("dialog", dialog => dialog.dismiss());
  await page.click("#ca-recipe-remove");
  assert.equal(await page.locator("#ca-recipe-list option").count(), 2);
  page.once("dialog", dialog => dialog.accept());
  await page.click("#ca-recipe-remove");
  await page.keyboard.press("Escape");
  await page.reload();
  await page.waitForSelector("#ca-studio[data-recipe]:enabled");
  assert.equal(await page.locator("#ca-recipe-list option").count(), 1);
  console.log("Named variations, quick save, reload, apply, undo and confirmed removal passed.");
  assert.deepEqual(errors, []);
}

(async () => {
  const browser = await chromium.launch({executablePath:process.env.CHROME, args:["--enable-unsafe-swiftshader"]});
  try { await run(browser); } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
