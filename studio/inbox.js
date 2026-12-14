// The Library: many pictures at once, read in the background and kept in this
// browser. This file draws it. queue.js owns what is in it.
import { exportSize, sizeButton } from "./export-size.js";
import { exportPictures } from "./batch.js";
import { summary } from "./collections.js";
import { canWatch, createWatch, readPaste } from "./clipboard.js";
import { store } from "./inbox-store.js";
import { cancelImport, deliver, notice, openPick } from "./import.js";
import { direct, entries, listedEntries } from "./intake.js";
import { connectPicks } from "./pick-session.js";
import { prepare } from "./pictures.js";
import { preview } from "./previews.js";
import { connectRecovery, currentPicture, forgetPictures, openPicture, pictureCrops, projects } from "./studio.js";
import { connectRecipes, libraryRecipe } from "./recipes.js";
import { LIMITS, Queue } from "./queue.js";
import { Explained, SITE, firstPicture, readCollection } from "./resolve.js";

const STYLES = ["Colour", "Spectrum", "Terminal", "Amber CRT", "Newsprint", "Hatch", "Scan", "Stipple"];
const CROSS = '<svg viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M3 3l8 8M11 3l-8 8"/></svg>';

const dialog = document.createElement("dialog");
dialog.id = "inbox";
dialog.setAttribute("aria-labelledby", "inbox-title");
dialog.innerHTML = `
  <header><strong id="inbox-title" tabindex="-1" autofocus>Library</strong><span id="inbox-count"></span>
    <button type="button" id="inbox-select" aria-pressed="false" hidden>Export multiple</button>
    <button type="button" id="inbox-close">Back to editor</button></header>
  <nav aria-label="Library">
    <button data-view="pictures" aria-pressed="true">Pictures</button>
    <button data-view="projects" aria-pressed="false">Projects</button>
    <button data-view="looks" aria-pressed="false">Saved looks</button>
  </nav>
  <label id="library-recovery"><input type="checkbox" autocomplete="off"> Remember my last picture and each picture’s edits in this browser</label>
  <p role="status" id="library-status"></p>
  <div id="inbox-add">
    <button type="button" id="inbox-paste">Paste from clipboard</button>
    <button type="button" id="inbox-browse">Choose files</button>
    <input type="file" id="inbox-files" aria-label="Pictures" accept="image/*,.svg,.tif,.tiff" multiple hidden>
    <span id="inbox-hint">Paste images or links anywhere in the Library.</span>
  </div>
  <div id="inbox-run">
    <p id="inbox-message" role="status"></p>
    <button type="button" id="inbox-undo" hidden>Undo</button>
    <span id="inbox-progress" hidden></span>
    <button type="button" id="inbox-cancel" hidden>Cancel</button>
    <button type="button" id="inbox-retry" hidden></button>
    <progress aria-label="Pictures read" hidden></progress>
  </div>
  <div id="inbox-batch" hidden>
    <button type="button" id="inbox-select-all">Select all</button>
    <span id="inbox-selected" role="status"></span>
    <span id="inbox-batch-message" role="status"></span>
    <button type="button" id="inbox-export" disabled>Export PNGs (.zip)</button>
    <button type="button" id="inbox-export-cancel" hidden>Cancel export</button>
  </div>
  <section>
    <div id="inbox-notes" aria-live="polite"></div>
    <ul id="inbox-sheet" role="list" aria-label="Pictures"></ul>
    <label id="inbox-empty" for="inbox-files">
      <i class="library-art" aria-hidden="true">+---------------+
|   <b>o</b>       .   |
|      /\\    /\\ |
|  /\\ /  \\  /  \\|
|_/  V    \\/   _|
+---------------+</i>
      <strong>Drop images here</strong>
      <span>Paste a public Pinterest board or Cosmos cluster link to collect its images. Your current edit stays open.</span>
    </label>
  </section>
  <footer>
    <label id="inbox-style-field" hidden><span>Preview as</span> <select id="inbox-style" autocomplete="off"><option value="">Photo</option><option value="editor">Current look</option>${STYLES.map((name, i) => `<option value="${i}">${name}</option>`).join("")}</select></label>
    <label id="inbox-watch-field" title="Looks at the clipboard when you return to this tab. Adds copied pictures and picture links, and ignores everything else. Off again after a reload." hidden><input type="checkbox" id="inbox-watch" autocomplete="off"> Read clipboard when I return</label>
    <button type="button" id="inbox-clear" hidden>Clear all</button>
  </footer>
  <section id="library-projects" hidden></section>
  <section id="library-looks" hidden>
    <i class="library-art" aria-hidden="true">   .--------.
  /  <b>.:+*#</b>  /|
 /  <b>.:+*#</b>  / /
'--------' / /
 '--------' /
  '--------'</i>
    <p>Save the current style or apply a look to your open picture. Looks don’t include the picture.</p>
  </section>`;
