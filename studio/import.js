// Brings in a picture dropped or pasted from another site.
// Local files with nothing else attached stay with the app's own handlers.
// Bytes always go through the page inbox, the decoder the extension also uses.
// Several pictures at once, or a whole collection, go to the Inbox instead.
import { entries, isBatch } from "./intake.js";
import { Explained, MAX_BYTES, firstPicture } from "./resolve.js";
import { pickerLink } from "./picker.js";
import { plan, readTransfer } from "./sources.js";

const IMPORT_MS = 60_000, DECODE_MS = 60_000;

const box = document.getElementById("ca-import");
const text = box.querySelector("[role=status]");
const retry = box.querySelector("[data-capture]");
const close = box.querySelector(".ca-toast-close");
const openButton = document.getElementById("ca-open");

export const canCapture = Boolean(navigator.mediaDevices?.getDisplayMedia);

// --- status ---

export function notice(message, {busy = false, capture = false} = {}) {
  box.dataset.tone = busy ? "busy" : "error";
  retry.hidden = !capture || !canCapture;
  close.textContent = busy ? "Cancel" : "Dismiss";
  box.hidden = false;
  text.textContent = message;
}

export function clearNotice() {
  const inside = box.contains(document.activeElement);
  box.hidden = true;
  text.textContent = "";
  if (inside) openButton.focus();
}

// --- handing bytes to the app ---

function ready(signal) {
  const root = document.documentElement;
  if (root.dataset.sendToAscii === "1") return Promise.resolve();
  return new Promise((resolve, reject) => {
    const watch = new MutationObserver(() => {
      if (root.dataset.sendToAscii === "1") { watch.disconnect(); resolve(); }
    });
    watch.observe(root, {attributeFilter:["data-send-to-ascii"]});
    signal.addEventListener("abort", () => { watch.disconnect(); reject(signal.reason); }, {once:true});
  });
}

let sent = 0;

// Resolves once the app has decoded and opened the picture. Rejects with the
// decoder's own message when it could not.
export async function deliver(blob, name, {signal = new AbortController().signal} = {}) {
  signal.throwIfAborted();
  await ready(AbortSignal.any([signal, AbortSignal.timeout(DECODE_MS)]));
  const bytes = await blob.arrayBuffer();
  signal.throwIfAborted();
  const id = `page-${Date.now().toString(36)}-${++sent}`;
  const settled = new AbortController();
  try {
    await new Promise((resolve, reject) => {
      window.addEventListener("message", event => {
        const data = event.data;
        if (event.source !== window || data?.channel !== "cosmic-archive" || data.kind !== "ack" || data.id !== id) return;
        if (data.ok) resolve();
        else reject(new Explained(data.error || "That picture could not be read."));
      }, {signal:settled.signal});
      signal.addEventListener("abort", () => reject(signal.reason), {signal:settled.signal});
      const timer = setTimeout(() => reject(new Explained("The editor did not answer. Reload the page and try again.")), DECODE_MS);
      settled.signal.addEventListener("abort", () => clearTimeout(timer));
      window.postMessage({channel:"send-to-ascii", v:1, kind:"still", id, name, bytes, quiet:true}, location.origin, [bytes]);
    });
  } finally {
    settled.abort();
  }
}

// --- one import at a time ---

let active = null;

export function cancelImport() {
  active?.abort();
  active = null;
  clearNotice();
}

async function run(steps) {
  cancelImport();
  const own = active = new AbortController();
  const signal = AbortSignal.any([own.signal, AbortSignal.timeout(IMPORT_MS)]);
  notice("Getting the picture…", {busy:true});
  try {
    await firstPicture(steps, (blob, name) => deliver(blob, name, {signal}), {
      signal, looking:site => notice(`Looking up the picture on ${site}…`, {busy:true}),
    });
    if (active === own) cancelImport();
  } catch (error) {
    // A newer import, a local file or Cancel owns the status now.
    if (active !== own) return;
    active = null;
    const next = canCapture
      ? "Choose Capture to take it from the screen."
      : "Save the picture or take a screenshot, then choose Open image.";
    notice(`${error.message} ${next}`, {capture:true});
  }
}

// Hands the Inbox anything that is more than one picture, and everything that
// lands while it is open. Returns false when the rest is the editor's to take.
function toInbox(event, transfer) {
  const open = Boolean(document.getElementById("inbox")?.open);
  const save = event.type === "drop" && event.target.closest?.("#ca-inbox, #ca-drop-save");
  if (!open && !save && !isBatch(transfer)) return false;
  const found = entries(transfer);
  if (!open && !save && !found.entries.length && !found.collections.length) return false;
  event.preventDefault();
  event.stopImmediatePropagation();
  window.dispatchEvent(new Event("ca-import"));
  window.dispatchEvent(new CustomEvent("ca-inbox", {detail:found}));
  return true;
}

function take(event, data) {
  const transfer = readTransfer(data);
  if (toInbox(event, transfer)) return;
  const steps = plan(transfer);
  // Tells an open capture to stop sharing and get out of the way.
  if (steps.length) window.dispatchEvent(new Event("ca-import"));
  const local = transfer.file && (steps.length === 1 || transfer.file.size > MAX_BYTES);
  if (local || !steps.length) {
    if (transfer.file) cancelImport();
    return;
  }
  event.preventDefault();
  event.stopImmediatePropagation();
  run(steps);
}

const typing = target => target instanceof Element && target.closest("#ca-app, dialog")
  && target.closest("input:not([type=range],[type=checkbox],[type=radio]), textarea, [contenteditable]");

// Capture phase, and registered before the app loads, so a web address never
// reaches the app's handlers.
window.addEventListener("drop", event => take(event, event.dataTransfer), true);
window.addEventListener("paste", event => {
  if (!typing(event.target)) take(event, event.clipboardData);
}, true);

// Anything else that opens a picture wins over an import still running.
// Handle a multi-selection before the editor reads the first file.
document.getElementById("still-input").addEventListener("change", event => {
  cancelImport();
  if (event.target.files.length > 1) toInbox(event, readTransfer(event.target));
}, true);
window.addEventListener("message", event => {
  if (event.source !== window || event.data?.channel !== "send-to-ascii") return;
  if (!String(event.data.id).startsWith("page-")) cancelImport();
});
close.addEventListener("click", cancelImport);

// --- a picture chosen with the bookmark from picker.js ---

const mac = /Mac|iPhone|iPad/.test(navigator.platform);
const picker = document.getElementById("ca-picker");
const pickerNote = document.querySelector("#ca-open-menu [role=status]");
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
document.getElementById("ca-picker-copy").addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText(picker.href);
    pickerNote.textContent = "Copied. Add a bookmark named Pick for ASCII and paste the code as its address.";
  } catch {
    pickerNote.textContent = "The browser did not allow copying. Right-click Pick for ASCII and copy the link.";
  }
});

let picked = false;

// Opens the first pick since the page loaded. Returns false for every later
// one, and while something else has the editor: those belong in the Library.
export function openPick(url) {
  const first = !picked;
  picked = true;
  if (!first || active || document.querySelector("dialog[open]")) return false;
  run(plan({file:null, pictures:[[url]], links:[]}));
  return true;
}
