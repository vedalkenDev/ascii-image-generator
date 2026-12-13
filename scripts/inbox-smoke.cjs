// NODE_PATH=<playwright-core parent> node scripts/inbox-smoke.cjs <Trunk dist> [--live]
const {chromium} = require("playwright-core");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const live = process.argv.includes("--live");

async function run(browser) {
  const page = await browser.newPage({viewport:{width:1280,height:800}});
  const errors = [];
  page.on("pageerror", e => {errors.push(e.message); console.error(e.message)});
  page.setDefaultTimeout(15000);
  const capture = async name => {
    if (process.env.SHOTS) await page.screenshot({path:path.join(process.env.SHOTS,name+".png")});
  };
  const editor = "https://archive.test";
  await page.route(editor+"/**",route=>{
    const file = path.join(process.argv[2],new URL(route.request().url()).pathname.slice(1) || "index.html");
    return fs.existsSync(file) ? route.fulfill({path:file}) : route.abort();
  });
  await page.addInitScript(()=>{
    window.reads=0;
    navigator.clipboard.read=async()=>{
      window.reads++;
      if (!window.copied) throw new DOMException("Denied","NotAllowedError");
      return [new ClipboardItem({"text/plain":new Blob([window.copied],{type:"text/plain"})})];
    };
  });
  await page.goto(editor);
  await page.waitForSelector("#ca-open:enabled");
  const generation = () => page.getAttribute("#ca-studio","data-source");
  const original = await generation();
  const paste = text => page.evaluate(text => {
    const clipboardData = new DataTransfer();
    clipboardData.setData("text/plain",text);
    document.activeElement.dispatchEvent(new ClipboardEvent("paste",{clipboardData,bubbles:true,cancelable:true}));
  },text);
  const ready = page.locator('#inbox-sheet [data-state=ready]');
  const idle = async () => {
    await page.waitForSelector("#inbox-sheet li");
    await page.waitForFunction(()=>!document.querySelector('#inbox-sheet :is([data-state=queued],[data-state=loading])'),null,{timeout:180000});
  };
  const summary = () => page.evaluate(()=>["inbox-count","inbox-notes","inbox-message"].map(id=>document.getElementById(id).innerText));
  const resize = (width,height) => page.setViewportSize({width,height});
  if (live) {
    for (const [site,url] of [["cosmos","https://www.cosmos.so/kventa/typography"],["pinterest","https://www.pinterest.com/pinterest/official-news/"]]) {
      const prior = await ready.count();
      await paste(url);
      await page.waitForFunction(n=>document.querySelectorAll("#inbox-sheet li").length>n,prior,{timeout:45000});
      await idle();
      console.log(site,await summary(),await ready.count());
      await capture(site);
      assert(await ready.count()>prior);
      assert.equal(await generation(),original);
    }
    await page.selectOption("#inbox-style","3");
    await page.waitForSelector("#inbox-sheet [data-drawn] canvas");
    await page.waitForTimeout(1200);
    await capture("styled");
    await resize(390,844);
    await capture("live-narrow");
    assert.deepEqual(errors,[]);
    return;
  }
  await capture("editor");
  await page.click("#ca-inbox");
  assert.equal(await page.locator("#inbox textarea,#inbox input[type=url],#inbox input[type=text]").count(),0);
  assert.equal(await page.evaluate(()=>document.activeElement.id),"inbox-title");
  await page.keyboard.press("Enter");
  assert(await page.isVisible("#inbox"));
  assert.equal(await page.evaluate(()=>window.reads),0);
  await capture("empty");
  await paste("a sentence without a picture");
  await page.waitForFunction(()=>document.querySelector("#inbox-message").textContent.includes("no picture"));
  assert.equal(page.url(),editor+"/");
  await page.click("#inbox-paste");
  await page.waitForFunction(()=>document.querySelector("#inbox-message").textContent.includes("Clipboard unavailable"));
  assert.equal(await ready.count(),0);
  assert.equal(await generation(),original);
  const files = await page.evaluate(async()=>{
    const c=document.createElement("canvas");
    const ctx=c.getContext("2d");
    return Array.from({length:6},(_,i)=>{
      c.width=180+i*30;c.height=250-i*20;
      ctx.fillStyle="#122023";ctx.fillRect(0,0,c.width,c.height);
      ctx.fillStyle=["coral","ivory","orange","cyan","salmon","silver"][i];
      ctx.beginPath();ctx.arc(90,80,50+i*5,0,Math.PI*2);ctx.fill();
      return c.toDataURL().split(",")[1];
    });
  });
  const input = files.map((data,i)=>({name:"Orbit "+(i+1)+".png",mimeType:"image/png",buffer:Buffer.from(data,"base64")}));
  await page.click("#inbox-close");
  await page.setInputFiles("#still-input",[...input,{...input[0],name:"duplicate.png"}]);
  await idle();
  assert.equal(await ready.count(),6);
  assert.equal(await generation(),original);
  await capture("gallery");
  await page.reload();
  await page.waitForSelector("#ca-open:enabled");
  await page.click("#ca-inbox");
  await ready.nth(5).waitFor();
  for (const [w,h] of [[360,740],[390,844],[768,600],[844,390],[1280,800]]) {
    await resize(w,h);
    await capture("sheet-"+w);
    assert(await page.evaluate(()=>["#inbox",".ca-bar","#inbox section"].every(s=>{const e=document.querySelector(s);return e.scrollWidth<=e.clientWidth+1})), "Overflow at "+w);
  }
  await ready.first().locator(".inbox-remove").focus();
  await page.keyboard.press("Enter");
  await page.waitForSelector("#inbox-undo:visible");
  assert.equal(await ready.count(),5);
  await page.click("#inbox-undo");
  await ready.nth(5).waitFor();
  await page.selectOption("#inbox-style","3");
  await page.waitForSelector("#inbox-sheet [data-drawn] canvas");
  await ready.first().locator(".inbox-open").click();
  await page.waitForSelector("#inbox",{state:"hidden"});
  await page.waitForFunction(()=>document.querySelector("#ca-studio").dataset.name.startsWith("Orbit"));
  console.log("Multi-file, content deduplication, reload, responsive grid, undo and editing passed.",await page.innerText("#ca-state"));
  await page.waitForFunction(()=>document.querySelector("#ca-state").textContent.includes("Amber CRT"));
  await page.click("#ca-inbox");
  await page.click("#inbox-clear");
  await page.waitForSelector("#inbox-empty:visible");
  await page.click("#inbox-undo");
  await ready.nth(5).waitFor();
  let refused = true;
  await page.route("https://media.example.org/**",route=>{
    const headers={"access-control-allow-origin":"*"};
    if (refused) return route.fulfill({status:403,headers,body:"denied"});
    return route.fulfill({headers,contentType:"image/png",body:fs.readFileSync("sample.png")});
  });
  await page.route("https://wsrv.nl/**",route=>route.abort());
  await page.evaluate(()=>{window.copied="https://media.example.org/item.png"});
  await page.click("#inbox-paste");
  assert.equal(await page.evaluate(()=>window.reads),1);
  assert(!await page.isChecked("#inbox-watch"));
  await page.waitForSelector("#inbox-retry:visible");
  await capture("failed");
  refused=false;
  await page.click("#inbox-retry");
  await ready.nth(6).waitFor();
  await page.evaluate(()=>{
    // No system clipboard contents are read or modified.
    window.copied="ordinary text";
    window.reads=0;
    navigator.clipboard.read=async()=>{
      window.reads++;
      return [new ClipboardItem({"text/plain":new Blob([window.copied],{type:"text/plain"})})];
    };
  });
  assert(!await page.isChecked("#inbox-watch"));
  await page.check("#inbox-watch");
  await page.waitForSelector("#ca-inbox[data-watching]",{state:"attached"});
  await page.evaluate(()=>window.dispatchEvent(new Event("focus")));
  await page.waitForFunction(()=>window.reads>=2);
  assert.equal(await ready.count(),7);
  await page.route("https://media.example.org/other.png",route=>route.fulfill({
    contentType:"image/png", headers:{"access-control-allow-origin":"*"},
    body:fs.readFileSync(path.join(process.argv[2],"archive-card.png"))
  }));
  await page.evaluate(()=>{
    window.copied="https://media.example.org/other.png";
    window.dispatchEvent(new Event("focus"));
  });
  await ready.nth(7).waitFor();
  await page.reload();
  await page.click("#ca-inbox");
  await ready.nth(7).waitFor();
  assert(!await page.isChecked("#inbox-watch"));
  console.log("Clear and undo, failed URL retry, opt-in clipboard fixture, reload reset passed.");
  await page.click("#inbox-clear");
  await page.waitForSelector("#inbox-empty:visible");
  await page.click("#inbox-close");
  const current = await generation();
  const data = await page.evaluateHandle(() => {
    const dt = new DataTransfer();
    dt.setData("text/uri-list","https://media.example.org/item.png");
    document.body.dispatchEvent(new DragEvent("dragenter",{dataTransfer:dt,bubbles:true}));
    return dt;
  });
  const target = page.locator("#ca-drop-save");
  await target.waitFor();
  await target.dispatchEvent("dragover",{dataTransfer:data});
  await capture("drop-library");
  assert(await target.evaluate(el=>{
    const r=el.getBoundingClientRect();
    return document.elementFromPoint(r.x+r.width/2,r.y+r.height/2)===el;
  }));
  await target.dispatchEvent("drop",{dataTransfer:data});
  await ready.first().waitFor();
  assert.equal(await generation(),current);
  assert.equal(await ready.count(),1);
  console.log("Single-image Library drop left the current artwork unchanged.");
  assert.deepEqual(errors,[]);
}

(async()=>{
  const browser=await chromium.launch({executablePath:process.env.CHROME,args:["--enable-unsafe-swiftshader"]});
  try {await run(browser)} finally {await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
