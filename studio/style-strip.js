import {render} from "./render.js";

const editor = document.getElementById("ca-studio");
const styles = [];
let revision, source, timer, busy = false;

// The editor measures the first canvas for its insets. Keep this canvas detached.
const tile = document.createElement("canvas");
const ctx = tile.getContext("2d", {willReadFrequently:true});

async function sample() {
  const {width, height} = editor.dataset;
  const scale = Math.min(1, 384 / Math.max(width, height));
  const w = Math.max(1, Math.round(width * scale)), h = Math.max(1, Math.round(height * scale));
  const pixels = window.wasmBindings.studio_pixels();
  const bitmap = await createImageBitmap(new ImageData(new Uint8ClampedArray(pixels.buffer), +width, +height),
    {resizeWidth:w, resizeHeight:h, resizeQuality:"high"});
  tile.width = w;
  tile.height = h;
  ctx.drawImage(bitmap, 0, 0, w, h);
  bitmap.close();
  return {w, h, data:new Uint8Array(ctx.getImageData(0, 0, w, h).data.buffer)};
}

function schedule(delay) {
  clearTimeout(timer);
  timer = setTimeout(draw, delay);
}

async function draw() {
  timer = null;
  if (busy || editor.disabled || document.querySelector("dialog[open]")) return;
  const pending = style => style.drawn !== style.recipe;
  const style = styles.find(s => s.input.checked && pending(s)) || styles.find(pending);
  if (!style) return;
  const {recipe} = style, current = revision;
  busy = true;
  let bitmap;
  try {
    const pixels = source || await sample();
    if (current !== revision) return;
    source = pixels;
    if (style.recipe !== recipe) return;
    bitmap = await render(source, recipe, {effect:"Editor"}, 192);
    if (current !== revision || style.recipe !== recipe) return;
    tile.width = bitmap.width;
    tile.height = bitmap.height;
    ctx.drawImage(bitmap, 0, 0);
    const img = new Image();
    img.className = "ca-glyph";
    img.alt = "";
    img.draggable = false;
    img.src = tile.toDataURL();
    style.label.querySelector(".ca-glyph").replaceWith(img);
    style.drawn = recipe;
  } catch {
    // Keep the glyph on failure. Retry when the recipe or source changes.
    if (current === revision) style.drawn = recipe;
  } finally {
    bitmap?.close();
    busy = false;
    if (!timer) schedule(32);
  }
}

export function styleRecipe(input, columns) {
  const saved = styles.find(style => style.input === input)?.settings;
  if (!saved) return window.wasmBindings.studio_recipe(+input.value, columns);
  const fields = [...saved];
  fields[2] = columns;
  return fields.join("|");
}

function refresh() {
  const {source:id, recipe} = editor.dataset;
  if (!id || !recipe || !window.wasmBindings) return;
  if (!styles.length) {
    for (const label of document.querySelectorAll(".ca-style[data-glyph]")) {
      styles.push({label, input:label.querySelector("input"), glyph:label.querySelector(".ca-glyph")});
    }
  }
  const fields = recipe.split("|");
  const columns = Math.min(56, +fields[2]);
  for (const style of styles) {
    if (revision !== id) {
      style.label.querySelector(".ca-glyph").replaceWith(style.glyph);
      style.drawn = null;
      style.settings = null;
    }
    if (fields[1] === style.label.dataset.glyph) style.settings = fields;
    style.recipe = styleRecipe(style.input, columns);
  }
  if (revision !== id) source = null;
  revision = id;
  schedule(140);
}

new MutationObserver(refresh).observe(editor, {attributeFilter:["data-source","data-recipe","disabled"]});
window.addEventListener("TrunkApplicationStarted", refresh, {once:true});
function resume() {
  // Studio and Library can stop the shared worker mid-preview.
  for (const style of styles) {
    if (style.glyph.isConnected) style.drawn = null;
  }
  schedule(100);
}
document.addEventListener("close", resume, true);
new MutationObserver(() => {
  if (editor.getAttribute("aria-expanded") === "false") resume();
}).observe(editor, {attributeFilter:["aria-expanded"]});
refresh();
