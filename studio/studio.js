import "./editor-crop.js";
import {isLookHash} from "./look-format.js";
import {applyRecipe} from "./recipes.js";
import {styleRecipe} from "./style-strip.js";
import {pack,unpack} from "./files.js";
import {motion} from "./motion.js";
import {LIMITS} from "./queue.js";
import * as archive from "./archive.js";
import { exportSize, sizeButton } from "./export-size.js";
import { compose, sizes } from "./print.js";
import { treatments, render, dispose } from "./render.js";

const button = document.getElementById("ca-studio");
const box = document.getElementById("studio");
const stage = document.getElementById("stage");
const print = document.getElementById("print");
const artwork = document.getElementById("the_canvas_id");
const $ = selector => box.querySelector(selector);
const panel = $("#controls"), canvas = stage.querySelector("canvas"), status = $("[role=status]");

// The workspace delegates named inputs to the editor. Layout edits go through studio_apply.
for (const type of ["input","change"]) box.addEventListener(type, event => event.stopPropagation());

const api = () => window.wasmBindings;
let project, source, fullSource, picture, generation, tab, pending, version = 0, restoring = false;
const defaults = () => ({size:"Original", fit:"Cover", margin:0, zoom:1, x:50, y:50, paper:"#efe6cf", ink:"#1a201d",
  caption:"", type:"Mono", marks:false, serial:"", effect:"Editor", strength:1, seed:1, mask:"Off",radius:35,focusX:50,focusY:50});
function report(message) {
  const library = document.querySelector("#inbox[open] #library-status");
  if (library) library.textContent = message;
  if (status.textContent !== message) status.textContent = message;
}
function guard(fn) {
  return async (...args) => {
    try { await fn(...args); }
    catch (error) { report(error.message || String(error)); }
  };
}
function action(label, fn, parent = panel) {
  const el = document.createElement("button");
  el.setAttribute("aria-label",label);
  el.textContent = label;
  el.onclick = guard(fn);
  parent.append(el);
  return el;
}
function line(text, tag="p", parent=panel) {
  const el = document.createElement(tag);
  el.textContent = text;
  parent.append(el);
  return el;
}
function commit() {
  project.recipe = api().studio_canonical(project.recipe);
  const layout = JSON.stringify(project.layout);
  if (editorRecipe === project.recipe && (editorLayout || JSON.stringify(defaults())) === layout) return;
  api().studio_apply(project.recipe, layout, "",new Uint8Array(),0,0);
  // A frame acknowledging this edit can arrive while the next field is being typed.
  editorRecipe = project.recipe;
  editorLayout = layout;
}

document.getElementById("ca-panel").addEventListener("click", guard(event => {
  if (box.hidden || !event.target.matches('input[name="style"]') || project.layout.effect === "Editor") return;
  event.preventDefault();
  applyRecipe(styleRecipe(event.target, +project.recipe.split("|")[2]));
}));

