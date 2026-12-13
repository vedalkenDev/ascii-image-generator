// The "Pick for ASCII" bookmark. It runs on Pinterest or Cosmos when the person
// clicks it there and sends the addresses of pictures they click to the editor.
import { SITES, sitePicture } from "./sources.js";

// Goes into the bookmark as source text, so it can use nothing from this module
// beyond its arguments. Those sites refuse inline styles and markup strings,
// which is why every style here is set through the DOM.
function pick({editor, sites, sitePicture}) {
  const running = Symbol.for("pick-for-ascii");
  window[running]?.();

  const SMALL = 64; // Avatars and icons inside the controls are smaller.
  const stopped = new AbortController();
  const sheet = new CSSStyleSheet();
  let point = null, queued = 0, session, timer;

  function element(parent, styles) {
    const node = document.createElement("div");
    const all = {all:"initial", display:"block", "box-sizing":"border-box", position:"fixed", "pointer-events":"none", ...styles};
    for (const [name, value] of Object.entries(all)) node.style.setProperty(name, value, "important");
    parent.append(node);
    return node;
  }
  const host = element(document.documentElement, {inset:"0", "z-index":"2147483647"});
  const frame = element(host, {outline:"3px solid #3fb6af", "outline-offset":"-3px", background:"rgb(63 182 175 / .16)", "box-shadow":"0 0 0 2px #050508"});
  const note = element(host, {
    left:"50%", bottom:"24px", transform:"translateX(-50%)", width:"max-content", "max-width":"calc(100vw - 32px)", padding:"12px 16px",
    font:"500 14px/1.4 system-ui, sans-serif", color:"#f4f3e8", background:"#050508", border:"1px solid #3fb6af",
  });
  frame.style.setProperty("display", "none", "important");
  note.setAttribute("role", "status");

  function stop() {
    disconnect();
    stopped.abort();
    cancelAnimationFrame(queued);
    document.adoptedStyleSheets = document.adoptedStyleSheets.filter(other => other !== sheet);
    host.remove();
    delete window[running];
  }
  window[running] = stop;

  // The top layer sits above anything the site stacks, its dialogs included.
  host.popover = "manual";
  host.showPopover?.();

  if (location.protocol !== "https:" || location.port || !sites.some(site => site.test(location.hostname))) {
    frame.remove();
    note.textContent = "Pick for ASCII works on Pinterest and Cosmos. Open a picture there and click the bookmark again.";
    setTimeout(() => { if (window[running] === stop) stop(); }, 5000);
    return;
  }

  // --- finding the picture ---

  function address(node) {
    const own = node.localName === "img" ? [node.currentSrc, node.src] : node.localName === "video" ? [node.poster] : [];
    const painted = [...getComputedStyle(node).backgroundImage.matchAll(/url\("([^"]+)"\)/g)].map(match => match[1]);
    return [...own, ...painted].map(sitePicture).find(Boolean) ?? "";
  }

  function onScreen(node) {
    const {left, top, right, bottom} = node.getBoundingClientRect();
    return {left:Math.max(left, 0), top:Math.max(top, 0), right:Math.min(right, innerWidth), bottom:Math.min(bottom, innerHeight)};
  }
  const within = (inner, outer) => inner.left >= outer.left && inner.top >= outer.top && inner.right <= outer.right && inner.bottom <= outer.bottom;

  function faded(node) {
    for (let at = node; at; at = at.parentElement) if (Number(getComputedStyle(at).opacity) < 1) return true;
    return false;
  }
  const solid = node => !/transparent|rgba|\//.test(getComputedStyle(node).backgroundColor) && !faded(node);

  function area(node) {
    const {width, height} = node.getBoundingClientRect();
    return width * height;
  }

  // The id of a page that shows one picture.
  const single = raw => raw && URL.canParse(raw) ? new URL(raw).pathname.match(/^\/(?:pin|e)\/(?:[^/]*--)?(\d+)/)?.[1] : undefined;

  // What the page names as its picture. Moving around these sites can leave the
  // tags of the page that loaded first, so they count only while they match.
  function named() {
    const id = single(location.href);
    const described = [performance.getEntriesByType("navigation")[0]?.name, document.querySelector("link[rel=canonical]")?.href];
    if (!id || !described.some(raw => single(raw) === id)) return "";
    return sitePicture(document.querySelector('meta[property="og:image"]')?.content ?? "");
  }

  // Looks through whatever the site has stacked over the picture.
  function find({x, y}) {
    const stack = document.elementsFromPoint(x, y), covers = [], found = [];
    let drawn = null; // A canvas, or a picture held in the page's memory.
    for (const node of stack) {
      const box = onScreen(node);
      if (covers.some(cover => within(box, cover))) continue;
      const url = address(node), {width, height} = node.getBoundingClientRect();
      const large = Math.min(width, height) >= SMALL;
      if (url) found.push({node, url, large, shown:!node.checkVisibility || node.checkVisibility({opacityProperty:true})});
      else if (large && /^(?:canvas|img|video)$/.test(node.localName)) drawn ??= node;
      if (solid(node)) covers.push(box);
    }
    const best = found.find(item => item.large && item.shown);
    if (drawn && (!best || stack.indexOf(drawn) < stack.indexOf(best.node))) {
      const size = area(drawn);
      const live = found.find(item => area(item.node) > size / 2);
      if (live) return live;
      // A small drawing on the page is a related picture, not the named one.
      const main = [...document.querySelectorAll("canvas, img, video")].every(node => area(node) <= size);
      const url = main && named();
      if (url) return {node:drawn, url};
    }
    if (best ?? found[0]) return best ?? found.find(item => item.shown) ?? found[0];
    // Pictures the hit test cannot reach. Those it did reach are covered.
    for (const node of document.images) {
      const {left, top, right, bottom} = node.getBoundingClientRect();
      if (x < left || x > right || y < top || y > bottom || stack.includes(node)) continue;
      const url = address(node);
      if (url && Math.min(right - left, bottom - top) >= SMALL && !faded(node)) return {node, url};
    }
    return null;
  }

  // --- one connection for all the clicks until Escape ---

  const pending = new Set(), sent = new Set();
  const status = message => { note.textContent = message + " · Esc to stop"; };
  const origin = new URL(editor).origin;
  let singleUse = !window.MessageChannel || !window.SharedWorker || !crypto.randomUUID;

  function disconnect() {
    clearTimeout(timer);
    session?.offer?.close();
    session?.port.postMessage("stop");
    session?.port.close();
    session = null;
  }

  function lost() {
    if (session.tab) singleUse = true;
    sent.clear();
    disconnect();
    status(pending.size ? "Delivery unconfirmed. Check ASCII, then click again" : "Disconnected. Click a picture to reconnect");
    pending.clear();
  }

  function sendNext() {
    clearTimeout(timer);
    if (!pending.size) return status("Sent to ASCII. Pick another picture");
    status("Sending to ASCII…");
    session.port.postMessage(pending.values().next().value);
    timer = setTimeout(lost, 10000);
  }

  function choose(url) {
    if (singleUse) {
      stop();
      window.open(`${editor}#ascii-pick=${encodeURIComponent(url)}`, "_blank", "noopener,noreferrer");
      return;
    }
    if (sent.has(url)) return status("Already sent. Pick another picture");
    if (pending.has(url)) return;
    pending.add(url);
    if (session) {
      if (session.tab) status(`Connecting to ASCII… ${pending.size} queued`);
      else if (pending.size === 1) sendNext();
      return;
    }
    const id = crypto.randomUUID();
    const tab = window.open(`${editor}#ascii-pick=pair:${id}:${location.origin}`, "_blank");
    if (!tab) {
      pending.clear();
      return status("Allow pop-ups and click again");
    }
    const {port1:port, port2} = new MessageChannel();
    session = {id, tab, port, offer:port2};
    status("Connecting to ASCII…");
    timer = setTimeout(lost, 12000);
    port.onmessage = ({data}) => {
      if (session?.port !== port) return;
      if (data === "closed") return lost();
      if (data !== pending.values().next().value) return;
      session.tab = null;
      pending.delete(data);
      sent.add(data);
      sendNext();
    };
    port.onclose = port.onmessageerror = () => { if (session?.port === port) lost(); };
  }

  // --- pointing and clicking ---

  function draw() {
    queued = 0;
    const found = point && find(point);
    frame.style.setProperty("display", found ? "block" : "none", "important");
    if (!found) return;
    const {left, top, width, height} = found.node.getBoundingClientRect();
    for (const [name, value] of Object.entries({left, top, width, height})) frame.style.setProperty(name, `${value}px`, "important");
  }
  const redraw = () => { queued ||= requestAnimationFrame(draw); };
  const listen = (types, handler) => {
    for (const type of types) window.addEventListener(type, handler, {capture:true, signal:stopped.signal});
  };

  listen(["message"], event => {
    if (!session?.tab || event.source !== session.tab || event.origin !== origin || event.data?.id !== session.id) return;
    if (event.data.kind === "ascii-single" && !session.offer) {
      singleUse = true;
      disconnect();
      status(pending.size > 1 ? "Only the first picture was sent. Click again for one pick" : "Sent to ASCII. Next click picks once");
      pending.clear();
    } else if (event.data.kind === "ascii-ready" && session.offer) {
      const url = pending.values().next().value;
      session.tab.postMessage({kind:"ascii-pair", id:session.id, url}, origin, [session.offer]);
      session.offer = null;
    }
  });

  listen(["pointermove"], event => {
    point = {x:event.clientX, y:event.clientY};
    redraw();
  });
  listen(["scroll", "resize"], redraw);
  listen(["pagehide"], stop);
  listen(["keydown"], event => {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopImmediatePropagation();
    stop();
  });

  // Block page controls while picking, but leave scrolling alone.
  listen(["touchstart", "touchend"], event => event.stopImmediatePropagation());
  listen(["pointerdown", "pointerup", "mousedown", "mouseup", "click", "dblclick", "auxclick", "contextmenu", "dragstart"], event => {
    if (!event.isTrusted) return; // The page's own scripts are not the person.
    event.preventDefault();
    event.stopImmediatePropagation();
    if (event.type !== "click" || event.button !== 0 || !event.detail) return; // No detail means a key, not a pointer.
    const found = find({x:event.clientX, y:event.clientY});
    if (!found) {
      note.textContent = "No picture found there. Try another spot, or open the picture on its own page first. Esc cancels.";
      return;
    }
    choose(found.url);
  });

  // Sites turn hit testing off on pictures to stop drags. Clicks are held back
  // above, so it can be on everywhere while picking. The outline overrides this.
  sheet.replaceSync("* { pointer-events:auto !important; cursor:crosshair !important; }");
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
  status(singleUse ? "Click one picture to open it in ASCII" : "Click pictures to send to ASCII");
  window.focus(); // The bookmarks bar may hold it, and Esc would go there.
}

// The bookmark's address. `editor` is the page it opens, without a fragment.
export function pickerLink(editor) {
  const code = `(${pick})({editor:${JSON.stringify(editor)},sites:[${SITES.join()}],sitePicture:${sitePicture}})`;
  return `javascript:${encodeURIComponent(code)}`;
}
