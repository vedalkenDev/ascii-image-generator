#!/usr/bin/env node
// End-to-end check of Send to ASCII in a real Chromium, with the extension
// loaded and the built generator served under its GitHub Pages subpath.
//
//   node extension/test/e2e.mjs --dist <published files> --chrome <executable> \
//        --playwright <dir holding node_modules/playwright-core> [--shots <dir>]
//
// It builds a test copy of the extension into a temporary folder, serves
// the generator on localhost and fixture pages on 127.0.0.1 (a separate
// origin), and drives the same entry points a person uses: the context
// menu handler, pick mode with real mouse clicks, and the generator handshake.

import { execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, rmSync, existsSync, mkdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";
import { crc32, deflateSync } from "node:zlib";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const args = process.argv.slice(2);
const arg = (name) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : undefined;
};
const DIST = arg("--dist");
const CHROME = arg("--chrome");
const PW = arg("--playwright");
const SHOTS = arg("--shots");
if (!DIST || !CHROME || !PW) {
  console.error("usage: e2e.mjs --dist <dir> --chrome <exe> --playwright <dir> [--shots <dir>]");
  process.exit(2);
}
const { chromium } = createRequire(join(PW, "node_modules", "/"))("playwright-core");

// ------------------------------------------------------------ fixtures