function sync() {
  const d = button.dataset;
  if (!d.recipe || !api()) return false;
  const replaced = generation !== d.source;
  const restored = replaced && restoring;
  if (replaced) {
    variations = [];
    if (!restoring && picture !== d.picture) {
      editionId = undefined;
      pictureId = incomingPicture;
      incomingPicture = undefined;
      project = {exports:[]};
      fullSource = null;
    }
    picture = d.picture;
    generation = d.source;
    const crop = d.crop ? d.crop.split(",").map(Number) : undefined;
    if (!restoring || source.name !== d.name || source.w !== +d.width || source.h !== +d.height) {
      source = {w:+d.width, h:+d.height, name:d.name, pixels:new Blob([api().studio_pixels()])};
    }
    if (!crop) fullSource = source;
    else fullSource ??= {w:+d.fullWidth,h:+d.fullHeight,name:d.name,pixels:new Blob([api().studio_original()])};
    Object.assign(project,{source,crop});
    if (pictureId) sessionCrops.set(pictureId, crop && {crop,w:fullSource.w,h:fullSource.h});
    restoring = false;
  }
  if (!replaced && d.recipe === editorRecipe && d.layout === editorLayout) return false;
  editorRecipe = d.recipe;
  editorLayout = d.layout;
  const layout = {...defaults(),...JSON.parse(d.layout || "{}")};
  // A restored project already owns its source and starts its own paint.
  if ((!replaced || restored) && project.recipe === d.recipe && JSON.stringify(project.layout) === JSON.stringify(layout)) return false;
  project.recipe = d.recipe;
  project.layout = layout;
  return true;
}
// Keep at most one pending edit while a write is in progress. Never delay
// the first write behind a typing timer.
let writing = 0, nextDraft, pictureId, incomingPicture;
export const currentPicture = () => pictureId;
async function flush() {
  if (!nextDraft) return;
  const snapshot = nextDraft;
  nextDraft = null;
  writing++;
  try {
    await archive.saveDraft(snapshot, LIMITS.items);
    if (remember && writing === 1 && !nextDraft && snapshot.pictureId === pictureId) {
      button.dataset.saved = String(snapshot.time);
    }
  } catch {
    button.title = "Draft could not be saved. Check browser storage.";
    report(button.title);
  } finally {
    writing--;
    if (nextDraft) flush();
  }
}
// Archive one full image. Rendering uses the current selection.
function snapshot() {
  return {...project,source:fullSource};
}
function draft() {
  if (!project || !remember || openingPicture) return;
  if (document.querySelector("#ca-panel[data-demo]") && !restoring) return;
  delete button.dataset.saved;
  if (nextDraft && nextDraft.pictureId !== pictureId) flush();
  nextDraft = structuredClone({...snapshot(),pictureId,id:"draft",time:Date.now()});
  if (!writing) flush();
}
window.addEventListener("pagehide",flush);
document.addEventListener("visibilitychange",()=>{ if (document.hidden) flush(); });
let editorRecipe, editorLayout, editionId;
let remember = false;
try { remember = localStorage.getItem("archive-recovery") === "on"; } catch {}
new MutationObserver(() => {
  const {layout}=button.dataset;
  const hasPrint = !!layout && layout !== JSON.stringify(defaults());
  button.toggleAttribute("data-print",hasPrint);
  updateTitle();
  if (!remember && box.hidden && !incomingPicture && !pictureId) return;
  if (box.hidden && document.querySelector("#ca-panel[data-demo]")) return;
  const sameImage = generation === button.dataset.source;
  const sameLayout = editorLayout === layout;
  if (!sync()) return;
  if (box.hidden) return draft();
  guard(async () => {
    if (!sameImage || tab === "Styles" || (!sameLayout && tab !== "Motion")) await show(tab,true);
    await refresh();
  })();
}).observe(button, {attributeFilter:["data-source","data-recipe","data-layout"]});
function record() {
  return {...snapshot(), id:crypto.randomUUID(), title:project.layout.caption || source.name,
    time:Date.now(), thumbnail:thumbnail()};
}
function thumbnail() {
  const c = document.createElement("canvas");
  const scale = 160/Math.max(1,canvas.width,canvas.height);
  c.width = Math.max(1,canvas.width*scale);
  c.height = Math.max(1,canvas.height*scale);
  c.getContext("2d").drawImage(canvas,0,0,c.width,c.height);
  return c.toDataURL("image/png");
}
async function restore(item, {current = () => true, automatic = false} = {}) {
  const data = new Uint8Array(await item.source.pixels.arrayBuffer());
  if (!current()) return;
  item.layout = {...defaults(),...item.layout};
  api().studio_apply(item.recipe, JSON.stringify(item.layout), item.source.name, data, item.source.w, item.source.h, item.crop);
  variations = [];
  fullSource = source = item.source;
  if (item.crop) {
    const [x,y,w,h] = item.crop;
    const rows = Array.from({length:h}, (_,row) => {
      const start = ((y+row)*fullSource.w+x)*4;
      return data.subarray(start,start+w*4);
    });
    source = {w,h,name:fullSource.name,pixels:new Blob(rows)};
  }
  project = {source, crop:item.crop, recipe:item.recipe, layout:item.layout, exports:item.exports};
  restoring = true;
  pictureId = item.pictureId;
  editionId = item.id;
  if (automatic) return;
  enterStudio();
  await show("Layout");
  refresh();
  await settled();
  report("Restored. Save an edition to keep a separate copy.");
}

