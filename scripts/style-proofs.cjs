// Render all eight built-in styles from the same inputs as quality-bench.cjs.
// node scripts/style-proofs.cjs DIST BENCHMARK_DIR OUTPUT_DIR [columns]
const fs = require("node:fs");
const path = require("node:path");
const assert = require("node:assert/strict");
const smoke = require("./auto-adjust-smoke.cjs");
const [, sources, out, count = "60"] = process.argv.slice(2);
const cols = Number(count);
assert(Number.isInteger(cols) && cols >= 16 && cols <= 700);
fs.mkdirSync(out, {recursive:true});

async function proofs(page) {
  // Faces, landscape, architecture, pale background, low light, type and line art.
  for (const id of ["001","005","007","009","013","040","045","047","075"]) {
    const source = fs.readFileSync(path.join(sources, "source-"+id+".png"), "base64");
    const recipes = await page.evaluate(async ({source,cols}) => {
      const image = new Image();
      image.src = "data:image/png;base64,"+source;
      await image.decode();
      const {width,height} = image;
      const canvas = new OffscreenCanvas(width,height);
      const ctx = canvas.getContext("2d");
      ctx.drawImage(image,0,0);
      const pixels = ctx.getImageData(0,0,width,height).data;
      const api = window.wasmBindings;
      const results = {};
      for (let i=0; i<8; i++) {
        const recipe = api.studio_recipe(i,cols);
        const bytes = api.studio_render(new Uint8Array(pixels.buffer),width,height,recipe,1600);
        const reader = new FileReader();
        const encoded = new Promise((resolve,reject) => {
          reader.onload = () => resolve(reader.result.split(",")[1]);
          reader.onerror = () => reject(reader.error);
        });
        reader.readAsDataURL(new Blob([bytes]));
        results[recipe.split("|")[1]] = await encoded;
      }
      return results;
    }, {source,cols});
    assert.equal(Object.keys(recipes).length,8);
    for (const [style,png] of Object.entries(recipes)) {
      fs.writeFileSync(path.join(out,style+"-"+id+".png"),Buffer.from(png,"base64"));
    }
  }
}

smoke(proofs).catch(error => { console.error(error); process.exitCode = 1; });