document.body.append(dialog);
const $ = selector => dialog.querySelector(selector);
const toolbar = document.getElementById("ca-inbox"), badge = toolbar.querySelector("b");
const heading = $("#inbox-title"), message = $("#inbox-message"), sheet = $("#inbox-sheet"), styleField = $("#inbox-style");
const plural = (count, one, many = `${one}s`) => `${count} ${count === 1 ? one : many}`;

// --- the queue ---

const queue = new Queue({
  store,
  async load(item, signal) {
    if (!navigator.onLine && !item.steps[0].file) throw new Explained("You are offline. Retry when you are connected.");
    return firstPicture(item.steps, async (blob, name) => ({...await prepare(blob, signal), name}), {signal, wait:true});
  },
  async collect(where, signal) {
    const listing = await readCollection(where, signal);
    return {entries:listedEntries(listing), ...summary(where, listing)};
  },
});

// Unfinished pictures carry on after a reload, in one tab only.
const alone = new Promise(resolve => {
  if (!navigator.locks) return resolve(true);
  navigator.locks.request("cosmic-inbox", {ifAvailable:true}, lock => {
    resolve(Boolean(lock));
    return lock && new Promise(() => {}); // Held until the tab closes.
  }).catch(() => resolve(true));
});
const opened = alone.then(resume => queue.open({resume}));

// --- messages ---

let offerUndo = false;

function say(words, {undo = false} = {}) {
  offerUndo = undo;
  message.textContent = words;
  draw();
}

const placeLooks = connectRecipes(styleField);
connectRecovery($("#library-recovery input"));

let previewRecipe = "";

function showPreviews() {
  const style = styleField.value;
  previewRecipe = "";
  if (dialog.open && dialog.dataset.view === "pictures" && style && window.wasmBindings) {
    try {
      previewRecipe = libraryRecipe(style, !selection);
    } catch {
      say("That style is unavailable. Choose another to preview.");
    }
  }
  $("#inbox-style-field span").textContent = selection && previewRecipe
    ? `Look · ${previewRecipe.split("|")[2]} cols` : "Preview as";
  sheet.toggleAttribute("data-styled", !!previewRecipe);
  for (const [id, card] of cards) previewCard(card, queue.get(id));
  draw();
}

function previewCard(card, item) {
  if (!previewRecipe || item?.state !== "ready" || (selection && (!selection.crops || !selection.ids.has(item.id)))) {
    return preview(card, null);
  }
  if (selection) preview(card, item.blob, previewRecipe, 640, selection.crops.get(item.id));
  else preview(card, item.thumb, previewRecipe, 320);
}

// --- cards ---

const cards = new Map();
const title = item => item.label || item.name.replace(/^(cosmos|pinterest)-(\d+)$/, (_, site, id) =>
  (site === "cosmos" ? "Cosmos" : "Pinterest") + " · " + id.slice(-6));
const host = item => item.source ? new URL(item.source).hostname.replace(/^www\./, "") : "From this device";