function projectFiles() {
  line("Project and style files","h2");
  const buttons = document.createElement("div");
  panel.append(buttons);
  for (const style of [false,true]) {
    action(style?"Save style file":"Save project file",async()=>{
      await settled();
      const stem = source.name.replace(/\.[^.]+$/,"");
      download(pack(snapshot(),style),stem+(style?".cosmic-style":".cosmic"));
    },buttons);
  }
  const input = document.createElement("input");
  input.type="file";
  input.accept=".cosmic,.cosmic-style";
  input.hidden=true;
  input.onchange = guard(async()=>{
    const file = input.files[0];
    input.value="";
    if (!file) return;
    const item=await unpack(file,defaults(),api().studio_canonical);
    if (item.source) return restore(item);
    variations=[];
    project.recipe=item.recipe;
    Object.assign(project.layout,item.layout);
    commit();
    await show("Effects");
    await refresh();
    report("Style applied. Your image and layout are unchanged.");
  });
  action("Open project or style",()=>input.click());
  panel.append(input);
  line("Projects include your image. Styles save only the treatment and mask.","p");
}
const modes = document.getElementById("ca-modes");
const adjust = document.getElementById("ca-adjust");
const animate = document.getElementById("ca-motion");
function selectMode(active) {
  for (const mode of modes.children) mode.setAttribute("aria-pressed",String(mode===active));
  button.setAttribute("aria-expanded",String(active===button));
  box.setAttribute("aria-label",active===animate ? "Motion controls" : "Finishing controls");
  $("nav").hidden = active===animate;
}
function updateTitle() {
  button.title = button.hasAttribute("data-print") ? "Resume print layout" : "Print layout and saved editions";
}
function enterStudio() {
  document.getElementById("inbox").close();
  if (document.querySelector("#ca-app[data-immersive]")) document.getElementById("ca-exit").click();
  box.hidden = stage.hidden = false;
  artwork.inert = true;
  for (const menu of document.querySelectorAll(":popover-open")) menu.hidePopover();
  window.dispatchEvent(new Event("resize"));
}

// An explicit full frame overrides a saved crop even while the draft is being written.
const sessionCrops = new Map();
export async function pictureCrops() {
  const crops = new Map(sessionCrops);
  if (remember) {
    for (const {id,crop,w,h} of await archive.pictureEdits()) {
      if (crop && !crops.has(id)) crops.set(id, {crop,w,h});
    }
  }
  return crops;
}

let openingPicture;
export async function openPicture(id, preview, deliver, signal) {
  flush();
  openingPicture = signal;
  try {
    const saved = remember ? (await archive.pictureEdits().catch(() => [])).find(item => item.id === id) : null;
    signal.throwIfAborted();
    const before = button.dataset.picture;
    await deliver();
    signal.throwIfAborted();
    if (!box.hidden) closeStudio();
    const edit = remember && saved;
    const crop = sessionCrops.has(id) ? sessionCrops.get(id)?.crop : edit?.crop;
    const recipe = preview || edit?.recipe || (crop && button.dataset.recipe);
    const layout = edit?.layout || defaults();
    if (recipe) api().studio_apply(recipe, JSON.stringify(layout), "", new Uint8Array(), 0, 0, crop);
    // The decoder acknowledgement can arrive either side of the editor frame.
    if (button.dataset.picture === before) incomingPicture = id;
    else {
      sync();
      pictureId = id;
      if (recipe) Object.assign(project, {recipe,layout});
    }
  } finally {
    if (openingPicture === signal) {
      openingPicture = null;
      if (!signal.aborted && pictureId === id && !incomingPicture) draft();
    }
  }
}

export function forgetPictures(ids) {
  for (const id of ids) sessionCrops.delete(id);
  if (ids.has(incomingPicture)) incomingPicture = undefined;
  if (ids.has(pictureId)) {
    pictureId = undefined;
    delete button.dataset.saved;
  }
  if (ids.has(nextDraft?.pictureId)) nextDraft = null;
  return archive.forget(ids);
}

