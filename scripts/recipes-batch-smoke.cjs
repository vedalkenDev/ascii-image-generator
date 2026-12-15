// NODE_PATH=<playwright-core parent> node scripts/recipes-batch-smoke.cjs <Trunk dist>
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const {execFileSync} = require("node:child_process");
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
    await page.click("#ca-adjust");
    await page.waitForSelector("#ca-recipe-name");
  };
  const save = async name => {
    await page.fill("#ca-recipe-name", name);
    await page.press("#ca-recipe-name", "Enter");
    await page.getByRole("button", {name:`Apply ${name}`, exact:true}).waitFor();
  };
  await page.goto("https://archive.test");
  await page.waitForSelector("#ca-studio[data-recipe]:enabled");
  const first = await recipe();
  const quickKey = "cosmic-archive.recipe." + first.split("|")[1];
  await page.evaluate(([key, value]) => localStorage.setItem(key, value), [quickKey, first]);
  await page.reload();
  await page.waitForSelector("#ca-studio[data-recipe]:enabled");
  await openRecipes();
  assert.equal(await page.getByRole("button", {name:"Save look"}).count(), 1);
  assert.equal(await page.locator(".ca-look").evaluate(button => button.value), quickKey);
  await save("Original");
  await page.keyboard.press("Escape");
  const cols = await page.inputValue("#ca-columns") === "166" ? "170" : "166";
  await page.fill("#ca-columns-number", cols);
  await page.press("#ca-columns-number", "Tab");
  await page.waitForFunction(first => document.querySelector("#ca-studio").dataset.recipe !== first, first);
  // Save an extended recipe. The ZIP check below compares each result against
  // a direct render with the full character ramp, palette and column count.
  await page.click("#ca-adjust");
  await page.click('[aria-controls="adjust-shape"]');
  await page.click("#ca-placement summary");
  const ramp = " .-|/\\o#@";
  await page.fill("#ca-ramp", ramp);
  await page.click("#ca-directional");
  await page.fill("#ca-edge-number", "0.75");
  await page.press("#ca-edge-number", "Enter");
  await page.click('[aria-controls="adjust-texture"]');
  await page.click('input[name=dither][value="4"]');
  await page.click('[aria-controls="adjust-colour"]');
  await page.click('input[name=colour][value="8"]');
  await page.waitForFunction(hex => {
    const value = document.querySelector("#ca-studio").dataset.recipe;
    return ["ramp=" + hex, "directional=true", "edge=0.75", "dither=Atkinson", "|Gradient|"]
      .every(field => value.includes(field));
  }, Buffer.from(ramp).toString("hex"));
  await page.click('[aria-controls="adjust-light"]');
  await page.click("#ca-focus-controls summary");
  await page.fill("#ca-focus-number", "0.85");
  await page.press("#ca-focus-number", "Enter");
  await page.waitForFunction(() => document.querySelector("#ca-studio").dataset.recipe.includes("|focus=0.85|"));
  const second = await recipe();
  await page.keyboard.press("Escape");
  await openRecipes();
  await save("High detail");
  const high = page.getByRole("button", {name:"Apply High detail"});
  async function checkSavedThumbnail() {
    await high.scrollIntoViewIfNeeded();
    await high.locator("img").waitFor();
    assert(await high.evaluate(async (button, recipe) => {
      const image = button.querySelector("img");
      await image.decode();
      const {width, height} = document.querySelector("#ca-studio").dataset;
      const api = window.wasmBindings;
      const png = api.studio_render(api.studio_pixels(), +width, +height, recipe, 640);
      const expected = await createImageBitmap(new Blob([png], {type:"image/png"}));
      const canvas = document.createElement("canvas");
      canvas.width = expected.width;
      canvas.height = expected.height;
      canvas.getContext("2d").drawImage(expected, 0, 0);
      expected.close();
      return image.src === canvas.toDataURL();
    }, second), "saved thumbnail matches the current picture at full columns");
  }
  await checkSavedThumbnail();
  const quick = page.locator(".ca-look").filter({hasText:"(quick save)"});
  assert.equal(await quick.locator("..").locator(".ca-look-remove").count(), 0);
  await quick.click();
  await waitRecipe(first);
  assert.equal(await page.evaluate(key => localStorage.getItem(key), quickKey), first);
  await page.reload();
  await page.waitForSelector("#ca-studio[data-recipe]:enabled");
  const initial = await recipe();
  const name = initial === second ? "Original" : "High detail";
  const target = initial === second ? first : second;
  await openRecipes();
  assert.equal(await page.locator(".ca-look").count(), 3);
  const layout = await page.getAttribute("#ca-studio", "data-layout");
  await page.getByRole("button", {name:`Apply ${name}`, exact:true}).click();
  await waitRecipe(target);
  assert.equal(await page.getAttribute("#ca-studio", "data-layout"), layout);
  await page.keyboard.press("Escape");
  await page.click("#ca-undo");
  await waitRecipe(initial);
  await openRecipes();
  const remove = page.getByRole("button", {name:"Remove Original", exact:true});
  page.once("dialog", dialog => dialog.dismiss());
  await remove.click();
  assert.equal(await page.locator(".ca-look").count(), 3);
  page.once("dialog", dialog => dialog.accept());
  await remove.click();
  await page.keyboard.press("Escape");
  await page.reload();
  await page.waitForSelector("#ca-studio[data-recipe]:enabled");
  assert.equal(await page.locator(".ca-look").count(), 2);
  console.log("Named variations, quick save, reload, apply, undo and confirmed removal passed.");
  const source = await page.getAttribute("#ca-studio", "data-source");
  const current = await recipe();
  const pictures = await page.evaluate(() => {
    const canvas = document.createElement("canvas");
    canvas.width = 940;
    canvas.height = 560;
    const ctx = canvas.getContext("2d");
    return ["orangered", "cyan"].map(color => {
      ctx.fillStyle = color;
      ctx.fillRect(0, 0, canvas.width, canvas.height);
      ctx.fillStyle = "black";
      for (let i = 0; i < canvas.width; i += 7) ctx.fillRect(i, 40, 2, i / 2);
      return canvas.toDataURL();
    });
  });
  const expected = (photo, recipe, side = 3200) => page.evaluate(async ({photo, recipe, side}) => {
    const image = await createImageBitmap(await (await fetch(photo)).blob());
    const {width, height} = image;
    const ctx = new OffscreenCanvas(width, height).getContext("2d", {willReadFrequently:true});
    ctx.drawImage(image, 0, 0);
    const pixels = ctx.getImageData(0, 0, width, height).data;
    const png = window.wasmBindings.studio_render(new Uint8Array(pixels.buffer), width, height, recipe, side);
    if (side === 640) {
      const bitmap = await createImageBitmap(new Blob([png], {type:"image/png"}));
      const canvas = document.createElement("canvas");
      canvas.width = bitmap.width;
      canvas.height = bitmap.height;
      canvas.getContext("2d").drawImage(bitmap, 0, 0);
      bitmap.close();
      return canvas.toDataURL();
    }
    return Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", png)), byte => byte.toString(16).padStart(2, "0")).join("");
  }, {photo, recipe, side});

  async function checkPreviews(recipe, count) {
    const selected = page.locator(".inbox-open[aria-pressed=true] canvas");
    assert.equal(await selected.count(), count);
    for (let i = 0; i < count; i++) {
      const canvas = selected.nth(i);
      await canvas.waitFor();
      const match = await canvas.evaluate((element, image) => element.toDataURL() === image,
        await expected(pictures[i], recipe, 640));
      assert(match, `preview ${i + 1} matches the original at ${recipe.split("|")[2]} columns`);
    }
    assert.equal(await page.locator(".inbox-open[aria-pressed=false] canvas:visible").count(), 0);
    assert.equal(await page.locator(".inbox-open[aria-pressed=false] img:visible").count(), 2 - count);
  }

  await page.click("#ca-inbox");
  await page.setInputFiles("#inbox-files", pictures.map((picture,i) => ({
    name:i ? "art.PNG" : "art.png", mimeType:"image/png", buffer:Buffer.from(picture.split(",")[1], "base64"),
  })));
  const cards = page.locator('#inbox-sheet [data-state=ready] .inbox-open');
  await cards.nth(1).waitFor();
  await page.getByRole("button", {name:"Export multiple"}).click();
  assert(await page.getByRole("button", {name:"Exit selection"}).isVisible());
  assert(await page.isDisabled("#inbox-export"));
  assert.equal(await page.locator('#inbox-style optgroup[label="Saved looks"] option').count(), 2);
  await page.waitForSelector(".inbox-open[aria-pressed=false]");
  assert.equal(await page.inputValue("#inbox-style"), "editor");
  await checkPreviews(current, 0);
  await cards.first().press("Space");
  await page.waitForSelector(".inbox-open[aria-pressed=true]");
  await checkPreviews(current, 1);
  await cards.first().press("Delete");
  assert.equal(await cards.count(), 2);
  const downloads = [];
  page.on("download", download => downloads.push(download));
  await page.evaluate(() => {
    document.querySelector("#inbox-export").click();
    document.querySelector("#inbox-export-cancel").click();
  });
  const statusIncludes = words => page.waitForFunction(words => document.querySelector("#inbox-batch-message").textContent.includes(words), words);
  await statusIncludes("cancelled");
  const downloadZip = async (dimensions = null) => {
    const event = page.waitForEvent("download");
    await page.click("#inbox-export");
    const file = await event;
    assert.match(file.suggestedFilename(), /\.zip$/);
    const output = execFileSync("python3", ["-c", `
import hashlib, json, struct, sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as archive:
    names = archive.namelist()
    assert len(set(name.lower() for name in names)) == len(names)
    assert all(name.endswith(".png") and "/" not in name for name in names)
    images = [archive.read(name) for name in names]
    dimensions = json.loads(sys.argv[2])
    if dimensions:
        for image in images:
            assert list(struct.unpack_from(">II", image, 16)) == dimensions
            if dimensions == [1748, 2480]:
                assert b"pHYs" in image
                assert struct.unpack_from(">IIB", image, image.index(b"pHYs")+4) == (11811, 11811, 1)
    print(json.dumps([hashlib.sha256(image).hexdigest() for image in images]))
`, await file.path(), JSON.stringify(dimensions)]);
    return JSON.parse(output);
  };
  assert.deepEqual(await downloadZip(), [await expected(pictures[0], current)]);
  await page.click("#inbox-select-all");
  await page.waitForFunction(() => document.querySelectorAll(".inbox-open[aria-pressed=true]").length === 2);
  await page.selectOption("#inbox-style", "3");
  const amber = await page.evaluate(() => window.wasmBindings.studio_recipe(3, document.querySelector("#ca-columns").valueAsNumber));
  await checkPreviews(amber, 2);
  assert.deepEqual(await downloadZip(), await Promise.all(pictures.map(photo => expected(photo, amber))));
  await page.selectOption("#inbox-style", {label:"High detail"});
  await checkPreviews(second, 2);
  await cards.nth(1).click();
  await page.waitForSelector(".inbox-open[aria-pressed=false]");
  await checkPreviews(second, 1);
  await cards.nth(1).click();
  await page.waitForFunction(() => document.querySelectorAll(".inbox-open[aria-pressed=true]").length === 2);
  await checkPreviews(second, 2);
  for (const [width, height] of [[320, 660], [390, 844], [844, 390], [1280, 800]]) {
    await page.setViewportSize({width, height});
    assert(await page.evaluate(() => {
      const dialog = document.querySelector("#inbox");
      return dialog.scrollWidth <= dialog.clientWidth + 1 && dialog.querySelector("section").clientHeight >= 100;
    }), "Library overflow at " + width);
  }
  assert.deepEqual(await downloadZip(), await Promise.all(pictures.map(photo => expected(photo, second))));
  assert.equal(downloads.length, 3, "cancelled export produced no download");
  const size = "#inbox-batch [aria-haspopup=dialog]";
  await page.click(size);
  await page.click('#png-settings [name=size-mode][value=custom]');
  await page.fill('#png-settings [name=export-width]', "16384");
  await page.waitForSelector("#inbox-export:disabled");
  await page.fill('#png-settings [name=export-width]', "317");
  await page.fill('#png-settings [name=export-height]', "891");
  await page.click('#png-settings [name=transparent]');
  await page.waitForSelector("#png-settings output:text('317 × 891')");
  await page.click("#png-settings button");
  assert.equal((await downloadZip([317, 891])).length, 2);
  await page.click(size);
  await page.click('#png-settings [name=size-mode][value=print]');
  await page.click('#png-settings [name=export-paper][value=a5]');
  await page.waitForSelector("#png-settings output:text('1748 × 2480')");
  await page.click("#png-settings button");
  assert.equal((await downloadZip([1748, 2480])).length, 2);
  // The Library keeps TIFF for the editor even if this browser cannot decode it.
  await page.setInputFiles("#inbox-files", {name:"bad.tif", mimeType:"image/tiff", buffer:Buffer.from([73,73,42,0])});
  await cards.nth(2).waitFor();
  await page.click("#inbox-select-all");
  await page.waitForFunction(() => document.querySelectorAll(".inbox-open[aria-pressed=true]").length === 3);
  await page.waitForSelector("#inbox-sheet [data-preview-error] em:last-of-type");
  await page.click("#inbox-export");
  await statusIncludes("Export failed");
  await statusIncludes("bad.tif");
  assert(await page.isEnabled("#inbox-export"));
  assert.equal(downloads.length, 5, "no partial ZIP on failure");
  assert.equal(await page.getAttribute("#ca-studio", "data-source"), source);
  assert.equal(await recipe(), current);
  await page.getByRole("button", {name:"Exit selection"}).click();
  await page.waitForSelector(".inbox-open:not([aria-pressed])");
  await cards.last().click();
  await page.waitForSelector("#inbox", {state:"hidden"});
  await waitRecipe(second);
  await page.waitForFunction(source => document.querySelector("#ca-studio").dataset.source !== source, source);
  await openRecipes();
  await checkSavedThumbnail();
  console.log("Selection, cancellation, failed decode, full-image PNGs, mobile layout and editing with a named recipe passed.");
  assert.deepEqual(errors, []);
}

(async () => {
  const browser = await chromium.launch({headless:true, executablePath:process.env.CHROME, args:["--enable-unsafe-swiftshader"]});
  try { await run(browser); } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