function makeCard(item) {
  const card = document.createElement("li");
  card.dataset.id = item.id;
  card.innerHTML = `
    <button type="button" class="inbox-open"><img alt="" decoding="async" hidden><canvas aria-hidden="true"></canvas><span></span><em role="status">Rendering…</em><em role="status">Preview unavailable</em></button>
    <p><strong></strong><small></small></p>
    <button type="button" class="inbox-again" hidden>Retry</button>
    <button type="button" class="inbox-remove">${CROSS}</button>`;
  cards.set(item.id, card);
  return card;
}

const WORDS = {queued:"Waiting", loading:"Reading…", ready:"", cancelled:"Stopped"};

function drawCard(card, item) {
  const name = title(item);
  const state = card.dataset.state;
  const selectable = selection && item.state === "ready";
  const current = item.id === currentPicture();
  const key = `${item.state} ${item.error} ${name} ${selection?.ids.has(item.id)} ${!!batch} ${current}`;
  if (card.dataset.key === key) return;
  card.dataset.key = key;
  card.dataset.state = item.state;
  const open = card.querySelector(".inbox-open"), image = card.querySelector("img"), remove = card.querySelector(".inbox-remove"), again = card.querySelector(".inbox-again");
  const caption = card.querySelector("strong");
  caption.textContent = name;
  caption.title = item.label || item.name;
  const details = card.querySelector("small");
  const domain = host(item);
  const origin = {"i.pinimg.com":"Pinterest", "cdn.cosmos.so":"Cosmos"}[domain] || domain;
  const dimensions = item.width && item.height ? `${item.width} × ${item.height}` : "";
  details.title = origin;
  details.textContent = [name.startsWith(origin + " · ") ? "" : origin, dimensions].filter(Boolean).join(" · ");
  if (current) open.setAttribute("aria-current","true");
  else open.removeAttribute("aria-current");
  open.disabled = item.state !== "ready" || !!batch;
  if (selectable) open.setAttribute("aria-pressed", String(selection.ids.has(item.id)));
  else open.removeAttribute("aria-pressed");
  const action = selectable ? "Select" : "Edit";
  open.setAttribute("aria-label", item.state === "ready" ? `${action} ${name}` : `${name}. ${item.error || WORDS[item.state]}`);
  open.querySelector("span").textContent = item.state === "ready" ? (item.thumb ? "" : "No preview") : item.error || WORDS[item.state];
  remove.setAttribute("aria-label", `Remove ${name}`);
  again.setAttribute("aria-label", `Retry ${name}`);
  again.hidden = !["failed", "cancelled"].includes(item.state) || !item.steps.length;
  if (item.thumb && state !== "ready") {
    image.src = URL.createObjectURL(item.thumb);
    image.hidden = false;
  }
}

function dropCard(id, card) {
  const image = card.querySelector("img");
  if (image.src) URL.revokeObjectURL(image.src);
  preview(card, null);
  card.remove();
  cards.delete(id);
}

function drawSheet(items) {
  const kept = new Set(items.map(item => item.id));
  for (const [id, card] of cards) if (!kept.has(id)) dropCard(id, card);
  items.forEach((item, at) => {
    const card = cards.get(item.id) ?? makeCard(item);
    if (sheet.children[at] !== card) sheet.insertBefore(card, sheet.children[at] ?? null);
    drawCard(card, item);
    previewCard(card, item);
  });
}

// --- everything around the cards ---

const notes = $("#inbox-notes");