export function connectRecovery(toggle) {
  toggle.checked = remember;
  function change(on) {
    remember = toggle.checked = on;
    if (!on) {
      nextDraft = null;
      delete button.dataset.saved;
    }
  }
  window.addEventListener("storage", event => {
    if (event.key && event.key !== "archive-recovery") return;
    change(event.newValue === "on");
    if (document.querySelector("#inbox[open][data-view=projects]")) projects();
  });
  toggle.onchange = guard(async () => {
    try {
      localStorage.setItem("archive-recovery", toggle.checked ? "on":"off");
    } catch {
      toggle.checked = remember;
      return report("Browser storage is blocked. Download a project file to keep your work.");
    }
    change(toggle.checked);
    if (remember) {
      sync();
      draft();
    } else await archive.forget();
    if (!document.getElementById("library-projects").hidden) await projects();
  });
}

export async function projects() {
  const list = document.createElement("div");
  document.getElementById("library-projects").replaceChildren(list);
  line("Choose Finish and save an edition to keep a project in this browser. Clearing site data removes these projects.","p",list);
  action("Project and style files", async () => {
    sync();
    enterStudio();
    await show("Files");
    await refresh();
  },list).disabled = button.disabled;
  let items;
  try { items = await archive.list(); }
  catch {
    if (list.isConnected) line("Projects unavailable. Open Project and style files to download a backup.","p",list);
    return;
  }
  if (!list.isConnected) return;
  if (!remember) items = items.filter(item => item.id !== "draft");
  if (!items.length) {
    const art = line(` _____
/     '-._______
|  +-----------+
| /    [ + ]  /
|/___________/`, "pre", list);
    art.className = "library-art";
    art.setAttribute("aria-hidden", "true");
    list.prepend(art);
  }
  for (const item of items.sort((a,b) => Number(!!b.star)-Number(!!a.star))) {
    const card = document.createElement("article");
    list.append(card);
    const open = action(item.id === "draft" ? "Recover last session" : item.title, async () => {
      const library = document.getElementById("inbox");
      const current = () => list.isConnected && library.open && library.dataset.view === "projects" &&
        (item.id !== "draft" || remember);
      await restore(await archive.read(item.id), {current});
    },card);
    if (item.thumbnail) {
      const image = new Image();
      image.src = item.thumbnail;
      image.alt = "";
      open.prepend(image);
    }
    const note = document.createElement("small");
    note.textContent = [new Date(item.time).toLocaleString(),item.layout.effect,...item.exports].join(" · ");
    card.append(note);
    if (item.id !== "draft") {
      action(item.star ? "Unstar" : "Star", async () => {
        await archive.save({...await archive.read(item.id),star:!item.star});
        await projects();
      },card);
      action("Remix settings", async () => {
        sync();
        enterStudio();
        variations = [];
        project.layout = {...defaults(),...item.layout};
        project.recipe = item.recipe;
        commit();
        await show("Layout"); await refresh();
        draft();
      },card);
      action("Duplicate", async () => {
        await archive.save({...await archive.read(item.id),id:crypto.randomUUID(),title:item.title+" copy",time:Date.now()});
        await projects();
      },card);
    }
    const del = action("Delete", async () => {
      if (del.textContent !== "Confirm delete") { del.textContent = "Confirm delete"; del.setAttribute("aria-label",del.textContent); return; }
      await archive.remove(item.id);
      await projects();
    },card);
  }
}