// A small real PNG: a diagonal gradient, so a decoder has something to chew.
function png(width, height, tint = [0, 0, 0]) {
  const raw = Buffer.alloc((width * 3 + 1) * height);
  for (let y = 0; y < height; y++) {
    const row = y * (width * 3 + 1);
    for (let x = 0; x < width; x++) {
      const v = Math.round(((x + y) / (width + height)) * 255);
      raw[row + 1 + x * 3] = (v + tint[0]) & 255;
      raw[row + 2 + x * 3] = (255 - v + tint[1]) & 255;
      raw[row + 3 + x * 3] = (v / 2 + tint[2]) & 255;
    }
  }
  const chunk = (type, data) => {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const body = Buffer.concat([Buffer.from(type), data]);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(body));
    return Buffer.concat([len, body, crc]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = 2;
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

const IMAGES = {
  "/img/photo-400.png": png(400, 300),
  "/img/photo-800.png": png(800, 600, [40, 0, 0]),
  "/img/backdrop.png": png(640, 360, [0, 60, 0]),
  "/img/locked.png": png(320, 240, [0, 0, 90]),
  "/img/blobbed.png": png(300, 200, [90, 90, 0]),
};

const page = (title, body, script = "") => `<!doctype html><meta charset=utf-8><title>${title}</title>
<style>body{margin:0;font:14px system-ui;background:#eee}main{padding:40px}</style>
<main>${body}</main><script>${script}</script>`;

const PAGES = {
  "/plain.html": page(
    "plain",
    `<img id=target alt=photo width=400 height=300 src="/img/photo-400.png"
      srcset="/img/photo-400.png 400w, /img/photo-800.png 800w" sizes="400px">`,
  ),
  // A transparent overlay over the image, like galleries that catch clicks.
  "/overlay.html": page(
    "overlay",
    `<div style="position:relative;width:400px;height:300px">
       <img id=target alt="" src="/img/photo-800.png" width=400 height=300>
       <div id=shield style="position:absolute;inset:0;background:rgba(0,0,0,.01)"></div>
     </div>`,
    `document.getElementById('shield').addEventListener('click',()=>{document.title='overlay-clicked'})`,
  ),
  "/background.html": page(
    "background",
    `<div id=target role=img aria-label=backdrop style="width:640px;height:360px;background:url('/img/backdrop.png') center/cover"></div>`,
  ),
  // A site that replaces the browser's menu, like Cosmos.
  "/menu.html": page(
    "menu",
    `<img id=target alt=photo width=400 height=300 src="/img/photo-400.png">
     <div id=menu hidden style="position:fixed;background:#fff;border:1px solid;padding:8px">Site menu</div>`,
    `addEventListener('contextmenu',e=>{e.preventDefault();const m=document.getElementById('menu');m.hidden=false;m.style.left=e.clientX+'px';m.style.top=e.clientY+'px';});`,
  ),
  "/blob.html": page(
    "blob",
    `<img id=target alt=blob width=300 height=200>`,
    `fetch('/img/blobbed.png').then(r=>r.blob()).then(b=>{document.getElementById('target').src=URL.createObjectURL(b);document.title='blob-ready'});`,
  ),
  // Hotlink-protected art under the kind of chrome galleries draw on top:
  // a provenance badge, round buttons and a creator line, all plain HTML
  // in pure red so any of it leaking into an import is easy to detect.
  "/locked.html": page(
    "locked",
    `<div style="position:relative;width:320px;height:240px">
       <img id=target alt=locked width=320 height=240 src="/img/locked.png">
       <span style="position:absolute;left:8px;bottom:8px;padding:4px 8px;border-radius:12px;background:#f00;color:#fff">AI modified</span>
       <button style="position:absolute;right:8px;bottom:8px;width:32px;height:32px;border-radius:50%;border:0;background:#f00">+</button>
       <button style="position:absolute;right:48px;bottom:8px;width:32px;height:32px;border-radius:50%;border:0;background:#f00">?</button>
       <div style="position:absolute;left:8px;top:8px;color:#f00;font-weight:700">creator</div>
     </div>`,
  ),
  // Tries to talk to the generator from another origin, in a frame.
  "/evil.html": page(
    "evil",
    "",
    `const bytes=new Uint8Array([137,80,78,71]).buffer;
     parent.postMessage({channel:'send-to-ascii',v:1,kind:'still',id:'evil-1',name:'evil.png',bytes},'*');
     parent.postMessage({channel:'cosmic-archive',v:1,kind:'ack',id:'x',ok:true},'*');`,
  ),
  "/not-image.html": "<!doctype html><html><body>not an image</body></html>",
};

const MIME = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".json": "application/json", ".zip": "application/zip" };

const gate = { wasmDelay: 0, slowDelay: 0 };
const PREFIX = "/ascii-image-generator/";

function serveGenerator(req, res) {
  const url = new URL(req.url, "http://x");
  if (!url.pathname.startsWith(PREFIX)) {
    res.writeHead(404).end();
    return;
  }
  let rel = url.pathname.slice(PREFIX.length) || "index.html";
  const file = normalize(join(DIST, rel));
  if (!file.startsWith(normalize(DIST)) || !existsSync(file)) {
    res.writeHead(404).end();
    return;
  }
  const send = () => {
    res.writeHead(200, { "content-type": MIME[extname(file)] ?? "application/octet-stream", "cache-control": "no-store" });
    res.end(readFileSync(file));
  };
  if (file.endsWith("studio.wasm.js") && gate.wasmDelay) setTimeout(send, gate.wasmDelay);
  else send();
}

function serveFixtures(req, res) {
  const url = new URL(req.url, "http://x");
  if (url.pathname === "/img/locked.png" && !req.headers.referer) {
    // Hotlink protection: only pages of this site may load it.
    res.writeHead(403, { "content-type": "text/plain" }).end("forbidden");
    return;
  }
  if (url.pathname === "/img/slow.png") {
    setTimeout(() => res.writeHead(200, { "content-type": "image/png" }).end(IMAGES["/img/photo-400.png"]), gate.slowDelay);
    return;
  }
  if (url.pathname === "/img/huge.png") {
    res.writeHead(200, { "content-type": "image/png", "content-length": String(26 * 1024 * 1024) });
    res.end(Buffer.alloc(16));
    return;
  }
  if (IMAGES[url.pathname]) {
    res.writeHead(200, { "content-type": "image/png" }).end(IMAGES[url.pathname]);
    return;
  }
  if (PAGES[url.pathname] != null) {
    res.writeHead(200, { "content-type": "text/html; charset=utf-8" }).end(PAGES[url.pathname]);
    return;
  }
  res.writeHead(404).end();
}

const listen = (handler, host) =>
  new Promise((resolve) => {
    const server = createServer(handler);
    server.listen(0, host, () => resolve(server));
  });

// ------------------------------------------------------------ harness

const results = [];
async function check(name, fn) {
  const t = Date.now();
  try {
    const detail = await fn();
    results.push({ name, ok: true, detail, ms: Date.now() - t });
    console.log(`ok   ${name}${detail ? `  (${detail})` : ""}`);
  } catch (e) {
    results.push({ name, ok: false, detail: e.message, ms: Date.now() - t });
    console.log(`FAIL ${name}\n     ${e.message.split("\n").join("\n     ")}`);
  }
}
const assert = (cond, message) => {
  if (!cond) throw new Error(message);
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(fn, message, timeout = 20000) {
  const end = Date.now() + timeout;
  let last;
  while (Date.now() < end) {
    last = await fn();
    if (last) return last;
    await sleep(100);
  }
  throw new Error(`${message} (last: ${JSON.stringify(last)})`);
}

// ------------------------------------------------------------ run

const genServer = await listen(serveGenerator, "localhost");
const fixServer = await listen(serveFixtures, "127.0.0.1");
const GEN = `http://localhost:${genServer.address().port}${PREFIX}`;
const FIX = `http://127.0.0.1:${fixServer.address().port}`;

const work = mkdtempSync(join(tmpdir(), "send-to-ascii-e2e-"));
const extOut = join(work, "ext");
execFileSync(process.execPath, [
  join(ROOT, "scripts", "build-extension.mjs"),
  "--test",
  "--generator", GEN,
  // Test only: the fixtures send no CORS headers, so reading them needs the
  // host access a person grants from the popup's Allow button.
  "--grant", "<all_urls>",
  "--out", extOut,
]);
const EXT = join(extOut, "chromium");

const context = await chromium.launchPersistentContext(join(work, "profile"), {
  executablePath: CHROME,
  headless: false,
  viewport: { width: 1280, height: 800 },
  args: ["--headless=new", `--disable-extensions-except=${EXT}`, `--load-extension=${EXT}`, "--no-first-run"],
});

let failed = false;
try {
  const sw = context.serviceWorkers()[0] ?? (await context.waitForEvent("serviceworker"));
  const extId = new URL(sw.url()).host;
  const bg = (fn, arg) => sw.evaluate(fn, arg);
  const status = () => bg(() => __test.getStatus());
  const pending = () => bg(async () => !!(await __test.readPending()));
  const tabOf = (url) =>
    bg(async (u) => (await chrome.tabs.query({})).find((t) => t.url === u), url);
  const generatorTabs = () => context.pages().filter((p) => p.url().startsWith(GEN));
  const appState = async (gen) => (await gen.textContent("#filename"))?.replace(/\s+/g, " ").trim();

  // Records every ack the app posts, so tests can read them.
  const watchAcks = (gen) =>
    gen.evaluate(() => {
      window.__acks = [];
      window.__stills ??= [];
      addEventListener("message", (e) => {
        if (e.source === window && e.data?.channel === "send-to-ascii" && e.data.kind === "still") window.__stills.push({ name: e.data.name, bytes: Array.from(new Uint8Array(e.data.bytes)) });
        if (e.source === window && e.data?.channel === "cosmic-archive" && e.data.kind === "ack") window.__acks.push(e.data);
      });
    });

  // Waits for a transfer to finish and the generator to show it.
  let since = Date.now();
  async function delivered(name) {
    const s = await until(async () => {
      const s = await status();
      return s.at > since && (s.state === "sent" || s.state === "error") ? s : null;
    }, `no result for ${name}`);
    since = s.at;
    assert(s.state === "sent", `expected sent, got ${s.state}: ${s.message}`);
    assert(!(await pending()), "pending slot was not cleared after the ack");
    const gen = generatorTabs()[0];
    const shown = await until(async () => {
      const text = await appState(gen);
      return text?.includes(s.name) ? text : null;
    }, `generator does not show ${s.name}`);
    return { s, shown };
  }

  // The bytes the generator was handed for a transfer equal the source file.
  async function sameBytes(gen, name, file) {
    const got = await gen.evaluate((n) => window.__stills.findLast((x) => x.name === n)?.bytes, name);
    assert(got && Buffer.from(got).equals(IMAGES[file]), `${name} bytes differ from ${file}`);
  }

  async function pickOn(path, { button = "left", at } = {}) {
    const p = await context.newPage();
    await p.goto(FIX + path);
    if (path === "/blob.html") await p.waitForFunction(() => document.title === "blob-ready");
    await p.waitForFunction(() => {
      const t = document.getElementById("target");
      return t.tagName !== "IMG" || t.complete;
    });
    const tab = await tabOf(FIX + path);
    const started = await bg((t) => __test.startPick(t), tab);
    assert(started.ok, `pick mode did not start: ${started.error}`);
    const box = await p.locator("#target").boundingBox();
    const x = at?.x ?? box.x + box.width / 2;
    const y = at?.y ?? box.y + box.height / 2;
    await p.mouse.move(x - 5, y - 5);
    await p.mouse.move(x, y, { steps: 3 });
    await sleep(80);
    if (SHOTS) await p.screenshot({ path: join(SHOTS, `pick-${path.slice(1, -5)}.png`) });
    await p.mouse.click(x, y, { button });
    return p;
  }

  // --------------------------------------------------- the generator
  const gen = await context.newPage();
  await gen.goto(GEN);

  await check("generator listens and sees the extension", async () => {
    await gen.waitForFunction(() => document.documentElement.dataset.sendToAscii === "1", null, { timeout: 60000 });
    const v = await gen.evaluate(() => document.documentElement.dataset.sendToAsciiExtension);
    assert(v === "1.0.2", `bridge marker is ${v}`);
    return `subpath ${PREFIX}, bridge v${v}`;
  });
  await watchAcks(gen);

  // --------------------------------------------------- context menu
  await check("context menu: plain image arrives in the open generator tab", async () => {
    const p = await context.newPage();
    await p.goto(FIX + "/plain.html");
    await p.waitForFunction(() => document.getElementById("target").complete);
    const src = await p.evaluate(() => document.getElementById("target").currentSrc);
    const tab = await tabOf(FIX + "/plain.html");
    const before = generatorTabs().length;
    const r = await bg(([info, t]) => __test.fromContextMenu(info, t), [{ srcUrl: src, frameId: 0, menuItemId: "send-image" }, tab]);
    assert(r.ok && !r.opened, `send: ${JSON.stringify(r)}`);
    const { s, shown } = await delivered("plain");
    assert(generatorTabs().length === before, "a second generator tab was opened");
    const acks = await gen.evaluate(() => window.__acks);
    assert(acks.some((a) => a.id === s.id && a.ok), "no ok ack for the transfer id");
    await p.close();
    return `${s.name}, ${s.size} bytes, reused tab, app: "${shown}"`;
  });

  // --------------------------------------------------- pick mode
  await check("pick mode: image under a transparent overlay", async () => {
    const p = await pickOn("/overlay.html");
    const { s } = await delivered("overlay");
    assert(s.name === "photo-800.png", `name ${s.name}`);
    await sameBytes(gen, s.name, "/img/photo-800.png");
    assert((await p.title()) !== "overlay-clicked", "the page saw the click");
    await p.close();
    return `${s.name}; page click swallowed`;
  });

  await check("pick mode: CSS background image", async () => {
    const p = await pickOn("/background.html");
    const { s } = await delivered("background");
    assert(s.name === "backdrop.png", `name ${s.name}`);
    await sameBytes(gen, s.name, "/img/backdrop.png");
    await p.close();
    return s.name;
  });

  await check("pick mode: site with its own context menu, picked by right-click", async () => {
    const p = await pickOn("/menu.html", { button: "right" });
    const { s } = await delivered("menu");
    assert(await p.locator("#menu").isHidden(), "the site's menu opened during pick");
    // After the pick, the page's handlers are its own again.
    const box = await p.locator("#target").boundingBox();
    await p.mouse.click(box.x + 10, box.y + 10, { button: "right" });
    assert(await p.locator("#menu").isVisible(), "the site's menu stayed blocked after pick mode ended");
    await p.close();
    return `${s.name}; site menu untouched during pick, restored after`;
  });

  await check("pick mode: blob: image is read in the page", async () => {
    const p = await pickOn("/blob.html");
    const { s } = await delivered("blob");
    await sameBytes(gen, s.name, "/img/blobbed.png");
    await p.close();
    return `${s.name}, ${s.size} bytes, byte-identical`;
  });

  await check("pick mode: unreadable original under page chrome is never imported", async () => {
    const before = await gen.evaluate(() => (window.__stills ??= []).length);
    const p = await pickOn("/locked.html");
    const s = await until(async () => {
      const s = await status();
      return s.at > since && (s.state === "sent" || s.state === "error") ? s : null;
    }, "no result for locked");
    since = s.at;
    await sleep(500);
    const stills = await gen.evaluate((n) => window.__stills.slice(n), before);
    if (SHOTS) for (const x of stills) writeFileSync(join(SHOTS, `leaked-${x.name}`), Buffer.from(x.bytes));
    assert(stills.length === 0, `the generator received ${stills.map((x) => x.name)}`);
    assert(s.state === "error" && !s.capture, `expected a refusal, got ${JSON.stringify(s)}`);
    assert(!(await pending()), "a transfer was queued");
    assert(s.blocked.includes(new URL(FIX).host), `blocked hosts ${s.blocked}`);
    assert(s.retry?.[0] === FIX + "/img/locked.png", `retry ${s.retry}`);
    // Retrying from the popup while the site still refuses fails the same way.
    const again = await bg(() => __test.handle({ type: "retry" }, { id: chrome.runtime.id, url: chrome.runtime.getURL("popup.html") }));
    assert(!again.ok && again.blocked.length, `retry: ${JSON.stringify(again)}`);
    assert(!(await pending()), "retry queued a transfer");
    assert((await gen.evaluate((n) => window.__stills.length - n, before)) === 0, "retry reached the generator");
    const strip = await p.evaluate(() => document.querySelector("send-to-ascii-ui") != null);
    assert(strip, "no in-page message");
    await p.close();
    return `${s.message} | retry ${s.retry.length} address, blocked ${s.blocked.join(",")}`;
  });

  await check("cancel: an in-flight read leaves no transfer behind", async () => {
    gate.slowDelay = 3000;
    const r = bg(async (u) => {
      const sent = __test.handle({ type: "picked", candidates: [u] }, { id: chrome.runtime.id, tab: { id: -1, url: u }, frameId: 1 });
      await new Promise((ok) => setTimeout(ok, 300));
      await __test.cancel();
      return sent;
    }, FIX + "/img/slow.png");
    const out = await r;
    gate.slowDelay = 0;
    assert(out.cancelled, JSON.stringify(out));
    assert(!(await pending()), "slot not empty after cancel");
    const s = await status();
    assert(s.state === "idle", `state ${s.state}`);
    return "cancelled, slot empty, status idle";
  });

  await check("pick mode: Escape cancels and restores the page", async () => {
    const p = await context.newPage();
    await p.goto(FIX + "/overlay.html");
    const tab = await tabOf(FIX + "/overlay.html");
    await bg((t) => __test.startPick(t), tab);
    await p.keyboard.press("Escape");
    const box = await p.locator("#target").boundingBox();
    await p.mouse.click(box.x + 20, box.y + 20);
    assert((await p.title()) === "overlay-clicked", "page click still swallowed after Escape");
    await p.close();
    return "listeners removed";
  });

  // --------------------------------------------------- pending while loading
  await check("pending transfer survives while the generator loads", async () => {
    for (const g of generatorTabs()) await g.close();
    gate.wasmDelay = 5000;
    const p = await context.newPage();
    await p.goto(FIX + "/plain.html");
    await p.waitForFunction(() => document.getElementById("target").complete);
    const tab = await tabOf(FIX + "/plain.html");
    const opened = context.waitForEvent("page", { predicate: (pg) => pg.url().startsWith(GEN) || pg.url() === "about:blank" });
    const r = await bg(([info, t]) => __test.fromContextMenu(info, t), [{ srcUrl: FIX + "/img/photo-400.png", frameId: 0 }, tab]);
    assert(r.ok && r.opened, `send: ${JSON.stringify(r)}`);
    await opened;
    await sleep(1500);
    const mid = await status();
    assert(await pending(), "slot empty while the app was still loading");
    assert(mid.state === "pending", `state ${mid.state} during load`);
    const { s } = await delivered("pending");
    gate.wasmDelay = 0;
    await p.close();
    return `held through 5 s wasm delay (stage "${mid.stage}"), then ${s.name} sent`;
  });

  const gen2 = generatorTabs()[0];
  await watchAcks(gen2);

  // --------------------------------------------------- refusals
  await check("refused: page-sourced junk addresses", async () => {
    const tab = await tabOf(GEN);
    const r = await bg(
      ([t, fix]) =>
        __test.handle(
          {
            type: "picked",
            name: "x",
            candidates: ["file:///etc/passwd", "javascript:alert(1)", "chrome://settings", "http://u:p@example.com/a.png", "http://localhost:1/private.png", "data:text/html,<b>x</b>", 42],
          },
          { id: chrome.runtime.id, tab: { ...t, url: fix + "/plain.html" }, frameId: 0, url: fix + "/plain.html" },
        ),
      [tab, FIX],
    );
    assert(!r.ok && /no readable image address/.test(r.error), JSON.stringify(r));
    return r.error;
  });

  await check("refused: a web page posing as an image", async () => {
    const r = await bg((u) => __test.handle({ type: "picked", candidates: [u] }, { id: chrome.runtime.id, tab: { id: -1, url: u }, frameId: 1 }), FIX + "/not-image.html");
    assert(!r.ok && /web page, not an image/.test(r.error), JSON.stringify(r));
    return r.error;
  });

  await check("refused: over the 25 MB limit, from the declared length", async () => {
    const r = await bg((u) => __test.handle({ type: "picked", candidates: [u] }, { id: chrome.runtime.id, tab: { id: -1, url: u }, frameId: 1 }), FIX + "/img/huge.png");
    assert(!r.ok && /26 MB.*25 MB/.test(r.error), JSON.stringify(r));
    return r.error;
  });

  await check("refused: background messages from the wrong sender", async () => {
    const out = await bg(async (fix) => {
      const id = chrome.runtime.id;
      const fakeTab = { id: 1, url: fix + "/evil.html" };
      return {
        takeFromSite: await __test.handle({ type: "take" }, { id, tab: fakeTab, frameId: 0, url: fix + "/evil.html" }),
        takeFromOtherExt: await __test.handle({ type: "take" }, { id: "abcdefghijklmnop", tab: fakeTab, frameId: 0, url: CONFIG.generator }),
        takeFromSubframe: await __test.handle({ type: "take" }, { id, tab: fakeTab, frameId: 3, url: CONFIG.generator }),
        resultFromSite: await __test.handle({ type: "result", id: "x", ok: true }, { id, tab: fakeTab, frameId: 0, url: fix + "/" }),
        retryFromPage: await __test.handle({ type: "retry" }, { id, tab: fakeTab, frameId: 0, url: fix + "/" }),
        statusFromPage: await __test.handle({ type: "status" }, { id, tab: fakeTab, frameId: 0, url: fix + "/" }),
        unknown: await __test.handle({ type: "eval", code: "1" }, { id }),
      };
    }, FIX);
    for (const [k, v] of Object.entries(out)) assert(v === null, `${k} answered ${JSON.stringify(v)}`);
    return Object.keys(out).join(", ");
  });

  await check("refused: generator ignores a cross-origin frame", async () => {
    const before = await appState(gen2);
    await gen2.evaluate((src) => {
      const f = document.createElement("iframe");
      f.src = src;
      f.style.display = "none";
      document.body.append(f);
    }, FIX + "/evil.html");
    await sleep(1200);
    const acks = await gen2.evaluate(() => window.__acks);
    assert(!acks.some((a) => a.id === "evil-1"), "the app answered a framed page");
    assert((await appState(gen2)) === before, "app state changed");
    return "no ack, state unchanged";
  });

  await check("refused: malformed same-origin posts get a failed ack or none", async () => {
    const acks = await gen2.evaluate(async () => {
      const post = (m) => window.postMessage({ channel: "send-to-ascii", v: 1, kind: "still", ...m }, location.origin);
      post({ id: "empty-1", name: "a.png", bytes: new ArrayBuffer(0) });
      post({ id: "big-1", name: "a.png", bytes: new ArrayBuffer(26 * 1024 * 1024) });
      post({ id: "junk-1", name: "a.png", bytes: new TextEncoder().encode("<html>nope</html>").buffer });
      post({ id: "../bad id", name: "a.png", bytes: new ArrayBuffer(8) });
      post({ id: "notbuf-1", name: "a.png", bytes: "AAAA" });
      window.postMessage({ channel: "send-to-ascii", v: 2, kind: "still", id: "v2-1", bytes: new ArrayBuffer(8) }, location.origin);
      // Recording the 26 MB post above can hold the page up for seconds.
      for (let i = 0; i < 100 && window.__acks.length < 5; i++) await new Promise((r) => setTimeout(r, 100));
      await new Promise((r) => setTimeout(r, 500));
      return window.__acks;
    });
    const by = Object.fromEntries(acks.map((a) => [a.id, a]));
    assert(by["empty-1"]?.ok === false, "empty");
    assert(by["big-1"]?.ok === false && /26 MB/.test(by["big-1"].error), "oversize");
    assert(by["junk-1"]?.ok === false, "junk bytes");
    assert(by["../bad id"]?.ok === false, "bad id");
    assert(by["notbuf-1"]?.ok === false, "non-buffer bytes");
    assert(!by["v2-1"], "answered an unknown protocol version");
    return acks.map((a) => `${a.id}: ${a.error ?? a.ok}`).join(" | ");
  });

  await check("duplicate delivery is answered from memory, not loaded twice", async () => {
    const out = await gen2.evaluate(async (bytes) => {
      window.__acks = [];
      const buf = new Uint8Array(bytes).buffer;
      for (let i = 0; i < 2; i++) {
        window.postMessage({ channel: "send-to-ascii", v: 1, kind: "still", id: "dup-1", name: "dup.png", bytes: buf.slice(0) }, location.origin);
      }
      await new Promise((r) => setTimeout(r, 1500));
      return window.__acks.filter((a) => a.id === "dup-1");
    }, [...IMAGES["/img/photo-400.png"]]);
    assert(out.length === 2 && out.every((a) => a.ok), JSON.stringify(out));
    return "two ok acks for one id";
  });

  await check("SVG arrives, including one a canvas may not read back", async () => {
    const svg = (inner) => `<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100">${inner}</svg>`;
    const out = await gen2.evaluate(async (files) => {
      const seen = {};
      for (const [id, text] of Object.entries(files)) {
        window.__acks = [];
        window.postMessage({ channel: "send-to-ascii", v: 1, kind: "still", id, name: `${id}.svg`, bytes: new TextEncoder().encode(text).buffer }, location.origin);
        for (let i = 0; i < 50 && !window.__acks.length; i++) await new Promise((r) => setTimeout(r, 100));
        seen[id] = { ok: window.__acks[0]?.ok, shown: document.querySelector("#filename").textContent, save: !document.querySelector("#save").disabled };
      }
      return seen;
    }, {
      plain: svg('<rect width="90" height="90"/>'),
      html: svg('<foreignObject width="90" height="90"><p xmlns="http://www.w3.org/1999/xhtml">hi</p></foreignObject>'),
    });
    assert(out.plain.ok && out.plain.shown === "plain.svg", JSON.stringify(out));
    // Browsers differ on the second one. Either way it is answered and the editor keeps working.
    assert(typeof out.html.ok === "boolean" && out.html.save, JSON.stringify(out));
    assert((out.html.shown === "html.svg") === out.html.ok, JSON.stringify(out));
    return JSON.stringify(out);
  });

  await check("a transfer overtaken by a newer one is still answered", async () => {
    const out = await gen2.evaluate(async (bytes) => {
      window.__acks = [];
      for (const id of ["first", "second"]) {
        window.postMessage({ channel: "send-to-ascii", v: 1, kind: "still", id, name: `${id}.png`, bytes: new Uint8Array(bytes).buffer }, location.origin);
      }
      await new Promise((r) => setTimeout(r, 1500));
      return { acks: window.__acks.map((a) => [a.id, a.ok]), shown: document.querySelector("#filename").textContent };
    }, [...IMAGES["/img/photo-400.png"]]);
    assert(out.acks.length === 2 && out.acks.every((a) => a[1]) && out.shown === "second.png", JSON.stringify(out));
    return "both answered, newest shown";
  });

  // The toolbar popup cannot be opened by automation, so its page is loaded
  // in a tab. There the background rightly refuses it (it is not the popup),
  // so each state is rendered through the page's own render().
  await check("popup: refused outside the toolbar, renders every state", async () => {
    const p = await context.newPage();
    await p.setViewportSize({ width: 320, height: 300 });
    await p.goto(`chrome-extension://${extId}/popup.html`);
    await p.waitForSelector("#pick");
    assert(await p.locator("#status").isHidden(), "a tab got the popup's status");
    const states = {
      pending: { state: "pending", stage: "reading", name: "photo-800.png" },
      waiting: { state: "pending", stage: "waiting", name: "photo-800.png" },
      sent: { state: "sent", name: "photo-800.png", size: 11745 },
      error: { state: "error", name: "a.png", message: "The site answered 403 for that image.", blocked: ["images.example.com"], retry: ["https://images.example.com/a.png"] },
    };
    const seen = [];
    for (const [key, s] of Object.entries(states)) {
      await p.evaluate((s) => render(s), s);
      const t = await p.textContent("#status-title");
      seen.push(`${key}: ${t}`);
      if (SHOTS) await p.screenshot({ path: join(SHOTS, `popup-${key}.png`), fullPage: true });
    }
    await p.close();
    return seen.join(" | ");
  });
} finally {
  await context.close();
  genServer.close();
  fixServer.close();
  rmSync(work, { recursive: true, force: true });
}

failed = results.some((r) => !r.ok);
console.log(`\n${results.filter((r) => r.ok).length}/${results.length} passed`);
process.exit(failed ? 1 : 0);