function drawNotes() {
  const shown = queue.collections.map(job => {
    const kind = {pinterest:"board", cosmos:"cluster"}[job.where.site];
    const words = job.text || job.error || `Looking inside the ${SITE[job.where.site]} ${kind}…`;
    return {id:job.id, state:job.partial ? "partial" : job.state, words};
  });
  if (!queue.saved) shown.push({id:"", state:"failed", words:"This browser is not saving the Library. It lasts until you close the tab."});
  const key = JSON.stringify(shown);
  if (notes.dataset.key === key) return;
  notes.dataset.key = key;
  notes.replaceChildren(...shown.map(({id, state, words}) => {
    const note = document.createElement("div");
    note.dataset.state = state;
    note.dataset.id = id;
    const text = document.createElement("p");
    text.textContent = words;
    note.append(text);
    if (id && state === "failed") note.append(Object.assign(document.createElement("button"), {type:"button", className:"inbox-again", textContent:"Retry"}));
    if (id) {
      const close = Object.assign(document.createElement("button"), {type:"button", className:"inbox-remove", innerHTML:CROSS});
      close.setAttribute("aria-label", state === "loading" || state === "queued" ? "Stop" : "Dismiss");
      note.append(close);
    }
    return note;
  }));
}

function drawRun({active, looking, done, total}) {
  const bar = $("progress"), words = $("#inbox-progress"), retry = $("#inbox-retry");
  bar.hidden = words.hidden = $("#inbox-cancel").hidden = !active;
  words.textContent = total ? `${done} of ${total}` : "";
  // Without a value the bar shows that the number is not known yet.
  if (total && !(looking && !done)) Object.assign(bar, {max:total, value:done});
  else bar.removeAttribute("value");
  const again = queue.items.filter(item => ["failed", "cancelled"].includes(item.state) && item.steps.length).length;
  retry.hidden = active || !again;
  retry.textContent = `Retry ${again}`;
  retry.setAttribute("aria-label", `Retry ${plural(again, "picture")} that did not load`);
  $("#inbox-undo").hidden = !offerUndo || !queue.undoable;
}

function drawToolbar({active, done, total}, counts) {
  badge.hidden = !active && !counts.total;
  badge.textContent = !active ? counts.total : total ? done : "…";
  if (active && total) {
    const all = document.createElement("i"); // Left out on phones.
    all.textContent = `/${total}`;
    badge.append(all);
  }
  toolbar.toggleAttribute("data-busy", active);
  const state = active ? `reading ${done} of ${total}` : counts.total ? plural(counts.total, "picture") : "";
  toolbar.setAttribute("aria-label", state ? `Library, ${state}` : "Library");
}

// The run in progress, for its closing words: pictures found twice, and what
// was left out when adding. `silent` is for a run the person stopped.
let run = null;

function trackRun() {
  if (queue.progress.active) run ??= {repeats:0, notes:[], silent:false};
}

// Said once, at the end. The counter next to it is not read aloud.
function closeRun({active, done}, counts) {
  if (!run || active) return;
  const {repeats, notes:left, silent} = run;
  run = null;
  if (silent || offerUndo || !done) return;
  say([
    counts.failed && counts.ready && `${plural(counts.ready, "picture")} ready.`,
    counts.failed && `${counts.failed} could not be read.`,
    repeats && `${plural(repeats, "repeat")} skipped.`,
    ...left,
  ].filter(Boolean).join(" "));
}

let frame = 0;

function draw() {
  frame ||= setTimeout(() => {
    frame = 0;
    const progress = queue.progress, counts = queue.counts;
    closeRun(progress, counts);
    drawToolbar(progress, counts);
    if (!dialog.open) return;
    $("#inbox-count").textContent = counts.total ? plural(counts.total, "picture") : "";
    $("#inbox-empty").hidden = counts.total > 0 || queue.collections.length > 0;
    $("#inbox-clear").hidden = !counts.total;
    $("#inbox-clear").disabled = progress.active;
    $("#inbox-style-field").hidden = !counts.ready;
    $("#inbox-run").hidden = !progress.active && !message.textContent && !offerUndo && !counts.failed && !counts.cancelled;
    drawNotes();
    drawRun(progress);
    drawBatch(counts.ready);
    drawSheet(queue.items);
  }, 30);
}

queue.addEventListener("change", () => { trackRun(); draw(); });
queue.addEventListener("duplicate", () => { if (run) run.repeats += 1; });

// --- adding ---