const styles = ["Colour","Spectrum","Terminal","Amber CRT","Newsprint","Hatch","Scan","Stipple"];
const locks = new Set();
function variant(lightness) {
  const fields = project.recipe.split("|");
  if (!locks.has("Detail")) fields[2] = String(90+Math.floor(Math.random()*400));
  if (!locks.has("Palette")) {
    const palettes = ["Source","Spectrum","Amber","Sage","Cream","Teal","Coral"];
    fields[5] = palettes[Math.floor(Math.random()*palettes.length)];
  }
  return fields.map(field => {
    const key = field.split("=")[0];
    if (key === "grain" && !locks.has("Grain")) return key+"="+Math.random().toFixed(2);
    if (!locks.has("Tone")) {
      if (key === "contrast") return key+"="+(.75+Math.random()*.95).toFixed(2);
      if (key === "brightness") return key+"="+(Math.random()*.22-.11+(.5-lightness)*.24).toFixed(2);
    }
    return field;
  }).join("|");
}
let variations = [];
// Keep only the current sheet of small canvases while Studio is open.
let proofSource;
const proofCache = new Map();
function sheet() {
  const cols = +project.recipe.split("|")[2];
  line(variations.length ? "Variations" : "Compare styles","h2");

  const group = document.createElement("div");
  group.className = "proofs";
  const options = variations.length ? variations : styles.map((name,i)=>[name,api().studio_recipe(i,cols)]);
  if (proofSource !== source) proofCache.clear();
  proofSource = source;
  for (const recipe of proofCache.keys()) {
    if (!options.some(option=>option[1]===recipe)) proofCache.delete(recipe);
  }
  const buttons = options.map(([name,recipe]) => {
    const b = action(name, async () => {
      project.recipe = recipe;
      project.layout.effect = "Editor";
      commit();
      buttons.forEach(other => other.setAttribute("aria-pressed",String(other===b)));
      await refresh();
    },group);
    b.dataset.columns = recipe.split("|")[2];
    b.setAttribute("aria-pressed",String(project.layout.effect==="Editor" && project.recipe === recipe));
    return b;
  });
  const drawSheet = guard(async () => {
    for (const [i,[,recipe]] of options.entries()) {
      if (!group.isConnected) return;
      const cached = proofCache.get(recipe);
      if (cached && !cached.isConnected) {
        buttons[i].prepend(cached);
        continue;
      }
      const bitmap = await render(source, recipe, defaults(), 256);
      if (!group.isConnected) { bitmap.close(); return; }
      const thumb = document.createElement("canvas");
      thumb.width = bitmap.width;
      thumb.height = bitmap.height;
      thumb.getContext("2d").drawImage(bitmap,0,0);
      bitmap.close();
      if (!proofCache.has(recipe)) proofCache.set(recipe,thumb);
      buttons[i].prepend(thumb);
      await new Promise(resolve => requestAnimationFrame(resolve));
    }
  });
  panel.append(group);
  drawSheet();
  if (variations.length) action("All styles", () => { variations=[]; show("Styles"); });
  const variationOptions = disclosure("variations","Variation settings");
  const lockRow = document.createElement("div");
  lockRow.setAttribute("role","group");
  lockRow.setAttribute("aria-label","Locked settings");
  line("Keep these settings when generating variations.","p",variationOptions);
  variationOptions.append(lockRow);
  for (const key of ["Detail","Palette","Tone","Grain"]) {
    const toggle = action(key, () => {
      if (locks.has(key)) locks.delete(key); else locks.add(key);
      toggle.setAttribute("aria-pressed",String(locks.has(key)));
    },lockRow);
    toggle.setAttribute("aria-pressed",String(locks.has(key)));
  }
  action("Generate variations", async () => {
    if (locks.size === 4) return report("Unlock a setting to generate variations.");
    const current = project;
    const data = new Uint8Array(await source.pixels.arrayBuffer());
    if (current !== project || tab !== "Styles" || box.hidden) return;
    const step = Math.max(1, Math.floor(data.length / (4096 * 4))) * 4;
    let total = 0, count = 0;
    for (let i=0; i<data.length; i+=step) {
      total += (.213*data[i]+.715*data[i+1]+.072*data[i+2])/255;
      count++;
    }
    variations = Array.from({length:6},(_,i)=>["Study 0"+(i+1),variant(total/count)]);
    show("Styles");
    panel.querySelector(".proofs button")?.focus();
  });
}

function disclosure(id,label) {
  const section = document.createElement("details");
  section.id = "studio-"+id;
  line(label,"summary",section);
  panel.append(section);
  return section;
}

