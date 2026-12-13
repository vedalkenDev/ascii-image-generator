// NODE_PATH=<playwright-core parent> node scripts/import-smoke.cjs <Trunk dist> [--live]
const {chromium} = require("playwright-core");
const assert = require("node:assert/strict");
const path = require("node:path");
const fs = require("node:fs");

// The floating collector fills the Library and leaves the artwork alone.
async function collector(page, {generation, pin, errors}) {
  const context = page.context();
  const open = async () => {
    await page.click("#ca-capture");
    await page.click("#ca-collect");
  };
  // Headless browsers have no always-on-top window, so a popup stands in and
  // records how it was asked for. The reload picks the stand-in up.
  const boot = async float => {
    await context.addInitScript(float => {
      const requestWindow = async size => {
        window.floated = size;
        return window.open("", "_blank", `popup,width=${size.width},height=${size.height}`);
      };
      Object.defineProperty(window, "documentPictureInPicture", {configurable:true, value:float ? {requestWindow} : undefined});
    }, float);
    await page.reload();
    await page.waitForSelector("#ca-studio[data-source]:enabled");
  };
  const launch = async () => {
    const [popup] = await Promise.all([page.waitForEvent("popup"), open()]);
    await popup.waitForSelector("#collector");
    // Playwright never answers a routed request made by a blank popup, so the
    // stylesheet the collector asked for is put in by hand.
    assert.equal(await popup.evaluate(() => {
      const link = document.querySelector("link[rel=stylesheet]"), href = link.href;
      link.remove();
      return href;
    }), "https://archive.test/studio/studio.css");
    await popup.addStyleTag({content:fs.readFileSync(path.join(process.argv[2],"studio/studio.css"),"utf8")});
    popup.on("pageerror", e => errors.push(e.message));
    return popup;
  };
  const send = (popup, type, data) => popup.evaluate(([type, data]) => {
    const transfer = new DataTransfer();
    for (const [format, text] of Object.entries(data)) {
      if (format === "file") transfer.items.add(new File([Uint8Array.from(atob(text), c => c.charCodeAt(0))], "dropped.png", {type:"image/png"}));
      else transfer.setData(format, text);
    }
    const event = type === "paste"
      ? new ClipboardEvent("paste", {clipboardData:transfer, bubbles:true, cancelable:true})
      : new DragEvent(type, {dataTransfer:transfer, bubbles:true, cancelable:true});
    document.body.dispatchEvent(event);
    return event.defaultPrevented;
  }, [type, data]);
  const says = (popup, words) => popup.locator("#collector [role=status]").getByText(words).waitFor();
  const library = page.locator("#inbox");

  await boot(false);
  const first = await generation();
  let popup = await launch();
  assert.equal(await popup.evaluate(() => document.compatMode), "CSS1Compat");
  assert(await popup.getByText(/beside the page/).isVisible());
  assert.equal(await popup.evaluate(() => getComputedStyle(document.querySelector("#collector")).backgroundColor), "rgb(18, 19, 17)");
  assert(await popup.evaluate(() => document.querySelector("#collector").scrollWidth <= innerWidth));
  assert(await send(popup, "dragover", {"text/uri-list":pin}));
  assert(await send(popup, "drop", {"text/uri-list":pin}));
  await says(popup, "1 picture in the Library.");
  const arrival = page.locator("#ca-arrival");
  await arrival.getByText("1 picture added to Library").waitFor();
  assert(await arrival.locator("img").evaluate(async img => { await img.decode(); return img.naturalWidth > 0; }));
  await send(popup, "paste", {"text/plain":pin});
  await says(popup, "Already in the Library.");
  await send(popup, "paste", {"text/plain":"a sentence without a picture"});
  await says(popup, "That held no picture or link.");
  await send(popup, "drop", {"text/uri-list":"https://denied.test/blocked.jpg"});
  await says(popup, /1 could not be read/);
  assert(await arrival.getByText("1 picture added to Library").isVisible());
  const another = await page.evaluate(() => document.createElement("canvas").toDataURL().split(",")[1]);
  await send(popup, "drop", {file:another});
  await arrival.getByText("2 pictures added to Library").waitFor();
  assert(!await library.isVisible());
  assert.equal(await generation(), first);

  const pages = context.pages().length;
  await open();
  assert.equal(context.pages().length, pages, "Expected the open collector to be used again");
  await popup.click("#collector button");
  await library.waitFor();
  assert(!await arrival.isVisible());
  await says(popup, /The Library is open/);
  await page.click("#inbox-close");

  // A dropped file is still read when the collector closes straight after.
  await send(popup, "drop", {file:fs.readFileSync(path.join(process.argv[2],"archive-card.png")).toString("base64")});
  await popup.close();
  await page.waitForFunction(() => document.querySelector("#ca-inbox b").textContent === "4" && !document.querySelector("#ca-inbox[data-busy]"));
  await arrival.getByRole("button", {name:"Dismiss notification"}).click();
  assert(!await arrival.isVisible());
  assert(!await library.isVisible());
  await page.click("#ca-inbox");
  await page.waitForFunction(() => document.querySelectorAll("#inbox-sheet [data-state=ready]").length === 3);
  await page.click("#inbox-close");
  assert.equal(await generation(), first);
  popup = await launch();
  await says(popup, "4 pictures in the Library.");
  await Promise.all([popup.waitForEvent("close"), page.reload()]);
  await page.waitForSelector("#ca-open:enabled");

  await page.evaluate(() => { window.open = () => null; });
  await open();
  await page.getByText(/blocked the collector/).waitFor();
  assert(await page.locator("#ca-import [data-capture]").isVisible());

  await boot(true);
  popup = await launch();
  assert.deepEqual(await page.evaluate(() => window.floated), {width:340, height:300});
  await popup.close();
  console.log("Collector drop, paste, reuse, deliberate Library view, early close, blocked popup and floating window passed.");
}