async function receive({entries:found, collections, skipped = 0}, onReady) {
  await opened;
  const {added, duplicates, over} = queue.add(found, onReady);
  if (dialog.open && (added || collections.length)) $("section").scrollTop = 0;
  for (const where of collections) queue.gather(where, onReady);
  const left = [
    skipped && `Skipped ${plural(skipped, "file")} that ${skipped === 1 ? "is not a picture" : "are not pictures"}.`,
    over && `${over} left out: the Library holds ${LIMITS.items}.`,
  ].filter(Boolean);
  run?.notes.push(...left);
  say([
    added && `Added ${added}.`,
    duplicates && (added ? `${duplicates} already here.` : "Already in the Library."),
    ...left,
  ].filter(Boolean).join(" "));
}

// A single notice for pictures that finished while the Library was closed.
const arrival = document.createElement("div");
arrival.id = "ca-arrival";
arrival.hidden = true;
arrival.innerHTML = `
  <img alt="" width="40" height="40" hidden>
  <span aria-hidden="true"></span>
  <button type="button" aria-haspopup="dialog">View Library</button>
  <button type="button" aria-label="Dismiss notification">${CROSS}</button>`;
const announcement = document.createElement("span");
announcement.className = "ca-sr";
announcement.setAttribute("role", "status");
document.querySelector(".ca-work").before(arrival, announcement);
const thumbnail = arrival.querySelector("img"), unseen = new Set();
let timeout;

function previewArrival(thumb) {
  if (thumbnail.src) URL.revokeObjectURL(thumbnail.src);
  thumbnail.hidden = !thumb;
  if (thumb) thumbnail.src = URL.createObjectURL(thumb);
  else thumbnail.removeAttribute("src");
}

function dismissArrival() {
  if (arrival.hidden) return;
  clearTimeout(timeout);
  unseen.clear();
  previewArrival(null);
  announcement.textContent = "";
  const inside = arrival.contains(document.activeElement);
  arrival.hidden = true;
  if (inside) toolbar.focus({preventScroll:true});
}

function timeArrival() {
  clearTimeout(timeout);
  if (arrival.hidden || document.hidden || arrival.matches(":focus-within, :hover")) return;
  timeout = setTimeout(dismissArrival, 8000);
}

function arrived(item) {
  if (dialog.open || unseen.has(item.id)) return;
  unseen.add(item.id);
  previewArrival(item.thumb);
  const words = `${plural(unseen.size, "picture")} added to Library`;
  arrival.querySelector("span").textContent = announcement.textContent = words;
  arrival.hidden = false;
  timeArrival();
}

document.addEventListener("visibilitychange", timeArrival);
for (const type of ["pointerenter", "pointerleave", "focusin", "focusout"]) arrival.addEventListener(type, timeArrival);
arrival.querySelector("button").addEventListener("click", show);
arrival.lastElementChild.addEventListener("click", dismissArrival);

function view(name) {
  if (name !== "pictures") opening?.abort();
  dialog.dataset.view = name;
  $("#library-status").textContent = "";
  for (const button of dialog.querySelectorAll("nav button")) {
    button.setAttribute("aria-pressed",String(button.dataset.view === name));
  }
  $("#library-projects").hidden = name !== "projects";
  $("#library-looks").hidden = name !== "looks";
  placeLooks(name === "looks" ? $("#library-looks") : null);
  if (name === "projects") projects();
  showPreviews();
}

for (const button of dialog.querySelectorAll("nav button")) {
  button.onclick = () => view(button.dataset.view);
}

function show() {
  dismissArrival();
  const studio = !document.getElementById("studio").hidden;
  if (!dialog.open) {
    dialog.showModal();
    view(studio ? "projects" : "pictures");
    cards.get(currentPicture())?.scrollIntoView({block:"nearest"});
  }
  draw();
}

