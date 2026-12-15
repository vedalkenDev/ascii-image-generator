const engines=require("playwright-core");
const fs=require("node:fs");
const path=require("node:path");
const assert=require("node:assert/strict");
const [dist,out,engine="chromium"]=process.argv.slice(2);
async function run(browser) {
  const p=await browser.newPage({viewport:{width:1280,height:800}});
  p.setDefaultTimeout(14000);
  const errors=[];
  p.on("pageerror",err=>{console.log(err.message);errors.push(err.message)});
  await p.route("https://archive.test/**",r=>{
    const u=new URL(r.request().url());
    const file=path.join(dist,u.pathname.slice(1)||"index.html");
    return u.origin==="https://archive.test" && fs.existsSync(file)?r.fulfill({path:file}):r.abort();
  });
  const shot=name=>p.screenshot({path:path.join(out,engine+"-"+name+".png")});
  const click=selector=>p.locator(selector).click();
  await p.goto("https://archive.test");
  await p.waitForSelector("#ca-studio[data-recipe]:enabled");
  await p.evaluate(()=>document.fonts.ready);
  assert(await p.locator(".ca-title img").evaluate(img=>img.naturalWidth>0));
  await shot("start");
  await click(".ca-hint-key");
  assert.equal(await p.locator("#ca-send,#sx").count(),0);
  assert(await p.evaluate(async () => (await fetch("downloads/send-to-ascii-firefox.zip")).ok));
  await click("#ca-immersive");
  await p.locator("#ca-keys").waitFor({state:"hidden"});
  await p.locator("#ca-exit:focus").waitFor();
  assert(!await p.isVisible(".ca-tools"));
  await p.keyboard.press("Escape");
  await p.locator(".ca-hint-key:focus").waitFor();
  await p.keyboard.press("h");
  await click("#ca-exit");
  await p.locator(".ca-tools").waitFor();
  if(engine==="chromium" && process.env.THROTTLE) {
    const session=await p.context().newCDPSession(p);
    await session.send("Emulation.setCPUThrottlingRate",{rate:4});
  }
  const start=Date.now();
  await p.locator("#still-input").setInputFiles(path.resolve("sample.png"));
  await p.waitForSelector('#ca-studio[data-name="sample.png"]');
  await p.fill("#ca-columns-number","500");
  await p.press("#ca-columns-number","Enter");
  await p.waitForFunction(()=>document.querySelector("#ca-columns").value==="500");
  await click('[data-glyph="stipple"]');
  await p.waitForFunction(()=>document.querySelector("#ca-state").textContent.includes("Stipple"));
  await click(".ca-caret");
  await click('input[name=size][value="1600"]');
  await p.waitForFunction(()=>document.querySelector("#ca-dims").textContent.startsWith("2000"));
  await click("#ca-proof");
  await p.locator("#file-proof img").waitFor().catch(async error=>{
    console.log(await p.locator("#file-proof").innerText());
    await shot("error");
    throw error;
  });
  const size=await p.locator("#file-proof img").evaluate(img=>[img.naturalWidth,img.naturalHeight]);
  await shot("proof");
  const [file]=await Promise.all([p.waitForEvent("download"),click("#file-proof a")]);
  const bytes=fs.readFileSync(await file.path());
  assert.deepEqual(size,[bytes.readUInt32BE(16),bytes.readUInt32BE(20)]);
  assert.equal(await p.locator("#file-proof a").evaluate(async a=>(await fetch(a.href)).blob().then(b=>b.size)),bytes.length);
  console.log(engine,browser.version(),process.env.THROTTLE?"4x CPU throttle":"normal",Date.now()-start,"ms scripted upload to verified download",size,bytes.length,"bytes");
  await p.keyboard.press("Escape");
  await p.locator("#file-proof").waitFor({state:"hidden"});
  const [quick]=await Promise.all([p.waitForEvent("download"),click("#ca-export")]);
  assert(fs.readFileSync(await quick.path()).equals(bytes),"quick and preview downloads differ");
  await p.evaluate(()=>{
    const decode=HTMLImageElement.prototype.decode;
    HTMLImageElement.prototype.decode=function(){
      if (!this.closest("#file-proof")) return decode.call(this);
      HTMLImageElement.prototype.decode=decode;
      return Promise.reject(Error("Simulated decode failure"));
    };
  });
  await click(".ca-caret");
  await click("#ca-proof");
  await p.getByText(/Preview unavailable/).waitFor();
  const fallback=p.waitForEvent("download");
  await p.evaluate(()=>{
    document.querySelector("#file-proof a").click();
    document.querySelector("#file-proof").close();
  });
  assert(fs.readFileSync(await (await fallback).path()).equals(bytes));
  console.log("Simulated decode error followed by immediate close retained identical bytes.");
  await click("#ca-adjust");
  const recipe=()=>p.locator("#ca-studio").getAttribute("data-recipe");
  const initial=await recipe();
  for(const [key,changed] of Object.entries({brightness:0.22,contrast:1.65,grain:0.36,knob:0.48})) {
    if (key==="grain") await click('[aria-controls="adjust-texture"]');
    if (key==="knob") await click('[aria-controls="adjust-shape"]');
    const id="#ca-"+key;
    const field=p.locator(id+"-number");
    const original=Number(await field.inputValue());
    assert.notEqual(original,changed);
    await field.fill(String(changed));
    await field.press("Enter");
    await field.blur();
    await p.waitForFunction(([id,v,old])=>Number(document.querySelector(id).value)===v &&
      document.querySelector("#ca-studio").dataset.recipe!==old,[id,changed,initial]);
    const dial=p.locator(id);
    if(key==="brightness" || key==="grain") await dial.dblclick({position:{x:12,y:10}});
    else await dial.press("Alt+Home");
    await p.waitForFunction(([id,v,old])=>Number(document.querySelector(id+"-number").value)===v &&
      document.querySelector("#ca-studio").dataset.recipe===old,[id,original,initial]);
    console.log(key,"reset to",original);
  }
  await p.keyboard.press("Escape");
  const range=p.locator("#ca-columns");
  const beforeDetail=Number(await range.inputValue());
  await range.focus();
  await p.keyboard.press("ArrowLeft");
  await p.waitForFunction(n=>Number(document.querySelector("#ca-columns-number").value)===n-1,beforeDetail);
  await p.keyboard.press("Alt+Home");
  await p.waitForFunction(()=>document.querySelector("#ca-columns-number").value==="500");
  await range.dblclick({position:{x:18,y:10}});

  await p.waitForFunction(()=>document.querySelector("#ca-columns-number").value==="500");
  await p.mouse.move(570,330);
  await p.mouse.wheel(0,-280);
  await p.waitForFunction(()=>document.querySelector("#ca-fit").textContent!=="100%");
  const art=()=>p.screenshot({clip:{x:350,y:200,width:540,height:230}});
  const settle=()=>p.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(()=>done()))));
  await settle();
  const before=await art();
  await p.keyboard.down("Space");
  await p.mouse.down();
  await settle();
  for(let n=1;n<=5;n++) {
    await p.mouse.move(570-n*20,330-n*8);
    await settle();
  }
  await p.mouse.up();
  await p.keyboard.up("Space");
  await settle();
  assert(!before.equals(await art()),"pan did not change preview");
  await p.mouse.dblclick(620,345);
  await p.waitForFunction(()=>document.querySelector("#ca-fit").textContent==="100%");
  if(engine==="chromium" && !process.env.THROTTLE) {
    await p.locator("#ca-columns-number").fill("96");
    await p.locator("#ca-columns-number").press("Enter");
    await p.waitForFunction(()=>document.querySelector("#ca-columns").value==="96");
    for (const ext of ["jpg","webp","svg","txt","ans","html"]) {
      await click(".ca-caret");
      await click('input[name=format][value="'+ext+'"]');
      await p.waitForFunction(e=>document.querySelector("#ca-proof").dataset.name.endsWith("."+e),ext);
      await click("#ca-proof");
      await p.locator("#file-proof a").waitFor();
      const item=await p.locator("#file-proof a").evaluate(async a=>{
        const file=await (await fetch(a.href)).blob();
        return {name:a.download,size:file.size};
      });
      assert(item.name.endsWith("."+ext) && item.size>0);
      assert(await p.locator("#file-proof section img,#file-proof section pre").isVisible());
      await p.keyboard.press("Escape");
      await p.locator("#file-proof").waitFor({state:"hidden"});
    }
    console.log("JPEG, WebP, SVG, text, ANSI and HTML file previews passed.");
  }
  await p.setViewportSize({width:360,height:740});
  await click(".ca-caret");
  await p.locator("#ca-proof").scrollIntoViewIfNeeded();
  await p.locator("#ca-export-menu").evaluate(el=>Promise.all(el.getAnimations().map(a=>a.finished)));
  await shot("small");
  assert(await p.locator("#ca-export-menu").evaluate(el=>el.scrollWidth<=el.clientWidth+1));
  assert.deepEqual(errors,[]);
  console.log("Quick export matched. Slider reset, pan, zoom, fit and narrow menu passed.");
}
(async()=>{
  const b=await engines[engine].launch(engine==="chromium"?{executablePath:process.env.CHROME,args:["--enable-unsafe-swiftshader"]}:{});
  try {await run(b)}finally{await b.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
