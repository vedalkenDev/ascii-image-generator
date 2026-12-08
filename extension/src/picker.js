// Send to ASCII: pick mode and in-page feedback.
//
// Injected only after the person asks (toolbar, shortcut, context menu).
// Pick mode lays a transparent sheet over the page so the site's own
// overlays and custom menus cannot swallow the click, then hit-tests what
// is under the pointer. Every listener is removed when pick mode ends.

(() => {
  if (globalThis.__sendToAscii) return;
  const api = globalThis.browser ?? globalThis.chrome;
  const MAX_INLINE = 25 * 1024 * 1024;

  // ------------------------------------------------------------ candidates

  // Largest-first list from a srcset attribute. Follows the HTML parsing
  // rule (an address runs to the next whitespace) so CDN addresses with
  // commas in them survive.
  function fromSrcset(srcset, base) {
    if (!srcset) return [];
    const parts = [];
    let i = 0;
    while (i < srcset.length) {
      while (i < srcset.length && /[\s,]/.test(srcset[i])) i++;
      let j = i;
      while (j < srcset.length && !/\s/.test(srcset[j])) j++;
      let url = srcset.slice(i, j);
      let descriptor = "";
      if (url.endsWith(",")) {
        url = url.replace(/,+$/, "");
      } else {
        const comma = srcset.indexOf(",", j);
        const end = comma === -1 ? srcset.length : comma;
        descriptor = srcset.slice(j, end).trim();
        j = end;
      }
      i = j + 1;
      if (!url) continue;
      const n = parseFloat(descriptor) || 1;
      const weight = /w$/.test(descriptor) ? n : n * 10000;
      try {
        parts.push({ url: new URL(url, base).href, weight });
      } catch {}
    }
    return parts.sort((a, b) => b.weight - a.weight).map((p) => p.url);
  }

  function cssUrls(value) {
    const out = [];
    for (const m of (value || "").matchAll(/url\(\s*(['"]?)(.*?)\1\s*\)/g)) {
      try {
        out.push(new URL(m[2], document.baseURI).href);
      } catch {}
    }
    return out;
  }

  // Every address that could be this element's image, best first.
  function candidatesFor(el) {
    const base = document.baseURI;
    const out = [];
    const tag = el.localName;
    if (tag === "img") {
      const picture = el.parentElement?.localName === "picture" ? el.parentElement : null;
      if (picture) {
        for (const source of picture.querySelectorAll("source")) {
          if (/avif|heic/i.test(source.type)) continue;
          out.push(...fromSrcset(source.getAttribute("srcset"), base));
        }
      }
      out.push(...fromSrcset(el.getAttribute("srcset"), base));
      if (el.currentSrc) out.push(el.currentSrc);
      if (el.src) out.push(el.src);
      for (const attr of ["data-src", "data-original", "data-full", "data-zoom-src"]) {
        const v = el.getAttribute(attr);
        if (v) {
          try {
            out.push(new URL(v, base).href);
          } catch {}
        }
      }
    } else if (tag === "video" && el.poster) {
      out.push(el.poster);
    } else if (tag === "image" && el.namespaceURI === "http://www.w3.org/2000/svg") {
      const href = el.href?.baseVal || el.getAttribute("href");
      if (href) out.push(new URL(href, base).href);
    } else if (tag === "canvas") {
      try {
        out.push(el.toDataURL("image/png"));
      } catch {
        // Tainted by another origin's pixels: nothing readable.
      }
    }
    if (out.length === 0 && el instanceof Element) {
      out.push(...cssUrls(getComputedStyle(el).backgroundImage));
    }
    return [...new Set(out)];
  }

  function describeEl(el) {
    const r = el.getBoundingClientRect();
    const w = el.naturalWidth || el.videoWidth || el.width?.baseVal?.value || el.width || Math.round(r.width);
    const h = el.naturalHeight || el.videoHeight || el.height?.baseVal?.value || el.height || Math.round(r.height);
    return { el, rect: r, size: [Math.round(w), Math.round(h)] };
  }

  const IGNORE = new Set(["html", "body"]);

  // The image under a point, looking through overlays the site stacked on top.
  function hit(x, y) {
    const stack = document.elementsFromPoint(x, y).filter((el) => el !== host && !IGNORE.has(el.localName));
    for (const el of stack.slice(0, 16)) {
      const list = candidatesFor(el);
      if (list.length && el.getBoundingClientRect().width >= 8) return { ...describeEl(el), list };
    }
    // Images a site made unclickable (pointer-events: none) are not in the
    // stack; look for one whose box holds the point.
    for (const el of document.querySelectorAll("img, picture > img, video[poster], canvas")) {
      const r = el.getBoundingClientRect();
      if (r.width >= 8 && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom) {
        const list = candidatesFor(el);
        if (list.length) return { ...describeEl(el), list };
      }
    }
    return null;
  }

  function readAsDataUrl(blob) {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result);
      reader.onerror = () => reject(reader.error);
      reader.readAsDataURL(blob);
    });
  }

  // blob: addresses only exist inside this page, so read them here.
  async function inline(list, el) {
    const out = [];
    for (const url of list) {
      if (!url.startsWith("blob:")) {
        out.push(url);
        continue;
      }
      try {
        const blob = await (await fetch(url)).blob();
        if (blob.size <= MAX_INLINE && blob.type.startsWith("image/")) {
          out.push(await readAsDataUrl(blob));
          continue;
        }
      } catch {}
      if (el?.localName === "img" && el.complete && el.naturalWidth) {
        try {
          const c = document.createElement("canvas");
          c.width = el.naturalWidth;
          c.height = el.naturalHeight;
          c.getContext("2d").drawImage(el, 0, 0);
          out.push(c.toDataURL("image/png"));
        } catch {}
      }
    }
    return out;
  }

  function nameOf(list, el) {
    const first = list.find((u) => /^https?:/.test(u));
    if (first) {
      try {
        const last = new URL(first).pathname.split("/").filter(Boolean).pop();
        if (last) return decodeURIComponent(last).slice(0, 80);
      } catch {}
    }
    const alt = (el?.getAttribute?.("alt") || "").trim();
    return alt ? `${alt.slice(0, 60)}.png` : "image.png";
  }

  async function payload(found) {
    const list = await inline(found.list, found.el);
    const r = found.rect;
    return {
      type: "picked",
      name: nameOf(found.list, found.el),
      candidates: list,
      rect: { x: r.left, y: r.top, width: r.width, height: r.height },
      viewport: { width: window.innerWidth },
    };
  }

  // ------------------------------------------------------------ interface

  const host = document.createElement("send-to-ascii-ui");
  const root = host.attachShadow({ mode: "closed" });
  root.innerHTML = `
<style>
  :host { all: initial; position: fixed; inset: 0; z-index: 2147483647; pointer-events: none;
    margin: 0; padding: 0; border: 0; background: transparent; width: auto; height: auto; overflow: visible;
    color-scheme: dark; }
  :host([data-picking]) { pointer-events: auto; cursor: crosshair; }
  * { box-sizing: border-box; }
  .ui { --surface: #050508; --raised: #16191d; --text: #f4f3e8; --subtle: #a4ae8c; --accent: #3fb6af;
    --value: #c18d5d; --error: #e0705e; --hairline: rgba(244,243,232,.16); --rule: rgba(244,243,232,.38);
    --ease-out: cubic-bezier(0.23, 1, 0.32, 1);
    font: 12px/1.4 ui-monospace, "SF Mono", Menlo, Consolas, "Liberation Mono", monospace;
    color: var(--text); -webkit-font-smoothing: antialiased; letter-spacing: 0; }

  .frame { position: fixed; left: 0; top: 0; pointer-events: none; opacity: 0;
    outline: 1.5px solid var(--accent); outline-offset: 2px;
    background: color-mix(in srgb, var(--accent) 8%, transparent);
    transition: opacity 120ms var(--ease-out); }
  .frame[data-on] { opacity: 1; }
  .frame i { position: absolute; width: 9px; height: 9px; border: 0 solid var(--text); }
  .frame i:nth-child(1) { left: -6px; top: -6px; border-width: 1.5px 0 0 1.5px; }
  .frame i:nth-child(2) { right: -6px; top: -6px; border-width: 1.5px 1.5px 0 0; }
  .frame i:nth-child(3) { left: -6px; bottom: -6px; border-width: 0 0 1.5px 1.5px; }
  .frame i:nth-child(4) { right: -6px; bottom: -6px; border-width: 0 1.5px 1.5px 0; }
  .tag { position: absolute; left: -3.5px; bottom: calc(100% + 8px); display: flex; gap: 8px;
    padding: 3px 7px; white-space: nowrap; max-width: min(420px, 90vw); overflow: hidden;
    background: var(--surface); border: 1px solid var(--hairline); }
  .tag[data-below] { bottom: auto; top: calc(100% + 8px); }
  .tag b { font-weight: 500; overflow: hidden; text-overflow: ellipsis; }
  .tag span { color: var(--value); font-variant-numeric: tabular-nums; }

  .strip { position: fixed; left: 50%; bottom: 20px; pointer-events: auto; cursor: default;
    display: grid; grid-template-columns: auto 1fr auto; align-items: center; gap: 12px;
    width: max-content; max-width: calc(100vw - 32px); min-height: 40px; padding: 6px 6px 6px 14px;
    background: var(--surface); border: 1px solid var(--rule);
    box-shadow: 0 12px 32px -8px rgba(0,0,0,.6), 0 2px 6px rgba(0,0,0,.4);
    transform: translate(-50%, 0); opacity: 1;
    transition: transform 220ms var(--ease-out), opacity 220ms var(--ease-out); }
  .strip[data-hidden] { transform: translate(-50%, 10px); opacity: 0; pointer-events: none;
    transition-duration: 160ms; }
  .mark { width: 8px; height: 8px; background: var(--value); }
  .strip[data-tone="sent"] .mark { background: var(--accent); }
  .strip[data-tone="error"] .mark { background: var(--error); }
  .strip[data-tone="pending"] .mark { animation: blink 640ms steps(2, jump-none) infinite; }
  @keyframes blink { from { opacity: 1; } to { opacity: .25; } }
  .text { display: flex; flex-wrap: wrap; column-gap: 8px; min-width: 0; }
  .text b { font-weight: 500; }
  .text span { color: var(--subtle); }
  .strip[data-tone="error"] .text span { color: #f0b2a6; }
  .actions { display: flex; gap: 6px; align-items: center; }
  kbd { font: inherit; color: var(--subtle); padding: 1px 5px; border: 1px solid var(--hairline); }
  button { font: inherit; color: var(--text); background: var(--raised); border: 1px solid var(--rule);
    min-height: 28px; padding: 0 10px; cursor: pointer; border-radius: 0;
    transition: transform 160ms var(--ease-out), background-color 120ms ease, border-color 120ms ease; }
  button:active { transform: scale(0.97); }
  button:focus-visible { outline: 1.5px solid var(--accent); outline-offset: 2px; }
  @media (hover: hover) and (pointer: fine) {
    button:hover { background: #22272c; border-color: rgba(244,243,232,.6); }
  }
  @media (prefers-reduced-motion: reduce) {
    .strip, .strip[data-hidden] { transform: translate(-50%, 0); transition-property: opacity; }
    .strip[data-tone="pending"] .mark { animation: none; opacity: .6; }
    button:active { transform: none; }
  }
  @media (max-width: 520px) { kbd { display: none; } .strip { bottom: 12px; } }
</style>
<div class="ui">
  <div class="frame" aria-hidden="true"><i></i><i></i><i></i><i></i><div class="tag"><b></b><span></span></div></div>
  <div class="strip" data-hidden role="status" aria-live="polite">
    <div class="mark" aria-hidden="true"></div>
    <div class="text"><b></b><span></span></div>
    <div class="actions"><kbd>Esc</kbd><button type="button">Cancel</button></div>
  </div>
</div>`;
  const frame = root.querySelector(".frame");
  const tag = root.querySelector(".tag");
  const strip = root.querySelector(".strip");
  const title = root.querySelector(".text b");
  const detail = root.querySelector(".text span");
  const kbd = root.querySelector("kbd");
  const button = root.querySelector("button");

  function mount() {
    if (!host.isConnected) document.documentElement.append(host);
    // The top layer sits above any z-index the site uses, dialogs included.
    if (host.showPopover && !host.matches(":popover-open")) {
      host.popover = "manual";
      try {
        host.showPopover();
      } catch {}
    }
  }

  let hideTimer = 0;
  function say(tone, head, body = "", { action = "Cancel", key = true, hideAfter = 0 } = {}) {
    mount();
    clearTimeout(hideTimer);
    strip.dataset.tone = tone;
    strip.setAttribute("role", tone === "error" ? "alert" : "status");
    title.textContent = head;
    detail.textContent = body;
    button.textContent = action;
    kbd.hidden = !key;
    // Let the first frame paint hidden so the entrance runs from there.
    requestAnimationFrame(() => strip.removeAttribute("data-hidden"));
    if (hideAfter) hideTimer = setTimeout(dismiss, hideAfter);
  }

  function dismiss() {
    clearTimeout(hideTimer);
    strip.setAttribute("data-hidden", "");
    frame.removeAttribute("data-on");
    hideTimer = setTimeout(() => {
      if (!picking) {
        host.hidePopover?.call(host);
        host.remove();
      }
    }, 200);
  }

  // ------------------------------------------------------------ pick mode

  let picking = false;
  let hovered = null;
  let frameQueued = false;
  let lastPoint = null;

  function paint() {
    frameQueued = false;
    if (!picking || !lastPoint) return;
    hovered = hit(lastPoint.x, lastPoint.y);
    if (!hovered) {
      frame.removeAttribute("data-on");
      return;
    }
    const r = hovered.rect;
    frame.style.transform = `translate(${r.left}px, ${r.top}px)`;
    frame.style.width = `${r.width}px`;
    frame.style.height = `${r.height}px`;
    tag.querySelector("b").textContent = nameOf(hovered.list, hovered.el);
    tag.querySelector("span").textContent = `${hovered.size[0]} × ${hovered.size[1]}`;
    tag.toggleAttribute("data-below", r.top < 36);
    frame.setAttribute("data-on", "");
  }

  const onStrip = (e) => e.composedPath().includes(strip);

  function onMove(e) {
    if (onStrip(e)) {
      frame.removeAttribute("data-on");
      hovered = null;
      return;
    }
    lastPoint = { x: e.clientX, y: e.clientY };
    if (!frameQueued) {
      frameQueued = true;
      requestAnimationFrame(paint);
    }
  }

  function swallow(e) {
    if (onStrip(e)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
  }

  function onDown(e) {
    if (onStrip(e)) return;
    swallow(e);
    if (e.button !== 0 && e.button !== 2) return;
    lastPoint = { x: e.clientX, y: e.clientY };
    choose(hit(e.clientX, e.clientY), { tail: true });
  }

  function onKey(e) {
    if (e.key === "Escape") {
      swallow(e);
      cancel();
    } else if (e.key === "Enter" && hovered && !e.composedPath().includes(button)) {
      swallow(e);
      choose(hovered);
    }
  }

  const BLOCKED = ["pointerup", "mousedown", "mouseup", "click", "dblclick", "auxclick", "contextmenu"];

  function listen(on) {
    const method = on ? "addEventListener" : "removeEventListener";
    const opts = { capture: true };
    window[method]("pointermove", onMove, opts);
    window[method]("pointerdown", onDown, opts);
    window[method]("keydown", onKey, opts);
    for (const type of BLOCKED) window[method](type, swallow, opts);
    window[method]("scroll", onScroll, { capture: true, passive: true });
    window[method]("blur", cancelQuietly);
  }

  function onScroll() {
    if (!frameQueued && lastPoint) {
      frameQueued = true;
      requestAnimationFrame(paint);
    }
  }

  // The press that picks is only the start of a gesture: its mouseup,
  // click and (on Windows and Linux) contextmenu still follow. Keep eating
  // those until the button is released, so a site menu or link never sees
  // the end of the pick.
  let tailTimer = 0;
  function holdTail() {
    const opts = { capture: true };
    const release = () => {
      clearTimeout(tailTimer);
      for (const type of BLOCKED) window.removeEventListener(type, swallow, opts);
      window.removeEventListener("pointerup", onUp, opts);
      window.removeEventListener("pointerdown", release, opts);
    };
    const onUp = () => {
      clearTimeout(tailTimer);
      tailTimer = setTimeout(release, 300);
    };
    for (const type of BLOCKED) window.addEventListener(type, swallow, opts);
    window.addEventListener("pointerup", onUp, opts);
    // A new press is a new gesture, and belongs to the page again.
    window.addEventListener("pointerdown", release, { capture: true, once: true });
    tailTimer = setTimeout(release, 3000);
  }

  function stopPicking({ tail = false } = {}) {
    if (!picking) return;
    picking = false;
    listen(false);
    if (tail) holdTail();
    host.removeAttribute("data-picking");
    frame.removeAttribute("data-on");
    hovered = null;
  }

  function start() {
    if (picking) return;
    picking = true;
    lastPoint = null;
    mount();
    host.setAttribute("data-picking", "");
    listen(true);
    say("pick", "Pick an image", "Click it to send it to ASCII.");
  }

  function cancel() {
    stopPicking();
    dismiss();
  }

  // Leaving the tab ends pick mode without fuss.
  function cancelQuietly() {
    if (picking) cancel();
  }

  async function choose(found, { tail = false } = {}) {
    if (!found) {
      say("pick", "No image there", "Point at a photo, illustration or poster frame.");
      return;
    }
    stopPicking({ tail });
    const label = nameOf(found.list, found.el);
    say("pending", `Reading ${label}`, "", { key: false });
    let result;
    try {
      result = await api.runtime.sendMessage(await payload(found));
    } catch {
      result = { ok: false, error: "The extension stopped responding. Try again." };
    }
    if (result?.ok) {
      const body = result.capture
        ? "The original was locked, so this is a screen capture."
        : result.opened
          ? "Opening the generator."
          : "Switching to the generator.";
      say("sent", `Sent ${result.name}`, body, { action: "Close", key: false, hideAfter: result.capture ? 5000 : 1800 });
    } else if (!result?.cancelled) {
      toast(result?.error ?? "Could not send that image.", "error");
    } else {
      dismiss();
    }
  }

  function toast(text, tone = "error") {
    say(tone, tone === "error" ? "Not sent" : text, tone === "error" ? text : "", { action: "Close", key: true });
  }

  button.addEventListener("click", () => {
    if (strip.dataset.tone === "pending") api.runtime.sendMessage({ type: "cancel" }).catch(() => {});
    cancel();
  });
  // Escape closes a result message too, once pick mode has ended.
  window.addEventListener("keydown", (e) => {
    if (!picking && e.key === "Escape" && host.isConnected && !strip.hasAttribute("data-hidden")) dismiss();
  });

  // ------------------------------------------------------------ context menu

  // The context menu reports only an address; find that image for its
  // srcset and box.
  async function describe(src) {
    const el = [...document.querySelectorAll("img")].find((i) => i.currentSrc === src || i.src === src);
    if (!el) return { candidates: [src], name: nameOf([src], null) };
    const found = { ...describeEl(el), list: [...new Set([...candidatesFor(el), src])] };
    const p = await payload(found);
    say("pending", `Reading ${p.name}`, "", { key: false, hideAfter: 4000 });
    return p;
  }

  globalThis.__sendToAscii = { start, cancel, toast, describe };
})();