// import.js hands over anything that is more than one picture, and everything
// that lands while the Library is open.
window.addEventListener("ca-inbox", ({detail}) => {
  show();
  if (dialog.dataset.view !== "pictures") view("pictures");
  if (detail.entries.length || detail.collections.length || detail.skipped) receive(detail);
  else say("That held no picture or link.");
});

// Pictures chosen with the bookmark. The first opens in the editor, the rest
// wait here without getting in the way.
connectPicks({
  accept(url) {
    window.dispatchEvent(new Event("ca-pick"));
    if (!openPick(url)) receive(entries({files:[], pictures:[[url]], links:[]}), arrived);
  },
  notice,
});

toolbar.addEventListener("click", show);
$("#inbox-close").addEventListener("click", () => dialog.close());
dialog.addEventListener("close", () => {
  if (dialog.open) return;
  placeLooks(null);
  pendingPaste = null;
  paste.disabled = false;
  opening?.abort();
  opening = null;
  if (selection) selectMode(false);
  else showPreviews();
});

const paste = $("#inbox-paste");
const shortcut = /Mac|iPhone|iPad/.test(navigator.platform) ? "⌘V" : "Ctrl+V";
const touch = matchMedia("(pointer: coarse)").matches;
$("#inbox-hint").textContent = touch
  ? "Add images or links here. Tap an image to edit it."
  : `Use ${shortcut} to add images or links. Select an image to edit.`;
if (touch) $("#inbox-empty strong").textContent = "Tap to choose images";
paste.hidden = !navigator.clipboard?.read && !navigator.clipboard?.readText;
let pendingPaste = null;
paste.addEventListener("click", async () => {
  const request = pendingPaste = {};
  paste.disabled = true;
  try {
    const transfer = await readPaste();
    if (!dialog.open || pendingPaste !== request) return;
    const found = entries(transfer);
    if (!found.entries.length && !found.collections.length) return say("Copy an image or a link first.");
    await receive(found);
  } catch {
    if (dialog.open && pendingPaste === request) say(touch
      ? "Clipboard unavailable. Allow clipboard access or choose an image from your device."
      : `Clipboard unavailable. Press ${shortcut} here or drop an image or link.`);
  } finally {
    if (pendingPaste === request) {
      pendingPaste = null;
      paste.disabled = false;
    }
  }
});

const picker = $("#inbox-files");
$("#inbox-browse").addEventListener("click", () => picker.click());
picker.addEventListener("change", () => {
  const files = [...picker.files];
  picker.value = "";
  if (files.length) receive(entries({files, pictures:[], links:[]}));
});

// --- the sheet ---

let opening = null;

// A null selection means clicking a card opens it in the editor.
let selection = null, batch = null, previewBeforeSelection, lastDownload;
const select = $("#inbox-select"), all = $("#inbox-select-all"), exportButton = $("#inbox-export");
const cancelExport = $("#inbox-export-cancel"), batchMessage = $("#inbox-batch-message");

const batchSize = sizeButton(exportButton, () => {
  if (selection) drawBatch(queue.counts.ready);
});

function drawBatch(ready) {
  select.hidden = !ready && !selection;
  select.disabled = !!batch || !!opening;
  if (!selection) return;
  $("#inbox-selected").textContent = `${selection.ids.size} selected`;
  all.textContent = selection.ids.size === ready ? "Deselect all" : "Select all";
  all.disabled = !!batch;
  batchSize.hidden = exportButton.hidden = !!batch;
  exportButton.disabled = !selection.crops || !selection.ids.size || !previewRecipe || !exportSize();
  cancelExport.hidden = !batch;
}

