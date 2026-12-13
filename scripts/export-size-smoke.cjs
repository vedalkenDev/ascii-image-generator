const engines = require("playwright-core");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const [dist, out, engine = "chromium"] = process.argv.slice(2);

async function run(browser) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  page.setDefaultTimeout(20000);
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  await page.route("https://archive.test/**", route => {
    const url = new URL(route.request().url());
    const file = path.join(dist, url.pathname.slice(1) || "index.html");
    return fs.existsSync(file) ? route.fulfill({ path: file }) : route.abort();
  });
  // Capture the blob at the clipboard boundary without changing the system clipboard.
  await page.addInitScript(() => {
    if (navigator.clipboard && window.ClipboardItem) {
      Object.defineProperty(navigator.clipboard, "write", { value: async items => {
        const blob = await items[0].getType("image/png");
        window.copied = Array.from(new Uint8Array(await blob.arrayBuffer()));
      } });
    }
  });
  const click = selector => page.locator(selector).click();
  const choose = (name, value) => click(`#ca-export-menu input[name="${name}"][value="${value}"]`);
  const output = text => page.waitForFunction(t => document.querySelector("#ca-output").textContent.includes(t), text);
  const download = async selector => {
    const [file] = await Promise.all([page.waitForEvent("download"), click(selector)]);
    return fs.readFileSync(await file.path());
  };
  const proof = async (width, height, alpha) => {
    await output(`${width} × ${height} px`);
    await click("#ca-proof");
    await page.locator("#file-proof a").waitFor();
    const actual = await page.locator("#file-proof img").evaluate(async img => {
      await img.decode();
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = 1;
      const ctx = canvas.getContext("2d");
      ctx.drawImage(img, 0, 0);
      return [img.naturalWidth, img.naturalHeight, ctx.getImageData(0, 0, 1, 1).data[3]];
    });
    assert.deepEqual(actual, [width, height, alpha]);
    const bytes = await download("#file-proof a");
    assert(bytes.length > 100);
    await page.keyboard.press("Escape");
    await page.locator("#file-proof").waitFor({ state: "hidden" });
    return bytes;
  };

  await page.goto("https://archive.test");
  await page.waitForSelector("#ca-studio[data-recipe]:enabled");
  await page.locator("#still-input").setInputFiles(path.resolve("sample.png"));
  await page.waitForSelector('#ca-studio[data-name="sample.png"]');
  await click(".ca-caret");
  await choose("size-mode", "custom");
  const width = page.locator('[name="export-width"]');
  const height = page.locator('[name="export-height"]');
  for (const invalid of ["", "0", "-2", "1.5", "16384", "16000"]) {
    await width.fill(invalid);
    await page.waitForSelector("#ca-output[data-error]");
    for (const selector of ["#ca-export", "#ca-download", "#ca-proof", 'button[name=copy][value=image]']) {
      assert(await page.locator(selector).isDisabled(), selector);
    }
  }
  await choose("format", "txt");
  await output("characters");
  assert(await page.locator("#ca-size").isHidden());
  assert(await page.locator("#ca-download").isEnabled());
  await choose("format", "png");
  await width.fill("317");
  await height.fill("891");
  await output("317 × 891 px");
  await click('input[name="transparent"]');
  const copy = page.locator('button[name=copy][value=image]');
  if (await copy.isEnabled()) {
    await copy.click();
    await page.waitForFunction(() => !!window.copied);
  }
  const png = await proof(317, 891, 0);
  assert.deepEqual([png.readUInt32BE(16), png.readUInt32BE(20)], [317, 891]);
  assert(png.equals(await download("#ca-export")), "preview and quick download differ");
  const copied = await page.evaluate(() => window.copied);
  if (copied) assert(png.equals(Buffer.from(copied)), "copied PNG differs");

  for (const [ext, alpha] of [["webp", 0], ["jpg", 255], ["svg", 0]]) {
    await click(".ca-caret");
    await choose("format", ext);
    await page.waitForFunction(e => document.querySelector("#ca-proof").dataset.name.endsWith("." + e), ext);
    await proof(317, 891, alpha);
  }
  await page.setViewportSize({ width: 360, height: 640 });
  await click(".ca-caret");
  await choose("format", "png");
  await width.waitFor();
  fs.mkdirSync(out, { recursive: true });
  for (const mode of ["custom", "print"]) {
    await choose("size-mode", mode);
    await page.locator(mode === "custom" ? "#ca-custom" : "#ca-print").waitFor();
    const menu = page.locator("#ca-export-menu");
    await menu.evaluate(el => Promise.all(el.getAnimations().map(a => a.finished)));
    assert(await menu.evaluate(el => el.scrollWidth <= el.clientWidth + 1));
    await page.screenshot({ path: path.join(out, engine + "-export-" + mode + ".png") });
  }
  for (const [paper, w, h] of [["a4", 2480, 3508], ["a5", 1748, 2480], ["letter", 2550, 3300]]) {
    await choose("export-paper", paper);
    await choose("orientation", "portrait");
    await output(`${w} × ${h} px`);
    await choose("orientation", "landscape");
    await output(`${h} × ${w} px`);
  }
  const print = await proof(3300, 2550, 0);
  assert.deepEqual([print.readUInt32BE(16), print.readUInt32BE(20)], [3300, 2550]);
  const phys = print.indexOf("pHYs");
  assert(phys > 0);
  assert.deepEqual([print.readUInt32BE(phys+4), print.readUInt32BE(phys+8), print[phys+12]], [11811, 11811, 1]);
  assert.deepEqual(errors, []);
  console.log(engine, "custom, print, transparency, validation, mobile and download bytes passed");
}

(async () => {
  const browser = await engines[engine].launch(engine === "chromium"
    ? { executablePath: process.env.CHROME, args: ["--enable-unsafe-swiftshader"] } : {});
  try { await run(browser); } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
