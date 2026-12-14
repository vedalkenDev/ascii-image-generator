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
  if (process.argv[3]) {
    const portrait = await load("portrait.jpg",require("node:fs").readFileSync(process.argv[3]));
    assert.match(portrait,/directional=false\|edge=0\.15\|/);
    assert.doesNotMatch(portrait,/focus|brush/);
  }
  const lines = await load("lines.png",await pattern(true));
  assert.match(lines,/directional=true/);
  const subject = await load("subject.png",await pattern(false));
  assert.match(subject,/directional=false/);
  assert.notEqual(lines,subject);
  await page.click("#ca-undo");
  await page.waitForFunction(value=>document.querySelector("#ca-studio").dataset.recipe===value,lines);
  await page.click("#ca-redo");
  await page.waitForFunction(value=>document.querySelector("#ca-studio").dataset.recipe===value,subject);
  await page.click('[data-glyph="hatch"]');
  await page.waitForFunction(()=>document.querySelector("#ca-studio").dataset.recipe.includes("|hatch|"));
  const manual = await recipe();
  assert.equal(await load("repeat.png",await pattern(true)),manual);
  console.log("Subject-aware import, history and manual override passed.");
}).catch(error=>{ console.error(error); process.exitCode=1; });
