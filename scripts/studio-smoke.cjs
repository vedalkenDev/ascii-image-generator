const { chromium } = require("playwright-core");
const fs = require("node:fs");
const path = require("node:path");
const assert = require("node:assert/strict");
const [dist, out] = process.argv.slice(2);
async function test(browser) {
  const p=await browser.newPage({viewport:{width:1280,height:800}});
  p.setDefaultTimeout(12000);
  const errors=[];
  p.on("pageerror",e=>{errors.push(e.message);console.error(e.message)});
  p.on("console",m=>{if(m.type()==="error")console.error(m.text().slice(0,250))});
  await p.route("**/*",r=>{
    const u=new URL(r.request().url());
    const file=path.join(dist,u.pathname.slice(1)||"index.html");
    return fs.existsSync(file)?r.fulfill({path:file}):r.abort();
  });
  const click=name=>p.getByRole("button",{name,exact:true}).last().click();
  const shot=name=>p.screenshot({path:path.join(out,name+".png")});
  const ready=()=>p.waitForSelector("#ca-studio[data-recipe]:enabled");
  const proofs=()=>p.waitForFunction(()=>document.querySelectorAll(".proofs canvas").length===8);
  await p.addInitScript(() => {
    const devices = navigator.mediaDevices;
    const get = devices.getUserMedia.bind(devices);
    devices.getUserMedia = async options => window.cameraStream = await get(options);
  });
  await p.goto("https://archive.test/");
  await ready();
  await p.click("#ca-studio");
  await proofs();
  await shot("explore");
  const sheet = await p.locator(".proofs canvas").elementHandles();
  await click("Effects"); await click("Editor");
  await click("Styles"); await proofs();
  assert(await p.locator("#ca-undo").isDisabled(),"active press must not consume history");
  const detail = (await p.locator("#ca-studio").getAttribute("data-recipe")).split("|")[2];
  for (const proof of sheet) assert(await proof.evaluate(el=>el.isConnected),"unchanged proofs should be reused");
  console.log("All eight proofs reused after returning from Effects.");
  await p.locator("#studio-variations summary").click();
  await click("Detail");
  await click("Generate variations");
  await p.waitForFunction(()=>document.querySelectorAll(".proofs canvas").length===6 && document.querySelectorAll(".proofs button").length===6);
  assert.deepEqual(await p.locator(".proofs button").evaluateAll(cards=>cards.map(b=>b.dataset.columns)),
    Array(6).fill(detail),"every study must preserve locked detail");
  console.log("Six studies preserved locked Detail at",detail);
  await click("Study 03");
  await click("Layout");
  await p.locator("#studio-type summary").click();
  for(let cycle=0;cycle<4;cycle++) {
    await p.locator("#studio select[name=size]").selectOption({index:cycle%2});
    const caption=cycle===3?"Transit / 01":"Caption "+cycle;
    await p.locator("#studio input[name=caption]").fill(caption);
    if (!cycle) await p.locator("#studio input[name=caption]").blur();
    const marks=p.locator("#studio input[name=marks]");
    await marks.setChecked(cycle%2===1);
    await marks.blur();
    await p.waitForFunction(({caption,enabled})=>{
      const layout=JSON.parse(document.querySelector("#ca-studio").dataset.layout||"{}");
      return layout.caption===caption && layout.marks===enabled;
    },{caption,enabled:cycle%2===1});
    if (cycle===0) continue;
    await click("Undo");
    await p.waitForFunction(expected=>document.querySelector('#studio [name=marks]').checked===expected,cycle%2===0);
    assert.equal(await p.locator("#studio [name=caption]").inputValue(),caption);
    await click("Redo");
    await p.waitForFunction(expected=>document.querySelector('#studio [name=marks]').checked===expected,cycle%2===1);
  }
  console.log("Four caption cycles passed, including three undo and redo checks. Active press left history empty.");
  await p.locator("#studio [name=margin]").evaluate(el=>{
    for (const v of [4,6,8]) {
      el.value=v;
      el.dispatchEvent(new Event("input"));
    }
    el.dispatchEvent(new Event("change"));
  });
  await p.waitForFunction(()=>JSON.parse(document.querySelector("#ca-studio").dataset.layout).margin===8);
  await p.click("#ca-studio");
  await p.locator("#ca-undo").evaluate(el=>el.click());
  await p.waitForFunction(()=>JSON.parse(document.querySelector("#ca-studio").dataset.layout).margin===0);
  await p.click("#ca-studio"); await click("Layout");
  assert.equal(await p.locator("#studio [name=margin]").inputValue(),"0");
  assert(await p.locator("#studio [name=marks]").isChecked());
  console.log("Editor undo reverted one complete print drag.");
  await click("Effects");
  const prints=new Set();
  for(const style of ["Photocopy","Riso","Dot matrix","Thermal","Teletext"]) {
    await click(style);
    await p.waitForFunction(s=>document.querySelector("#stage canvas").dataset.process===s,style);
    await shot(style.toLowerCase().replace(" ","-"));
    prints.add(await p.locator("#stage canvas").evaluate(c=>c.toDataURL().length));
  }
  assert.equal(prints.size,5);
  const fingerprint = () => p.locator("#stage canvas").evaluate(async c => {
    const blob = await new Promise(resolve=>c.toBlob(resolve));
    return [...new Uint8Array(await crypto.subtle.digest("SHA-256",await blob.arrayBuffer()))].join(",");
  });
  const region = (x,y)=>p.locator("#stage canvas").evaluate((c,[x,y])=>
    Array.from(c.getContext("2d").getImageData(x,y,100,100).data).join(","),[x,y]);
  const centre=await region(1550,1450), edge=await region(250,250);
  await p.locator("#studio [name=mask]").selectOption("Keep centre");
  await p.waitForSelector("#studio [name=radius]");
  await p.waitForFunction(()=>JSON.parse(document.querySelector("#ca-studio").dataset.layout).mask==="Keep centre");
  await p.waitForFunction(old=>Array.from(document.querySelector("#stage canvas").getContext("2d")
    .getImageData(1550,1450,100,100).data).join(",")!==old,centre);
  assert.equal(await region(250,250),edge);
  await shot("mask");
  await click("Undo");
  await p.waitForSelector("#studio [name=radius]",{state:"detached"});
  assert.equal(await region(1550,1450),centre);
  console.log("Mask changed the centre, preserved the edge and reverted exactly.");
  await p.locator("#studio [name=mask]").selectOption("Keep edges");
  const moved={radius:24,focusX:61,focusY:45};
  for(const [key,value] of Object.entries(moved)) {
    await p.locator("#studio [name="+key+"]").evaluate((el,v)=>{
      el.value=v;
      el.dispatchEvent(new Event("input"));
      el.dispatchEvent(new Event("change"));
    },value);
  }
  await p.waitForFunction(()=>JSON.parse(document.querySelector("#ca-studio").dataset.layout).focusY===45);
  const verifyMask=async()=>{
    for(const [key,value] of Object.entries({...moved,mask:"Keep edges"}))
      assert.equal(await p.locator("#studio [name="+key+"]").inputValue(),String(value));
  };
  await verifyMask();
  await shot("keep-edges");
  const saved = await fingerprint();
  assert(p.workers().some(worker=>worker.url().endsWith("/studio/worker.js")));
  await click("Save edition");
  await p.getByText("Edition saved in this browser.").waitFor();
  await p.click("#ca-inbox");
  await p.locator("article button:first-child").first().waitFor();
  const saveFile = async name => {
    const [file]=await Promise.all([p.waitForEvent("download"),click(name)]);
    return fs.readFileSync(await file.path());
  };
  await click("Project and style files");
  const portable = await saveFile("Save project file");
  const style = await saveFile("Save style file");
  assert(!style.includes("Transit / 01") && style.length < 16384);
  const openFile = (name,buffer)=>p.locator("#controls input[type=file]").setInputFiles({
    name,buffer,mimeType:"application/octet-stream"
  });
  await openFile("broken.cosmic",portable.subarray(0,100));
  await p.getByText(/damaged or unsupported/).waitFor();
  assert.equal(await fingerprint(),saved);
  await p.click("#ca-inbox");
  await click("Star");
  await click("Duplicate");
  await p.waitForFunction(()=>document.querySelectorAll("#library-projects article").length===2);
  await shot("archive");
  await click("Transit / 01");
  await p.locator("#studio-type summary").click();
  await p.locator("#studio [name=caption]").waitFor();
  await click("Styles");
  await proofs();
  await p.getByRole("heading",{name:"Compare styles"}).waitFor();
  console.log("Restoring an edition cleared the previous studies.");
  await p.reload();
  await ready(); await p.click("#ca-studio"); await p.click("#ca-inbox");
  await click("Transit / 01");
  await p.waitForFunction(()=>document.querySelector("#stage canvas").dataset.process==="Teletext");
  assert.equal(await p.locator("#studio [name=caption]").inputValue(),"Transit / 01");
  assert.equal(await fingerprint(),saved,"restored edition should be pixel identical");
  const [file]=await Promise.all([p.waitForEvent("download"),p.click("#print")]);
  const png=fs.readFileSync(await file.path());
  const digest=require("node:crypto").createHash("sha256").update(png).digest();
  assert.equal([...digest].join(","), saved, "PNG should match the saved print");
  console.log("Module worker loaded. Saved, restored and downloaded print hashes match.");
  assert.equal(png.readUInt32BE(16),3200);
  assert.equal(png.readUInt32BE(20),3200);
  await p.click("#ca-studio");
  await p.locator("#still-input").setInputFiles([]);
  await p.locator("#still-input").setInputFiles(path.resolve("sample.png"));
  await p.waitForSelector('#ca-studio[data-name="sample.png"]');
  await p.click("#ca-studio"); await click("Files");
  await openFile("print.cosmic",portable);
  await p.locator("#studio-type summary").click();
  await p.locator("#studio [name=caption]").waitFor();
  await p.getByText(/Restored. Save an edition/).waitFor();
  assert.equal(await fingerprint(),saved);
  console.log("Portable print matched exactly. Truncated input preserved the open print.");
  await click("Effects"); await verifyMask(); await click("Riso");
  await p.waitForSelector('#stage canvas[data-process="Riso"]');
  await p.setViewportSize({width:360,height:640});
  await click("Motion");
  assert(await p.getByRole("button",{name:"Play",exact:true}).isVisible());
  assert(await p.locator("#print").isHidden());
  assert(await p.locator("#record").isVisible());
  assert.match(await p.locator("#motion-export p").innerText(),/GIF 10 fps .*Video 24 fps/);
  assert(await p.getByLabel("Video file").isVisible());
  assert(await p.locator(".studio-scroll").evaluate(el=>el.clientHeight>0 && el.scrollWidth<=el.clientWidth+1));
  await shot("motion-mobile");
  await click("Source only");
  await click("Play");
  await p.getByText("Playing locally",{exact:true}).waitFor();
  await p.locator("#motion-preview").evaluate(async c=>{
    const ctx=c.getContext("2d"), draw=ctx.drawImage.bind(ctx);
    const first=c.toDataURL();
    let count=0;
    await new Promise((resolve,reject)=>{
      ctx.drawImage=(...args)=>{
        draw(...args);
        if (++count===4) { ctx.drawImage=draw; resolve(); }
      };
      setTimeout(()=>reject(Error("Riso playback did not advance")),5000);
    });
    if(c.toDataURL()!==first) throw Error("Source only changed the texture");
  });
  await click("Stop");
  await p.setViewportSize({width:1280,height:800});
  console.log("Mobile Motion controls and playback passed. Riso grain stayed fixed during Source only playback.");
  await p.click("#ca-studio");
  await click("Effects"); await click("Teletext");
  await p.waitForSelector('#stage canvas[data-process="Teletext"]');
  await click("Motion");
  await p.evaluate(async()=>{
    const api=window.wasmBindings;
    const recipe=api.studio_recipe(0,64);
    // Horizontal strips cannot scatter a white stripe into the dark rows above it.
    const pixels=new Uint8Array(64*64*4);
    for(let i=3;i<pixels.length;i+=4) pixels[i]=255;
    pixels.fill(255,28*64*4,36*64*4);
    const render=progress=>api.studio_render(pixels,64,64,recipe,256,progress);
    const still=render(), held=render(1), scattered=render(0);
    if (held.length!==still.length || held.some((v,i)=>v!==still[i]))
      throw Error("Reconstruct hold differs from the Editor still");
    const canvas=new OffscreenCanvas(256,256);
    const ctx=canvas.getContext("2d",{willReadFrequently:true});
    async function topBand(png) {
      const image=await createImageBitmap(new Blob([png],{type:"image/png"}));
      ctx.drawImage(image,0,0,256,256);
      image.close();
      return ctx.getImageData(0,40,256,24).data.filter((v,i)=>i%4===0 && v>128).length;
    }
    if (await topBand(still) || !await topBand(scattered))
      throw Error("Reconstruct did not move individual marks across rows");
  });
  await click("Reconstruct");
  for(const format of ["GIF","WebM","MP4"]) {
    const control=p.getByRole("button",{name:format,exact:true});
    if (!await control.count()) continue;
    // Compare the frames before lossy video compression changes their pixels.
    const samples=await p.evaluateHandle(()=>{
      const status=document.querySelector("#studio [role=status]");
      const canvas=document.querySelector("#motion-preview");
      const frames=new Map();
      const observer=new MutationObserver(()=>{
        const match=status.textContent.match(/· (1|13|14|72) \/ 72$/);
        if (match) frames.set(Number(match[1]),canvas.toDataURL());
      });
      observer.observe(status,{childList:true});
      return {observer,frames};
    });
    const [clip]=await Promise.all([p.waitForEvent("download",{timeout:90000}),control.click()]);
    await samples.evaluate(({observer,frames},format)=>{
      observer.disconnect();
      if (format==="GIF") return;
      if (frames.size!==4 || frames.get(13)===frames.get(14))
        throw Error(format+" did not advance between 500 and 542 ms");
      if (frames.get(1)!==frames.get(72)) throw Error(format+" jumped at the seam");
    },format);
    await samples.dispose();
    await clip.saveAs(path.join(out,"clip."+format.toLowerCase()));
    const file = await p.evaluateHandle(() => document.createElement("input"));
    await file.evaluate(el=>el.type="file");
    await file.setInputFiles(path.join(out,"clip."+format.toLowerCase()));
    const dimensions=await file.evaluate(async (el,format)=>{
      if (format==="GIF") {
        const decoder=new ImageDecoder({data:await el.files[0].arrayBuffer(),type:"image/gif"});
        await decoder.tracks.ready;
        const {image}=await decoder.decode({frameIndex:29});
        const result=[image.displayWidth,image.displayHeight];
        if (decoder.tracks.selectedTrack.frameCount!==30 || image.duration!==100000)
          throw Error("Expected 30 GIF frames at 10 fps");
        image.close();
        const canvas=document.createElement("canvas");
        [canvas.width,canvas.height]=result;
        const ctx=canvas.getContext("2d",{willReadFrequently:true});
        async function fingerprint(frameIndex) {
          const {image}=await decoder.decode({frameIndex});
          ctx.drawImage(image,0,0);
          image.close();
          const pixels=ctx.getImageData(0,0,...result).data;
          return String(new Uint8Array(await crypto.subtle.digest("SHA-256",pixels)));
        }
        const start=await fingerprint(0), middle=await fingerprint(7), settled=await fingerprint(14);
        if (start===middle || middle===settled || start===settled) throw Error("Reconstruct did not assemble");
        if (settled!==await fingerprint(22)) throw Error("Reconstruct lost its hold");
        if (start!==await fingerprint(29)) throw Error("Reconstruct jumped at the seam");
        decoder.close();
        return result;
      }
      const video=document.createElement("video");
      video.src=URL.createObjectURL(el.files[0]);
      try {
        await new Promise((resolve,reject)=>{
          video.onloadedmetadata=resolve;
          video.onerror=()=>reject(Error("Cannot decode exported video"));
        });
        if (Math.abs(video.duration-3)>.001) throw Error(format+" duration "+video.duration);
        return [video.videoWidth,video.videoHeight];
      } finally { URL.revokeObjectURL(video.src); }
    },format);
    await file.dispose();
    assert.equal(Math.max(...dimensions),1920);
    console.log(format,"decoded at 1920 px");
  }
  await p.locator('#studio input[type=file]').setInputFiles(path.join(out,"clip.webm"));
  await p.getByText(/Video ready/).waitFor();
  await click("Source only");
  assert.equal(await p.locator("#stage canvas[data-process]").getAttribute("data-process"),"Teletext");
  await click("Play");
  await p.getByText("Playing locally",{exact:true}).waitFor();
  await click("Undo");
  await p.waitForSelector('#stage canvas[data-process="Riso"]',{state:"attached"});
  assert(await p.locator("#motion-preview").isVisible());
  await click("Redo");
  await p.waitForSelector('#stage canvas[data-process="Teletext"]',{state:"attached"});
  assert.equal(await p.locator("#studio input[type=file]").evaluate(el=>el.files.length),1);
  console.log("Undo and redo retained the playing clip.");
  const first = await p.locator("#motion-preview").evaluate(canvas=>canvas.toDataURL());
  await p.waitForFunction(first=>document.querySelector("#motion-preview").toDataURL()!==first,first);
  await p.selectOption("#motion-size","960");
  const [converted]=await Promise.all([p.waitForEvent("download",{timeout:45000}),click("GIF")]);
  await converted.saveAs(path.join(out,"source-only.gif"));
  const convertedGif=fs.readFileSync(await converted.path());
  assert.equal(Math.max(convertedGif.readUInt16LE(6),convertedGif.readUInt16LE(8)),960);
  console.log("Uploaded WebM advanced in Source only with deterministic Teletext and exported to GIF.");
  await click("Use still");
  await click("Start camera");
  await p.getByText(/Camera on/).waitFor();
  await p.evaluate(()=>{
    Object.defineProperty(document,"hidden",{configurable:true,value:true});
    document.dispatchEvent(new Event("visibilitychange"));
    delete document.hidden;
  });
  await p.waitForFunction(()=>window.cameraStream.getTracks().every(track=>track.readyState==="ended"));
  await click("Start camera");
  await p.getByText(/Camera on/).waitFor();
  await p.click("#ca-studio");
  await click("Layout");
  await p.waitForFunction(()=>window.cameraStream.getTracks().every(track=>track.readyState==="ended"));
  assert.equal(await p.locator("#motion-preview").count(),0);
  await p.setViewportSize({width:360,height:740});
  await shot("layout-mobile");
  assert(await p.locator("#studio").evaluate(el=>el.scrollWidth<=el.clientWidth));
  await p.click("#ca-inbox");
  await p.locator("#library-projects article").first().waitFor();
  await shot("archive-mobile");
  await click("Back to editor");
  await p.click("#ca-studio");
  await p.setViewportSize({width:1280,height:800});
  await p.locator("#still-input").setInputFiles([]);
  await p.locator("#still-input").setInputFiles(path.resolve("sample.png"));
  await p.waitForSelector('#ca-studio[data-name="sample.png"]');
  await p.click("#ca-studio");
  await p.click("#ca-inbox");
  await p.locator("#library-recovery input").check();
  await click("Back to editor");
  await click("Layout");
  await p.locator("#studio-type summary").click();
  await p.locator("#studio input[name=caption]").fill("Recovery test");
  await p.waitForSelector("#ca-studio[data-saved]",{state:"attached"});
  const draft = () => p.evaluate(async()=> (await (await import("/studio/archive.js")).read("draft"))?.layout.caption);
  assert.equal(await draft(),"Recovery test");
  await p.reload(); await ready();
  await p.waitForSelector('#ca-studio[data-name="sample.png"]');
  await p.click("#ca-studio");
  await click("Layout");
  await p.locator("#studio-type summary").click();
  assert.equal(await p.locator("#studio [name=caption]").inputValue(),"Recovery test");
  await p.click("#ca-inbox");
  await p.locator("#library-recovery input").uncheck();
  await p.getByRole("button",{name:"Recover last session",exact:true}).waitFor({state:"detached"});
  assert.equal(await draft(),undefined);
  await click("Project and style files");
  await openFile("style.cosmic-style",style);
  await p.getByText(/Style applied/).waitFor();
  assert.equal(await p.locator("#ca-studio").getAttribute("data-name"),"sample.png");
  assert.equal(await p.locator("#stage canvas").getAttribute("data-process"),"Teletext");
  await verifyMask();
  console.log("Moved Keep edges mask and radius survived both file formats.");
  await click("Layout");
  assert.equal(await p.locator("#studio [name=caption]").inputValue(),"Recovery test");
  console.log("Style applied to a second photo without replacing source or caption.");
  console.log("Uploaded photo recovery, draft deletion and fake camera shutdown passed.");
  assert.deepEqual(errors,[]);
  console.log("Contact sheet, variations, five print processes, layout, archive, reload and PNG passed.");
}
(async()=>{
  const b=await chromium.launch({executablePath:process.env.CHROME,args:["--enable-unsafe-swiftshader","--use-fake-device-for-media-stream","--use-fake-ui-for-media-stream"]});
  try {await test(b)} finally {await b.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
