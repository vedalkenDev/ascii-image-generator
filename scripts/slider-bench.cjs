// NODE_PATH=<playwright-core parent> CHROME=<executable> node scripts/slider-bench.cjs <Trunk dist>
const assert = require("node:assert/strict");
const {createHash} = require("node:crypto");
const smoke = require("./auto-adjust-smoke.cjs");

async function benchmark(page) {
  async function load(name, recipe) {
    await page.evaluate(({name, recipe}) => {
      const api = window.wasmBindings;
      const w = 1400, h = 900;
      const rgba = new Uint8Array(w*h*4);
      for (let y=0; y<h; y++) for (let x=0; x<w; x++) {
        const i = (y*w+x)*4;
        rgba[i] = x/6;
        rgba[i+1] = y/4;
        rgba[i+2] = (x^y)&255;
        rgba[i+3] = 255;
      }
      api.studio_apply(recipe || api.studio_recipe(0,700),"",name,rgba,w,h);
    },{name, recipe});
    await page.waitForSelector(`#ca-studio[data-name="${name}"]:enabled`,{state:"attached"});
  }
  async function artwork() {
    const clip = await page.evaluate(() => {
      const box = document.querySelector("#the_canvas_id").getBoundingClientRect();
      const [x,y,width,height] = document.querySelector("#ca-place-focus").dataset.bounds.split(",").map(Number);
      return {x:box.left+x+2,y:box.top+y+2,width:width-4,height:height-4};
    });
    return createHash("sha256").update(await page.screenshot({clip})).digest("hex");
  }
  await load("drag.png");
  await page.click("#ca-adjust");
  const slider = page.locator("#ca-brightness");
  await slider.waitFor();
  await slider.scrollIntoViewIfNeeded();
  await page.waitForFunction(() => document.querySelector("#ca-place-focus").dataset.bounds);
  const before = await artwork();
  const box = await slider.boundingBox();
  await page.mouse.move(box.x+box.width/2,box.y+box.height/2);
  await page.evaluate(() => {
    const field = document.querySelector("#ca-brightness");
    const studio = document.querySelector("#ca-studio");
    const start = performance.now();
    const frames = [start], updates = [];
    let inputs = 0, target, released;
    window.addEventListener("input", event => {
      if (event.target === field && event.isTrusted) {
        inputs++;
        target = field.valueAsNumber;
      }
    },true);
    window.addEventListener("pointerup", () => released = performance.now(), {once:true,capture:true});
    const observer = new MutationObserver(() => {
      if (!released) updates.push(performance.now()-start);
    });
    observer.observe(studio,{attributes:true,attributeFilter:["data-recipe"]});
    function frame() {
      if (!released) frames.push(performance.now());
      const recipe = studio.dataset.recipe;
      if (released && recipe.includes(`|brightness=${target}|`) && !document.querySelector("#ca-proof").disabled) {
        observer.disconnect();
        requestAnimationFrame(() => {
          window.dragResult = {recipe,target,inputs,updates,dragMs:released-start,
            frameGapsMs:frames.slice(1).map((t,i)=>t-frames[i]),releaseMs:performance.now()-released};
        });
      } else requestAnimationFrame(frame);
    }
    requestAnimationFrame(frame);
  });
  await page.mouse.down();
  // Keep sending at 60 Hz even when a slow renderer delays acknowledgements.
  const moves = [];
  const start = performance.now();
  for (let i=1; i<=120; i++) {
    await new Promise(resolve => setTimeout(resolve,start+i*1000/60-performance.now()));
    moves.push(page.mouse.move(box.x+box.width*(0.5+0.28*Math.sin(i*Math.PI/48)),box.y+box.height/2));
  }
  await Promise.all(moves);
  await page.mouse.up();
  await page.waitForFunction(() => window.dragResult);
  const {recipe,target,inputs,updates,dragMs,frameGapsMs,releaseMs} = await page.evaluate(() => window.dragResult);
  assert.equal(recipe.split("|")[2],"700");
  assert(target > 0.2 && inputs > 1 && frameGapsMs.length && updates.length,"expected a continuous brightness drag");
  const final = await artwork();
  assert.notEqual(final,before,"the drag did not change the rendered artwork");
  await load("reference.png",recipe);
  assert.equal(await artwork(),final,"released preview differs from a fresh conversion");
  const sorted = [...frameGapsMs].sort((a,b)=>a-b);
  console.log(JSON.stringify({browser:page.context().browser().version(),target,inputs,dragMs,
    recipeUpdates:updates.length,updatesPerSecond:updates.length*1000/dragMs,
    p95FrameMs:sorted[Math.ceil(sorted.length*0.95)-1],maxFrameMs:sorted.at(-1),
    releaseMs,artworkSha256:final,updates,frameGapsMs}));
}

smoke(benchmark,{deviceScaleFactor:1,reducedMotion:"reduce"}).catch(error => {
  console.error(error);
  process.exitCode = 1;
});