// Exercise the generated bookmark against a covered image with a different
// page preview. Real browser input must select the image without hitting Save.
// Every pick has to end up in one editor tab.
async function picker(page, {generation, pin, cosmos, another, origin}) {
  const context = page.context();
  await page.click("#ca-capture");
  assert(await page.isVisible("#ca-picker[draggable=true]"));
  assert(!await page.isVisible("#ca-picker-copy"));
  await page.click("#ca-picker");
  await page.locator("#ca-capture-menu [role=status]").getByText(/bookmarks bar/).waitFor();
  await page.click("#ca-capture-menu summary");
  assert(await page.isVisible("#ca-picker-copy"));
  await page.keyboard.press("Escape");
  const link = await page.locator("#ca-picker").getAttribute("href");
  assert(link.startsWith("javascript:"));
  const source = await context.newPage();
  await source.route("https://www.pinterest.com/pin/123/", route => route.fulfill({
    contentType:"text/html", body:`
      <meta property="og:image" content="https://i.pinimg.com/wrong.jpg">
      <img style="pointer-events:none;width:300px;height:200px" src="${pin}">
      <img style="position:absolute;top:300px;left:8px;width:300px;height:200px" src="${cosmos}">
      <img style="position:absolute;top:300px;left:350px;width:300px;height:200px" src="${another}">
      <div style="height:150vh"></div>
      <button style="position:absolute;top:20px;left:20px" onclick="window.saved=true">Save</button>`
  }));
  await source.goto("https://www.pinterest.com/pin/123/");
  const activate = () => source.evaluate(decodeURIComponent(link.slice("javascript:".length)));
  const PIN = [35,30], COSMOS = [100,400], ANOTHER = [400,340];
  const status = source.getByRole("status");
  const tabs = [];
  const openedTab = tab => tabs.push(tab);
  context.on("page", openedTab);
  const pick = async at => {
    await activate();
    const [tab] = await Promise.all([context.waitForEvent("page",{timeout:5000}), source.mouse.click(...at)]);
    return tab;
  };
  // The tab the bookmark opens hands its picture over and closes.
  const forwarded = async at => {
    const open = context.pages().length, tab = await pick(at);
    if (!tab.isClosed()) await tab.waitForEvent("close",{timeout:10000});
    assert.equal(context.pages().length, open);
  };
  const shows = (editor, name) => editor.waitForFunction(name => document.querySelector("#ca-studio")?.dataset.name === name, name);
  const collected = (editor, count) => editor.waitForFunction(count =>
    document.querySelector("#ca-inbox b").textContent === String(count) && !document.querySelector("#ca-inbox[data-busy]"), count);
  const library = page.locator("#inbox");
  const visit = async () => {
    await page.goto(origin);
    await page.waitForSelector("#ca-studio[data-source]:enabled");
  };

  await activate();
  await source.keyboard.press("Escape");
  await source.click("button");
  assert(await source.evaluate(() => window.saved));
  await source.evaluate(() => window.saved = false);

  // The sender must finish while the editor's Library module is stalled.
  const stall = () => {};
  let release;
  const gate = new Promise(resolve => { release = resolve; });
  const pauseHandoff = async route => { await gate; await route.fallback(); };
  await context.route("**/studio/pick-session.js", pauseHandoff);
  await context.route("**/studio/inbox.js", stall);
  try {
    const sender = await pick(PIN);
    await sender.waitForSelector("#ca-app", {state:"attached"});
    assert(!await sender.isVisible("#ca-app"), "sender flashed the editor");
    await source.mouse.click(...PIN);
    await source.mouse.click(...COSMOS);
    await status.filter({hasText:/2 queued/}).waitFor();
    const closed = sender.waitForEvent("close", {timeout:10000});
    release();
    await closed;
  } finally {
    release();
    await context.unroute("**/studio/pick-session.js", pauseHandoff);
    await context.unroute("**/studio/inbox.js", stall);
  }
  assert(!await source.evaluate(() => window.saved));
  await shows(page, "abcdef.jpg");
  await collected(page, 1);
  await status.filter({hasText:/Sent to ASCII/}).waitFor();
  const opened = await generation();
  await page.focus("#ca-inbox");
  await source.mouse.click(...COSMOS);
  await status.filter({hasText:/Already sent/}).waitFor();
  await source.mouse.wheel(0, 100);
  await source.waitForFunction(() => scrollY > 0);
  await source.mouse.click(...ANOTHER);
  await collected(page, 2);
  assert.equal(tabs.length, 1, "later clicks must never open another transfer tab");
  await source.keyboard.press("Escape");
  assert(!await status.isVisible());
  await source.evaluate(() => scrollTo(0, 0));
  assert(!await library.isVisible());
  assert.equal(await generation(), opened);
  assert.equal(await page.evaluate(() => document.activeElement.id), "ca-inbox");
  await page.locator("#ca-arrival").getByRole("button", {name:"View Library"}).click();
  await library.waitFor();
  assert(!await page.isVisible("#ca-arrival"));
  await page.click("#inbox-clear");
  await page.waitForSelector("#inbox-empty:visible");

  // After a reload the first pick may open again, but not over a dialog.
  await visit();
  const untouched = await generation();
  await page.click("#ca-inbox");
  // Without a shared worker the bookmark still sends one legacy #ascii-pick.
  await source.evaluate(() => { window.SharedWorker = undefined; });
  await forwarded(PIN);
  assert(!await status.isVisible());
  await source.reload();
  await page.waitForSelector("#inbox-sheet [data-state=ready]");
  assert(await library.isVisible());
  assert(!await page.isVisible("#ca-arrival"));
  assert.equal(await generation(), untouched);
  await page.click("#inbox-clear");
  await page.waitForSelector("#inbox-empty:visible");
  console.log("Picker queued fast clicks, scrolled, skipped duplicates, reused one tab and supported the single-pick bookmark.");

  // With no editor open, the new tab is the editor and stays one.
  await page.goto("about:blank");
  const cold = await pick(PIN);
  await shows(cold, "abcdef.jpg");
  assert(await cold.isVisible("#ca-app"));
  assert(!await cold.isVisible("#ca-arrival"));
  assert.equal(new URL(cold.url()).hash, "");
  assert(await cold.evaluate(() => window.opener === null));
  await visit();
  const standby = await generation();
  const before = tabs.length;
  await source.mouse.click(...COSMOS);
  await collected(cold, 1);
  assert.equal(tabs.length, before);
  assert.equal(await generation(), standby);
  await cold.close();
  await status.filter({hasText:/reconnect/}).waitFor();
  await source.mouse.click(...PIN); // Reconnect on an explicit click.
  await shows(page, "abcdef.jpg");
  console.log("Picker cold start, one receiver among two editors and succession passed.");

  // An editor too busy to answer loses its place, drops the picks it missed
  // and queues again.
  await visit();
  const missed = await generation();
  const hung = page.evaluate(() => { for (const until = Date.now() + 8000; Date.now() < until;); });
  const fallback = await pick(PIN);
  await shows(fallback, "abcdef.jpg");
  assert(await fallback.isVisible("#ca-app"));
  await hung;
  await forwarded(COSMOS);
  await collected(fallback, 1);
  assert.equal(await generation(), missed);
  await fallback.click("#ca-inbox");
  await fallback.click("#inbox-clear");
  await fallback.waitForSelector("#inbox-empty:visible");
  await fallback.close();
  await forwarded(PIN);
  await shows(page, "abcdef.jpg");
  await source.close();
  context.off("page", openedTab);
  await visit();
  assert.equal(await page.locator("#ca-inbox b").isVisible(), false);
  const invalid = await context.newPage();
  await invalid.goto(origin + "/#ascii-pick=%ZZ");
  await invalid.locator("#ca-import").getByText(/does not hold/).waitFor();
  assert.equal(new URL(invalid.url()).hash, "");
  assert(await invalid.isVisible("#ca-app"));
  await invalid.close();
  console.log("Picker fell back to its own tab once when the editor hung, and the editor took picks again afterwards.");
}

