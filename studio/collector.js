// The Capture menu, and the floating collector it opens: a small window that
// takes pictures and links into the Library while another site is in front.
// Sharing the screen is the menu's other choice, and capture.js owns that.
import { notice } from "./import.js";
import { entries } from "./intake.js";
import { pickerLink } from "./picker.js";
import { readTransfer } from "./sources.js";

const SIZE = {width:340, height:300};
const floats = Boolean(window.documentPictureInPicture?.requestWindow);
const mac = /Mac|iPhone|iPad/.test(navigator.platform);
const paste = mac ? "⌘V" : "Ctrl+V";

const toolbar = document.getElementById("ca-capture");
const menu = document.createElement("div");
menu.id = "ca-capture-menu";
menu.className = "ca-drawer";
menu.popover = "auto";
menu.setAttribute("role", "group");
menu.setAttribute("aria-label", "Capture");
menu.innerHTML = `
  <section aria-labelledby="ca-picker-title">
    <a id="ca-picker" draggable="true" aria-describedby="ca-picker-help"><span id="ca-picker-title">Pick for ASCII</span></a>
    <small id="ca-picker-help">Drag to your bookmarks bar. On Pinterest or Cosmos, click the bookmark once, then pick pictures until you press Esc.</small>
    <details>
      <summary>Bookmark help &amp; copy code</summary>
      <small>Replace an older bookmark once to keep picking. The first picture opens in the editor. Later picks go to your Library. Can’t drag? Paste the code as the bookmark’s address.</small>
      <button type="button" id="ca-picker-copy">Copy code</button>
    </details>
    <small role="status"></small>
  </section>
  <button type="button" id="ca-collect" popovertarget="ca-capture-menu" popovertargetaction="hide"><strong>Open floating collector</strong><small>Drop or paste images and links into your Library as you browse.</small></button>
  <button type="button" data-capture popovertarget="ca-capture-menu" popovertargetaction="hide"><strong>Share screen to crop</strong><small>Crop a tab, window or screen.</small></button>`;
toolbar.after(menu);

const picker = menu.querySelector("#ca-picker"), pickerNote = menu.querySelector("section [role=status]");
picker.href = pickerLink(location.origin + location.pathname);
picker.addEventListener("click", event => {
  event.preventDefault();
  pickerNote.textContent = `Show your bookmarks bar (${mac ? "⌘⇧B" : "Ctrl+Shift+B"}), then drag the link there.`;
});
// On its way to the bookmarks bar the link is not a picture for the editor.
picker.addEventListener("dragstart", () => {
  const dropped = new AbortController();
  for (const type of ["dragenter", "dragover"]) {
    window.addEventListener(type, event => event.stopImmediatePropagation(), {capture:true, signal:dropped.signal});
  }
  window.addEventListener("dragend", () => dropped.abort(), {capture:true, once:true});
});
menu.querySelector("#ca-picker-copy").addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText(picker.href);
    pickerNote.textContent = "Copied. Add a bookmark named Pick for ASCII and paste the code as its address.";
  } catch {
    pickerNote.textContent = "The browser did not allow copying. Right-click Pick for ASCII and copy the link.";
  }
});

async function openWindow() {
  if (floats) {
    try { return await documentPictureInPicture.requestWindow(SIZE); } catch {} // A plain window may still open.
  }
  const popup = window.open("", "_blank", `popup,width=${SIZE.width},height=${SIZE.height}`);
  if (!popup || popup.closed) return null;
  // Leaves quirks mode, and keeps Firefox from replacing the blank page later.
  popup.document.write("<!doctype html>");
  popup.document.close();
  return popup;
}

function dress({document:page}) {
  page.documentElement.lang = document.documentElement.lang;
  page.title = "Collect to Library";
  // The fonts and stylesheets are addressed relative to the editor.
  const base = page.createElement("base");
  base.href = document.baseURI;
  page.head.append(base, ...[...document.querySelectorAll("style, link[rel=stylesheet]")].map(node => page.importNode(node, true)));
  const root = page.createElement("main");
  root.id = "collector";
  root.innerHTML = `
    <section><strong>Drop images or links here</strong><span>Or click here and press ${paste}. ${floats ? "" : "Keep this window beside the page you are browsing. "}Your current artwork stays open.</span></section>
    <footer><p role="status"></p><button type="button">View Library</button></footer>`;
  page.body.replaceChildren(root);
  return root;
}

// A file belongs to the window it was dropped on, and reading it can stall
// once that window closes. A copy made here outlives it.
const adopt = file => new File([file], file.name, {type:file.type, lastModified:file.lastModified});

// `receive` adds to the Library without opening it. `view` opens it.
export function createCollector({receive, view}) {
  let own = null; // The one open collector: a Window, or null.
  let root = null, opening = false;
  let note = "", reading = "", standing = ""; // Shown in the order reading, note, standing.

  function say(words) {
    note = words;
    draw();
  }

  function draw() {
    if (!root) return;
    const status = root.querySelector("[role=status]"), words = reading || note || standing;
    if (status.textContent !== words) status.textContent = words;
  }

  function close() {
    const open = own;
    own = root = null;
    open?.close();
  }

  // Must run inside the event: the browser empties the transfer afterwards.
  function take(event, data) {
    event.preventDefault();
    const transfer = readTransfer(data);
    const found = entries({...transfer, files:transfer.files.map(adopt)});
    if (found.entries.length || found.collections.length || found.skipped) receive(found);
    else say("That held no picture or link.");
  }

  function listen(opened) {
    const page = opened.document;
    for (const type of ["dragenter", "dragover"]) {
      page.addEventListener(type, event => {
        event.preventDefault();
        event.dataTransfer.dropEffect = "copy";
        root?.setAttribute("data-drag", "");
      });
    }
    page.addEventListener("dragleave", event => { if (!event.relatedTarget) root?.removeAttribute("data-drag"); });
    page.addEventListener("drop", event => {
      root?.removeAttribute("data-drag");
      take(event, event.dataTransfer);
    });
    page.addEventListener("paste", event => take(event, event.clipboardData));
    root.querySelector("button").addEventListener("click", () => {
      view();
      window.focus(); // Some browsers refuse, so the words say where to look.
      say("The Library is open in the Cosmic Archive tab.");
    });
    opened.addEventListener("pagehide", () => { if (own === opened) own = root = null; });
  }

  async function open() {
    if (own && !own.closed) return own.focus();
    if (opening) return;
    opening = true;
    try {
      const opened = await openWindow();
      if (!opened) {
        notice("Your browser blocked the collector. Allow pop-ups for this site and try again, drop pictures on Library, or choose Capture to share your screen.", {capture:true});
        return;
      }
      own = opened;
      root = dress(opened);
      listen(opened);
      say("");
    } finally {
      opening = false;
    }
  }

  menu.querySelector("#ca-collect").addEventListener("click", open);
  window.addEventListener("pagehide", close);

  return {
    say,
    // What the Library is doing. While it reads, that covers the last words.
    update({active, done, total}, words) {
      standing = words;
      reading = !active ? "" : total ? `Reading, ${done} of ${total} done…` : "Looking inside the collection…";
      draw();
    },
  };
}
