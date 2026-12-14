// node scripts/typeset-smoke.cjs DIST [image] [output.png]
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const smoke = require("./auto-adjust-smoke.cjs");

smoke(async page => {
  const input = process.argv[3] || path.resolve("sample.png");
  await page.setInputFiles("#still-input", input);
  await page.waitForFunction(name => {
    const el = document.querySelector("#ca-studio");
    return el.dataset.name === name && el.dataset.recipe.includes("adaptive=true") && !el.disabled;
  },path.basename(input));
  async function download(selector) {
    const [file] = await Promise.all([page.waitForEvent("download"),page.click(selector)]);
    return fs.readFileSync(await file.path());
  }
  const png = await download("#ca-export");
  assert.equal(png.subarray(0,8).toString("hex"),"89504e470d0a1a0a");
  if (process.argv[4]) fs.writeFileSync(process.argv[4],png);
  await page.click(".ca-caret");
  await page.click("#ca-proof");
  assert(png.equals(await download("#file-proof a")), "Quick export differs from the file preview");
  await page.keyboard.press("Escape");
  await page.locator("#file-proof").waitFor({state:"hidden"});
  if (!await page.isVisible("#ca-export-menu")) await page.click(".ca-caret");
  await page.click('#ca-export-menu input[name=format][value=svg]');
  const svg = (await download("#ca-download")).toString();
  assert.doesNotMatch(svg, /rotate\(/);
  const letters = [...svg.matchAll(/<tspan [^>]*>(.*?)<\/tspan>/g)].map(m=>m[1].replace("&amp;", "&"));
  assert(letters.length > 0);
  assert(letters.every(ch=>".:~!?7JY5PGB#&".includes(ch)), "unexpected glyph in automatic type");
  assert.doesNotMatch(svg,/NaN|Infinity/);
  console.log("Aligned ASCII, PNG proof and fixed ramp SVG passed",path.basename(input));
}).catch(error => { console.error(error); process.exitCode = 1; });
