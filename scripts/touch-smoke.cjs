// NODE_PATH=<dir containing playwright-core> node scripts/touch-smoke.cjs <dist>
const assert = require("node:assert/strict");
const smoke = require("./auto-adjust-smoke.cjs");

async function check(page) {
  const cdp = await page.context().newCDPSession(page);
  const canvas = page.locator("#the_canvas_id");
  const box = await canvas.boundingBox();
  const x = Math.round(box.x + box.width / 2);
  const y = Math.round(box.y + box.height / 2);
  const recipe = await page.getAttribute("#ca-studio", "data-recipe");
  const send = (type, ...positions) => cdp.send("Input.dispatchTouchEvent", {
    type, touchPoints:positions.map((offset, id) => ({id, x:x + offset, y, radiusX:4, radiusY:4, force:0.7}))
  });
  const original = on => page.waitForSelector(`#ca-original[aria-pressed="${on}"]`,{state:"attached"});
  const zoom = value => page.waitForFunction(percent =>
    document.querySelector("#ca-fit").textContent === percent, value);
  const frame = async () => {
    await page.evaluate(() => new Promise(resolve =>
      requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => resolve())))));
    return page.screenshot({clip:{x:x-100, y:y-75, width:200, height:150}});
  };

  await send("touchStart", 0);
  await original(true);
  assert(await page.locator(".ca-tools").isHidden());
  const expanded=await canvas.boundingBox();
  assert(expanded.height>box.height && expanded.y===box.y);
  await send("touchEnd");
  await original(false);
  await send("touchStart", 0);
  await original(true);
  await send("touchMove", 30);
  await original(false);
  await send("touchEnd");
  await send("touchStart", 0);
  await original(true);
  await send("touchCancel");
  await page.locator(".ca-tools").waitFor();
  assert.deepEqual(await canvas.boundingBox(),box);
  await original(false);
  await send("touchStart", 0);
  await original(true);
  await page.evaluate(() => window.dispatchEvent(new Event("blur")));
  await page.locator(".ca-dock").waitFor();
  await original(false);
  await send("touchEnd");

  // A second finger ends Original and starts a pinch 30px right of centre.
  await send("touchStart", -10);
  await original(true);
  await send("touchStart", -10, 70);
  await original(false);
  await send("touchMove", -50, 110);
  await zoom("200%");
  const anchored = await frame();
  await send("touchMove", -20, 140);
  const panned = await frame();
  const bounds = async () => (await page.getAttribute("#ca-place-focus","data-bounds")).split(",").slice(0,4);
  const beforeRelease = await bounds();
  await send("touchEnd");
  await page.locator(".ca-tools").waitFor();
  await frame();
  assert.deepEqual(await bounds(), beforeRelease, "restoring controls moved the image");
  assert(!anchored.equals(panned), "two-finger translation did not pan");
  assert.equal(await page.textContent("#ca-fit"), "200%");
  await page.locator("#ca-fit").tap();
  await zoom("100%");

  // Compare both pinches with the same expanded canvas and clipping.
  await send("touchStart", -40, 40);
  await send("touchMove", -80, 80);
  await zoom("200%");
  assert(panned.equals(await frame()), "pinch did not preserve the midpoint");
  await send("touchMove", -35, 35);
  await send("touchEnd");
  await zoom("100%");
  await original(false);
  assert.equal(await page.getAttribute("#ca-studio", "data-recipe"), recipe);
  assert.equal(await page.evaluate(() => visualViewport.scale), 1);
  console.log("Touch hold, release, drag, cancel, blur, pinch anchor, pan and fit passed.");
}

smoke(check, {viewport:{width:430,height:850}, hasTouch:true, isMobile:true, deviceScaleFactor:2})
  .catch(error => { console.error(error); process.exitCode = 1; });