async function check(browser) {
  const context = await browser.newContext({viewport:{width:1280,height:800}});
  const fixture = await context.newPage();
  await fixture.setContent('<title>ASCII crop fixture 4278</title><style>body{background:#fa0;animation:paint 1s infinite alternate}@keyframes paint{to{background:#fb0}}div{position:fixed;inset:25%;background:#028}</style><div></div>');
  // Simulate a site's hover controls fading out after the pointer leaves.
  await fixture.addStyleTag({content:`
    div::after { content:"Save"; position:absolute; inset:0; background:red;
      opacity:0; transition:opacity 600ms 400ms; }
    div:hover::after { opacity:1; transition:none; }
  `});
  await fixture.mouse.move(640,400);
  const overlay = () => fixture.evaluate(() => getComputedStyle(document.querySelector("div"),"::after").opacity);
  assert.equal(await overlay(),"1");
  const page = await context.newPage();
  page.setDefaultTimeout(15000);
  const errors = [], requests = [];
  page.on("pageerror", e => errors.push(e.message));
  const origin = "https://archive.test";
  const live = process.argv.includes("--live");
  const pin = "https://i.pinimg.com/474x/aa/bb/cc/abcdef.jpg", cosmos = "https://cdn.cosmos.so/valid";
  const another = "https://cdn.cosmos.so/another";
  // The collector is a window of its own, so this covers the whole context.
  await context.route("**/*", async route => {
    const url = new URL(route.request().url());
    if (url.origin === origin) {
      const file = path.join(process.argv[2], url.pathname.slice(1) || "index.html");
      return fs.existsSync(file) ? route.fulfill({path:file}) : route.abort();
    }
    requests.push(url.href);
    if (live) return route.continue();
    const headers = {"access-control-allow-origin":"*"};
    if (url.hostname === "r.jina.ai" && url.pathname.endsWith("/e/12345")) {
      return route.fulfill({headers, contentType:"text/html", body:'<meta content="https://cdn.cosmos.so/valid" property="og:image">'});
    }
    if (url.href === another) return route.fulfill({headers, path:path.join(process.argv[2],"archive-card.png")});
    if (url.href === cosmos || url.href === pin) {
      return route.fulfill({headers, contentType:"image/png", body:fs.readFileSync("sample.png")});
    }
    if (url.hostname === "i.pinimg.com" && url.pathname.includes("originals")) {
      return route.fulfill({headers, contentType:"image/jpeg", body:"broken image"});
    }
    if (url.hostname === "slow.test") return;
    return route.fulfill({headers,status:403,body:"denied"});
  });
  await page.goto(origin);
  await page.waitForSelector("#ca-open:enabled");
  const source = page.locator("#ca-studio");
  const generation = () => source.getAttribute("data-source");
  const changed = gen => page.waitForFunction(g => document.querySelector("#ca-studio").dataset.source !== g, gen);
  const drop = url => page.evaluate(url => {
    const dataTransfer = new DataTransfer();
    dataTransfer.setData("text/uri-list", url);
    for (const type of ["dragenter","drop"]) document.body.dispatchEvent(new DragEvent(type,{dataTransfer,bubbles:true,cancelable:true}));
  }, url);
  const size = () => source.evaluate(el => [+el.dataset.width,+el.dataset.height]);
  if (live) {
    for (const url of ["https://cdn.cosmos.so/c643f059-5cb9-4ead-a3d8-4beb4dc400ea", "https://i.pinimg.com/736x/a7/66/56/a76656e966b1958f568d63c3f1c05aec.jpg","https://www.pinterest.com/pin/99360735500167749/","https://www.cosmos.so/e/1205685659"]) {
      const before = await generation();
      await drop(url);
      await page.waitForFunction(() => document.querySelector("#ca-import").dataset.tone !== "busy" || document.querySelector("#ca-import").hidden, null,{timeout:65000});
      if (await page.locator("#ca-import").isVisible()) {
        console.log(url, "blocked",await page.locator("#ca-import").innerText());
        process.exitCode = 1;
      } else {
        await changed(before);
        console.log(url, await size());
      }
    }
    return;
  }
  await page.evaluate(() => {
    const get = navigator.mediaDevices.getDisplayMedia.bind(navigator.mediaDevices);
    navigator.mediaDevices.getDisplayMedia = async opts => {
      const stream = await get(opts);
      window.tracks = stream.getTracks();
      return stream;
    };
    // Inspect the PNG that reaches the editor, independently of the preview.
    window.addEventListener("message", ({data}) => {
      if (data?.name === "capture.png" && data.bytes) window.captured = new Blob([data.bytes]);
    });
    window.center = image => {
      const c = document.createElement("canvas");
      c.width = c.height = 1;
      const ctx = c.getContext("2d");
      const w = image.videoWidth || image.width, h = image.videoHeight || image.height;
      ctx.drawImage(image, w/2, h/2, 1,1,0,0,1,1);
      return [...ctx.getImageData(0,0,1,1).data].slice(0,3);
    };
  });
  const frame = page.locator("#capture video");
  const trackStopped = () => page.waitForFunction(() => tracks.every(t => t.readyState === "ended"));
  const capture = async () => {
    await page.click("#ca-capture");
    await page.click("#ca-capture-menu [data-capture]");
    await page.locator("#ca-capture-menu").waitFor({state:"hidden"});
    await page.waitForSelector("#capture-all:enabled");
    assert(await frame.isVisible());
    assert(await page.locator("#capture-live").isVisible());
    assert.deepEqual(await page.evaluate(() => tracks.map(t => [t.kind,t.readyState])), [["video","live"]]);
  };
  let before = await generation();
  await capture();
  const bounds = await frame.boundingBox();
  const [w,h] = await frame.evaluate(v => [v.videoWidth,v.videoHeight]);
  // Leave the overlay up longer than the old three-second deadline.
  await page.waitForFunction(() => {
    const video = document.querySelector("#capture video");
    return video.currentTime > 3.2 && center(video)[0] > 240;
  });
  await page.mouse.move(bounds.x+bounds.width*.75,bounds.y+bounds.height*.75);
  await page.mouse.down();
  await page.mouse.move(bounds.x+bounds.width*.25,bounds.y+bounds.height*.25,{steps:6});
  await page.mouse.up();
  assert.equal(await overlay(),"1");
  await fixture.mouse.move(10,10);
  await page.waitForFunction(() => center(document.querySelector("#capture video"))[2] > 130);
  await page.click("#capture-part");
  await trackStopped();
  await changed(before);
  const [cw,ch] = await size();
  assert(Math.abs(cw-w/2)<4 && Math.abs(ch-h/2)<4);
  before = await generation();
  const rgb = await page.evaluate(async () => center(await createImageBitmap(window.captured)));
  assert(rgb[0]<10 && rgb[1]<45 && rgb[2]>130, "Expected the blue picture underneath the red hover");
  console.log("Live selection survived a long hover and imported the uncovered pixels.");
  for (const cancel of [() => page.click("#capture-cancel"), () => page.keyboard.press("Escape")]) {
    await capture();
    await cancel();
    await trackStopped();
    assert.equal(await frame.isVisible(),false);
    assert.equal(await generation(),before);
  }
  await capture();
  await page.click("#capture-stop");
  await trackStopped();
  assert(await page.locator("#capture canvas").isVisible());
  assert(!await page.locator("#capture-live").isVisible());
  await page.click("#capture-all");
  await changed(before);
  assert.deepEqual(await size(),[w,h]);
  assert.deepEqual(requests,[]);
  console.log("Cancel, Escape, freeze, whole frame and no uploads passed.");
  before = await generation();
  await capture();
  await page.evaluate(() => {
    const clipboardData = new DataTransfer();
    clipboardData.setData("text/plain","https://www.cosmos.so/e/12345");
    document.activeElement.dispatchEvent(new ClipboardEvent("paste",{clipboardData,bubbles:true,cancelable:true}));
  });
  await trackStopped();
  await changed(before);
  assert.equal(await source.getAttribute("data-name"),"cosmos-12345");
  assert(!await frame.isVisible());
  before = await generation();
  await capture();
  await fixture.close();
  await trackStopped();
  await page.locator("#capture").waitFor({state:"hidden"});
  assert.equal(await generation(),before);
  console.log("In-preview link import and closing the source tab passed.");
  await drop(pin);
  await changed(before);
  assert(requests.includes(pin));
  assert.equal(await page.locator("#ca-app[data-drag]").count(),0);
  before = await generation();
  await drop("https://slow.test/slow.png");
  await page.waitForSelector("#ca-import[data-tone=busy]");
  await page.evaluate(() => {
    const clipboardData = new DataTransfer();
    clipboardData.setData("text/plain","https://www.cosmos.so/e/12345?secret=no");
    document.body.dispatchEvent(new ClipboardEvent("paste",{clipboardData,bubbles:true,cancelable:true}));
  });
  await changed(before);
  assert.equal(await source.getAttribute("data-name"),"cosmos-12345");
  assert(!requests.some(url => url.includes("secret")));
  before = await generation();
  await drop("https://denied.test/blocked.jpg");
  await page.waitForSelector("#ca-import [data-capture]:visible");
  assert.equal(await generation(),before);
  await page.evaluate(() => {navigator.mediaDevices.getDisplayMedia = async () => {throw new DOMException("Cancelled","NotAllowedError")};});
  await page.click("#ca-import [data-capture]");
  await page.getByText(/Capture cancelled/).waitFor();
  assert.equal(await generation(),before);
  await page.click("#ca-import .ca-toast-close");
  await picker(page, {generation, pin, cosmos, another, origin});
  await collector(page, {generation, pin, errors});
  assert.deepEqual(errors,[]);
  console.log("Decode fallback, supplied Pinterest URL, paste, Cosmos lookup, supersession, blocked drop and denied capture passed.");
}

(async () => {
  const browser = await chromium.launch({executablePath:process.env.CHROME,args:["--enable-unsafe-swiftshader","--auto-select-tab-capture-source-by-title=ASCII crop fixture 4278"]});
  try { await check(browser); } finally { await browser.close(); }
})().catch(error => {console.error(error); process.exitCode=1;});