let layoutFrame = 0;
function field(key,label,choices,parent=panel) {
  const row = line(label,"label",parent);
  const input = document.createElement(Array.isArray(choices)?"select":"input");
  if (Array.isArray(choices)) for (const item of choices) input.add(new Option(item,item));
  else Object.assign(input,choices);
  input.name = key;
  const layout = project.layout;
  if (input.type === "checkbox") input.checked = layout[key];
  else input.value = layout[key];
  function indicate() {
    if (input.type !== "range") return;
    const pct = 100 * (input.valueAsNumber-Number(input.min))/(Number(input.max)-Number(input.min));
    input.style.setProperty("--fill", pct+"%");
    const unit = ["x","y","margin","focusX","focusY","radius"].includes(key) ? "%" : "×";
    const value = input.value + unit;
    input.setAttribute("aria-valuetext",value);
    row.querySelector("output").value = value;
  }
  if (input.type === "range") {
    input.dataset.reset=defaults()[key];
    row.append(document.createElement("output"));
    indicate();
  }
  input.setAttribute("aria-label",label);
  input.oninput = guard(() => {
    indicate();
    layout[key] = input.type === "range" ? input.valueAsNumber :
      input.type === "checkbox" ? input.checked : input.value;
    if (input.type !== "range") return refresh();
    if (!layoutFrame) layoutFrame = requestAnimationFrame(() => {
      layoutFrame = 0;
      if (!box.hidden && project.layout === layout) guard(refresh)();
    });
  });
  input.onchange = guard(() => {
    if (layoutFrame) {
      cancelAnimationFrame(layoutFrame);
      layoutFrame = 0;
      guard(refresh)();
    }
    commit();
    if (key==="mask") {
      show("Effects");
      panel.querySelector("[name=mask]").focus({preventScroll:true});
    }
  });
  row.append(input);
  return input;
}
function layoutControls() {
  line("Print layout","h2");
  field("size","Format",Object.keys(sizes));
  field("fit","Image fit",["Cover","Contain"]);
  field("margin","Border",{type:"range",min:0,max:25,step:1});
  field("paper","Paper",{type:"color"});
  const crop = disclosure("crop","Crop and position");
  field("zoom","Crop",{type:"range",min:1,max:3,step:.05},crop);
  field("x","Horizontal",{type:"range",min:0,max:100,step:1},crop);
  field("y","Vertical",{type:"range",min:0,max:100,step:1},crop);
  const type = disclosure("type","Caption and print marks");
  field("caption","Caption",{type:"text",maxLength:72},type);
  field("serial","Edition",{type:"text",maxLength:24,placeholder:"No. 01 / 25"},type);
  field("type","Typeface",["Mono","Serif","Sans"],type);
  field("ink","Type colour",{type:"color"},type);
  field("marks","Registration marks",{type:"checkbox"},type);
  action("Reset layout", () => {
    const {effect,strength,seed,mask,radius,focusX,focusY} = project.layout;
    project.layout = {...defaults(),effect,strength,seed,mask,radius,focusX,focusY};
    commit();
    show("Layout");
    return refresh();
  });
}
let base, lastSource, lastKey, original, originalSource;
async function paint(size, target) {
  const side = size.renderSide;
  const {recipe,layout,source:photo} = project;
  const key = JSON.stringify([recipe,layout.effect,layout.strength,layout.seed,side]);
  const ticket = ++version;
  if (lastSource !== photo || lastKey !== key) {
    const next = await render(photo,recipe,layout,side,true);
    if (!next || ticket !== version) { next?.close(); return; }
    base?.close();
    base = next;
    lastKey = key;
    lastSource = photo;
  }
  if (layout.mask !== "Off" && originalSource !== photo) {
    const data = new Uint8ClampedArray(await photo.pixels.arrayBuffer());
    const next = await createImageBitmap(new ImageData(data,photo.w,photo.h));
    if (ticket !== version) { next.close(); return; }
    original?.close();
    original = next;
    originalSource = photo;
  }
  compose(target,base,layout,side,original,size);
  target.dataset.process = layout.effect;
  if (!target.hidden && !document.querySelector("#inbox[open]")) report(layout.effect+" · "+target.width+" × "+target.height+" px");
  return target;
}
function refresh() {
  draft();
  // A half-typed custom size blocks downloads, but editing can continue.
  const size = exportSize() || {renderSide:+document.querySelector("#ca-size [name=size]:checked").value};
  pending = paint(size,canvas);
  return pending;
}
sizeButton($("#save"), size => {
  print.disabled = !size || print.hasAttribute("aria-busy");
  if (size && !box.hidden) guard(refresh)();
});
let exitMotion;
async function show(name, restart=false) {
  if (name==="Motion" && exitMotion && !restart) return;
  exitMotion?.();
  exitMotion = null;
  const expanded = tab===name ? [...panel.querySelectorAll("details[open][id]")].map(el=>el.id) : [];
  tab = name;
  selectMode(name==="Motion" ? animate : button);
  print.hidden = name === "Motion";
  for (const b of box.querySelectorAll("nav button")) b.setAttribute("aria-pressed",String(b.textContent===tab));
  const scroll = panel.parentElement;
  const position = restart || expanded.length ? scroll.scrollTop : 0;
  panel.replaceChildren();
  if (name==="Files") projectFiles();
  if (name==="Styles") sheet();
  if (name==="Layout") layoutControls();
  if (name==="Effects") press();
  for (const id of expanded) {
    const section = document.getElementById(id);
    if (section) section.open = true;
  }
  if (name==="Motion") exitMotion = motion({panel,canvas,project,report,download,action,guard});
  scroll.scrollTop = position;
}
function download(blob,name) {
  if (!blob) throw Error("Your browser could not encode the file.");
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = name;
  a.click();
  setTimeout(()=>URL.revokeObjectURL(a.href),60000);
  project.exports = [...project.exports.slice(-9), name];
  if (editionId && editionId !== "draft") {
    archive.read(editionId).then(saved => {
      if (saved && saved.recipe === project.recipe && JSON.stringify(saved.crop) === JSON.stringify(project.crop) &&
          JSON.stringify(saved.layout) === JSON.stringify(project.layout)) {
        return archive.save({...saved, exports:project.exports});
      }
    }).catch(() => report("Download started. Could not record it in the archive."));
  }
  draft();
  report("Download started · "+name);
}
async function settled() {
  while (true) {
    const job = pending;
    const painted = await job;
    if (job===pending) {
      if (!painted) throw Error("Choose a treatment first.");
      return;
    }
  }
}
print.onclick = guard(async () => {
  print.disabled = true;
  print.setAttribute("aria-busy","true");
  try {
    await settled();
    const name = source.name.replace(/\.[^.]+$/,"")+"-print.png";
    const size = exportSize();
    if (!size) throw Error("Check the export size.");
    let blob;
    if (size.print) {
      const pixels = canvas.getContext("2d").getImageData(0,0,canvas.width,canvas.height);
      const png = api().studio_print_png(new Uint8Array(pixels.data.buffer),canvas.width,canvas.height);
      blob = new Blob([png],{type:"image/png"});
    } else {
      blob = await new Promise(resolve=>canvas.toBlob(resolve));
    }
    download(blob,name);
  } finally {
    print.removeAttribute("aria-busy");
    print.disabled = !exportSize();
  }
});
$("#save").onclick = guard(async () => {
  await settled();
  const edition = record();
  await archive.save(edition);
  if (edition.source === fullSource) editionId = edition.id;
  report("Edition saved in this browser.");
});
const controls = document.getElementById("ca-panel");
controls.addEventListener("click",event => {
  const group = event.target.closest("#ca-adjust-groups button");
  if (!group) return;
  for (const item of group.parentElement.children) {
    item.setAttribute("aria-pressed",String(item===group));
    document.getElementById(item.getAttribute("aria-controls")).hidden = item!==group;
  }
  document.getElementById("ca-options").scrollTop=0;
});
adjust.onclick = () => {
  if (!box.hidden) closeStudio();
  else document.getElementById("ca-options")?.togglePopover();
};
button.onclick = () => openStudio(false);
animate.onclick = () => openStudio(true);
const openStudio = guard(async moving => {
  if (!box.hidden && moving === (tab==="Motion")) return closeStudio();
  sync();
  enterStudio();
  variations = [];
  const resume = button.hasAttribute("data-print") && ["Layout","Effects"].includes(tab);
  await show(moving ? "Motion" : resume ? tab : "Styles");
  report(exportSize() ? "Local only" : "Check the export size.");
  await refresh();
});
for (const name of ["Styles","Effects","Layout","Files"]) action(name,()=>show(name),$("nav"));