function selectMode(on) {
  batch?.abort();
  batch = null;
  selection = on ? {ids:new Set(), crops:null} : null;
  dialog.toggleAttribute("data-selecting", on);
  for (const button of dialog.querySelectorAll("nav button")) button.disabled = on;
  select.setAttribute("aria-pressed", String(on));
  select.textContent = on ? "Exit selection" : "Export multiple";
  $("#inbox-batch").hidden = !on;
  batchMessage.textContent = "";
  styleField.disabled = false;
  styleField.options[0].hidden = on;
  if (on) {
    const own = selection;
    pictureCrops().then(crops => {
      if (selection !== own) return;
      own.crops = crops;
      draw();
    }).catch(() => {
      if (selection === own) batchMessage.textContent = "Could not load crops. Exit selection and try again.";
    });
    previewBeforeSelection = styleField.value;
    if (!styleField.value) styleField.value = "editor";
  } else if (!previewBeforeSelection && styleField.value === "editor") {
    styleField.value = "";
  }
  showPreviews();
}

select.addEventListener("click", () => selectMode(!selection));
all.addEventListener("click", () => {
  const ready = queue.items.filter(item => item.state === "ready");
  if (selection.ids.size === ready.length) selection.ids.clear();
  else for (const item of ready) selection.ids.add(item.id);
  batchMessage.textContent = "";
  draw();
});

exportButton.addEventListener("click", async () => {
  const size = exportSize();
  if (batch || !selection?.crops || !selection.ids.size || !previewRecipe || !size) return;
  const items = queue.items.filter(item => selection.ids.has(item.id) && item.state === "ready")
    .map(({id,name,blob}) => ({name,blob,frame:selection.crops.get(id)}));
  const own = batch = new AbortController();
  styleField.disabled = true;
  drawBatch(queue.counts.ready);
  cancelExport.focus();
  draw();
  try {
    const zip = await exportPictures(items, previewRecipe, size, own.signal, (index, total) => {
      batchMessage.textContent = `Rendering ${index} of ${total}…`;
    });
    own.signal.throwIfAborted();
    const link = document.createElement("a");
    if (lastDownload) URL.revokeObjectURL(lastDownload);
    link.href = lastDownload = URL.createObjectURL(zip);
    link.download = "cosmic-archive.zip";
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 60000);
    batchMessage.textContent = `Download requested · ${plural(items.length, "PNG")}`;
  } catch (error) {
    if (batch === own) batchMessage.textContent = own.signal.aborted
      ? "Export cancelled." : `Export failed. ${error.message || error}`;
  } finally {
    if (batch === own) {
      const returnFocus = document.activeElement === cancelExport;
      batch = null;
      styleField.disabled = false;
      drawBatch(queue.counts.ready);
      if (returnFocus) exportButton.focus();
      draw();
    }
  }
});
cancelExport.addEventListener("click", () => batch?.abort());
dialog.addEventListener("cancel", event => {
  if (!selection) return;
  event.preventDefault();
  if (batch) batch.abort();
  else {
    selectMode(false);
    select.focus();
  }
});

// Opens one picture in the editor, in the previewed style if there is one.
async function edit(id) {
  const item = queue.get(id), card = cards.get(id);
  if (item?.state !== "ready") return;
  cancelImport();
  opening?.abort();
  const own = opening = new AbortController();
  select.disabled = true;
  for (const other of cards.values()) other.removeAttribute("data-opening");
  card.setAttribute("data-opening", "");
  try {
    const recipe = styleField.value ? libraryRecipe(styleField.value) : "";
    await openPicture(id, recipe, () => deliver(item.blob, item.name, {signal:own.signal}), own.signal);
    if (opening === own) dialog.close();
  } catch (error) {
    if (opening === own && !own.signal.aborted) say(error instanceof Explained ? error.message : "That picture could not be opened. Try again.");
  } finally {
    card.removeAttribute("data-opening");
    if (opening === own) opening = null;
    draw();
  }
}

function forget(ids) {
  opening?.abort();
  forgetPictures(ids).catch(() => say("Could not clear saved edits. Check browser storage."));
}

function remove(id) {
  const card = cards.get(id);
  const inside = card.contains(document.activeElement);
  const next = card.nextElementSibling ?? card.previousElementSibling;
  forget(new Set([id]));
  queue.remove([id]);
  say("Removed 1 picture.", {undo:true});
  if (inside) focusCard(next);
}

