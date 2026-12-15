// node scripts/subject-smoke.cjs <dist> [front-facing portrait.jpg]
const assert = require("node:assert/strict");
const smoke = require("./auto-adjust-smoke.cjs");

smoke(async page => {
  const recipe = () => page.getAttribute("#ca-studio","data-recipe");
  async function load(name, buffer) {
    await page.setInputFiles("#still-input", {name, mimeType:name.endsWith(".png") ? "image/png" : "image/jpeg", buffer});
    await page.waitForSelector(`#ca-studio[data-name="${name}"]:enabled`);
    return recipe();
  }
  const pattern = async lines => {
    const data = await page.evaluate(lines => {
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = 128;
      const ctx = canvas.getContext("2d");
      ctx.fillStyle = "#eee";
      ctx.fillRect(0,0,128,128);
      ctx.fillStyle = "#222";
      if (lines) for (let x=0; x<128; x+=8) ctx.fillRect(x,0,4,128);
      else ctx.fillRect(14,24,40,48);
      return canvas.toDataURL().split(",")[1];
    },lines);
    return Buffer.from(data,"base64");
  };
  await page.fill("#ca-columns-number","48");
  await page.press("#ca-columns-number","Enter");
  const rendered = () => page.evaluate(async () => {
    const api = window.wasmBindings;
    const {width,height,recipe} = document.querySelector("#ca-studio").dataset;
    const png = api.studio_render(api.studio_pixels(),+width,+height,recipe,640);
    return Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",png)));
  });
  const lines = await load("lines.png",await pattern(true));
  assert.match(lines,/^v5\|.*\|adaptive=true$/);
  assert.doesNotMatch(lines,/mask=|brush=/);
  const original = await rendered();
  await page.click("#ca-adjust");
  await page.fill("#ca-recipe-name","Adaptive");
  await page.press("#ca-recipe-name","Enter");
  const saved = page.getByRole("button",{name:"Apply Adaptive",exact:true});
  await saved.waitFor();
  await page.keyboard.press("Escape");
  if (process.argv[3]) {
    const portrait = await load("portrait.jpg",require("node:fs").readFileSync(process.argv[3]));
    assert.equal(portrait,lines,"an automatic look must not contain portrait coordinates");
  }
  const subject = await load("subject.png",await pattern(false));
  assert.equal(lines,subject,"a portable recipe stays constant across pictures");
  const second = await rendered();
  assert.notDeepEqual(original,second);
  await page.click('[data-glyph="hatch"]');
  await page.waitForFunction(()=>document.querySelector("#ca-studio").dataset.recipe.includes("|hatch|"));
  await page.click("#ca-adjust");
  await saved.click();
  await page.waitForFunction(value=>document.querySelector("#ca-studio").dataset.recipe===value,subject);
  assert.deepEqual(await rendered(),second,"the saved look must reanalyse the new subject");
  await page.keyboard.press("Escape");
  await page.click("#ca-undo");
  await page.waitForFunction(()=>document.querySelector("#ca-studio").dataset.recipe.includes("|hatch|"));
  await page.click("#ca-redo");
  await page.waitForFunction(value=>document.querySelector("#ca-studio").dataset.recipe===value,subject);
  await page.click('[data-glyph="hatch"]');
  await page.waitForFunction(()=>document.querySelector("#ca-studio").dataset.recipe.includes("|hatch|"));
  const manual = await recipe();
  assert.equal(await load("repeat.png",await pattern(true)),manual);
  console.log("Subject-aware import, history and manual override passed.");
}).catch(error=>{ console.error(error); process.exitCode=1; });