function press() {
  line("Print effects","h2");
  const presses = document.createElement("section");
  presses.className = "presses";
  panel.append(presses);
  for(const name of treatments) {
    const b = action(name, () => {
      if (project.layout.effect === name) return;
      project.layout.effect = name;
      commit();
      show("Effects");
      panel.querySelector('[aria-pressed="true"]')?.focus({preventScroll:true});
      return refresh();
    },presses);
    b.setAttribute("aria-pressed",String(name===project.layout.effect));
  }
  if (project.layout.effect==="Editor") {
    line("Editor uses your ASCII style. Other effects replace it with a print of the original photo.","small");
  } else {
    line("This effect uses the original photo. Choose Editor to restore your ASCII style.","small");
    field("strength","Pressure",{type:"range",min:.55,max:1.6,step:.05});
  }
  field("mask","Keep original",["Off","Keep centre","Keep edges"]);
  if (project.layout.mask !== "Off") {
    field("radius","Radius",{type:"range",min:5,max:95});
    field("focusX","Centre X",{type:"range",min:0,max:100});
    field("focusY","Centre Y",{type:"range",min:0,max:100});
  }
}

function closeStudio() {
  document.activeElement?.blur();
  box.hidden = stage.hidden = print.hidden = true;
  artwork.inert = false;
  selectMode(adjust);
  adjust.focus({preventScroll:true});
  exitMotion?.();
  exitMotion = null;
  version++;
  cancelAnimationFrame(layoutFrame);
  layoutFrame = 0;
  panel.replaceChildren();
  proofCache.clear();
  proofSource = null;
  dispose();
  base?.close();
  original?.close();
  original = originalSource = base = lastSource = lastKey = null;
  canvas.width = canvas.height = 0;
  delete canvas.dataset.process;
  window.dispatchEvent(new Event("resize"));
}