function focusCard(card) {
  const target = card && [card.querySelector(".inbox-open:enabled"), card.querySelector(".inbox-remove")].find(Boolean);
  (target ?? heading).focus();
}

sheet.addEventListener("click", event => {
  const button = event.target.closest("button"), id = button?.closest("li")?.dataset.id;
  if (!id) return;
  if (button.matches(".inbox-open") && selection) {
    if (batch || queue.get(id)?.state !== "ready") return;
    if (!selection.ids.delete(id)) selection.ids.add(id);
    batchMessage.textContent = "";
    draw();
  } else if (button.matches(".inbox-open")) edit(id);
  else if (button.matches(".inbox-again")) { queue.retry(id); focusCard(cards.get(id)); }
  else remove(id);
});

sheet.addEventListener("keydown", event => {
  const card = event.target.closest("li");
  if (!card || event.altKey || event.ctrlKey || event.metaKey) return;
  if (event.key === "Delete" || event.key === "Backspace") {
    event.preventDefault();
    if (!selection) remove(card.dataset.id);
    return;
  }
  const all = [...sheet.children];
  const across = all.filter(other => other.offsetTop === all[0].offsetTop).length;
  const step = {ArrowLeft:-1, ArrowRight:1, ArrowUp:-across, ArrowDown:across}[event.key];
  if (!step) return;
  event.preventDefault();
  let at = all.indexOf(card) + step;
  while (selection && all[at] && all[at].dataset.state !== "ready") at += step;
  if (all[at]) focusCard(all[at]);
});

notes.addEventListener("click", event => {
  const button = event.target.closest("button"), id = button?.parentElement.dataset.id;
  if (!id) return;
  if (button.matches(".inbox-again")) queue.retry(id);
  else queue.dismiss(id);
  heading.focus({preventScroll:true});
});

$("#inbox-cancel").addEventListener("click", () => {
  queue.cancel();
  if (run) run.silent = true;
  say("Stopped. Finished pictures stay here.");
  $("#inbox-close").focus();
});
$("#inbox-retry").addEventListener("click", () => {
  queue.retry();
  say("");
  $("#inbox-close").focus();
});
$("#inbox-undo").addEventListener("click", () => {
  const back = queue.undo();
  say(back.length ? `Put back ${plural(back.length, "picture")}.` : "Those pictures are already here.");
  draw();
  $("#inbox-close").focus();
});
$("#inbox-clear").addEventListener("click", () => {
  const {total} = queue.counts;
  for (const job of queue.collections) queue.dismiss(job.id);
  forget(new Set(queue.items.map(item => item.id)));
  queue.clear();
  say(`Removed ${plural(total, "picture")}.`, {undo:true});
  $("#inbox-close").focus();
});

styleField.addEventListener("change", () => {
  if (!batch) batchMessage.textContent = "";
  showPreviews();
});
// The styles come from the app, which can arrive after the Library was opened.
new MutationObserver(() => {
  if (dialog.open && dialog.dataset.view === "pictures" && styleField.value) showPreviews();
}).observe(document.getElementById("ca-studio"), {attributeFilter:["data-recipe"]});
window.addEventListener("TrunkApplicationStarted", showPreviews);

// --- the clipboard option ---

const watchBox = $("#inbox-watch");

const watch = createWatch({
  found(transfer) {
    const {entries:found, ...rest} = entries(transfer);
    receive({...rest, entries:found.map(direct)});
  },
  stopped(words) {
    watchBox.checked = false;
    toolbar.removeAttribute("data-watching");
    say(words);
  },
});

canWatch().then(able => { $("#inbox-watch-field").hidden = !able; });
watchBox.addEventListener("change", async () => {
  if (!watchBox.checked) {
    watch.stop();
    say("Clipboard collection is off.");
  }
  else if (await watch.start()) say("On until reload. Copy a picture or link, then return to this tab.");
  toolbar.toggleAttribute("data-watching", watch.on);
});