// Only the untouched opening artwork may be replaced by automatic recovery.
function recoverSession() {
  if (!remember || isLookHash(location.hash) || document.documentElement.hasAttribute("data-transferring")) return;
  const attempt = new AbortController();
  const {signal} = attempt;
  const stop = () => attempt.abort();
  for (const type of ["pointerdown","keydown","click","input","change","paste","drop","ca-import","ca-pick","hashchange","pagehide"]) {
    window.addEventListener(type, stop, {capture:true, signal});
  }
  window.addEventListener("message", event => {
    if (event.data?.channel === "send-to-ascii") stop();
  }, {signal});
  const ready = new MutationObserver(start);
  signal.onabort = () => ready.disconnect();
  ready.observe(button, {attributes:true});
  window.addEventListener("TrunkApplicationStarted", start, {signal});
  async function start() {
    if (!button.dataset.recipe || button.disabled || !api() || signal.aborted) return;
    ready.disconnect();
    window.removeEventListener("TrunkApplicationStarted", start);
    const {source, recipe, layout} = button.dataset;
    const current = () => !signal.aborted && remember && !button.disabled && !isLookHash(location.hash) &&
      document.querySelector("#ca-panel[data-demo]") && !document.querySelector("dialog[open]") &&
      document.getElementById("ca-import").hidden && button.dataset.source === source &&
      button.dataset.recipe === recipe && button.dataset.layout === layout;
    try {
      if (!current()) return;
      const item = await archive.read("draft");
      if (item && current()) await restore(item, {current,automatic:true});
    } catch {
      button.title = "Could not restore the last session. Open Library to see your projects.";
    } finally {
      stop();
    }
  }
  start();
}
recoverSession();
