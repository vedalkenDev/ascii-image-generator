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

// Use the same source sample as the thumbnails. The editor publishes both
// rectangles in backing pixels, including the crop imposed by pan and zoom.
const panel = document.getElementById("ca-panel");
const motion = matchMedia("(prefers-reduced-motion: no-preference)");
function clearResolve() {
  document.getElementById("ca-resolve")?.remove();
}
panel.addEventListener("change", ({target}) => {
  if (!target.matches('input[name="style"]:checked')) return;
  clearResolve();
  const bounds = document.getElementById("ca-place-focus")?.dataset.bounds;
  if (!motion.matches || !bounds || editor.disabled || revision !== editor.dataset.source ||
      !document.getElementById("studio").hidden) return;
  const canvas = document.getElementById("the_canvas_id");
  const box = canvas.getBoundingClientRect();
  const sx = box.width / canvas.width, sy = box.height / canvas.height;
  const [x,y,w,h,left,top,width,height] = bounds.split(",").map(Number);
  if (!(width * sx > 0 && height * sy > 0)) return;
  const cols = Math.min(160, Math.ceil(width * sx / 8));
  const rows = Math.min(80, Math.ceil(height * sy / 14));
  const ramp = " .:-=+*#%@";
  const lines = [];
  for (let row = 0; row < rows; row++) {
    // A switch can precede the first thumbnail. Reveal the live canvas
    // through a sparse pattern until its sample is available.
    if (!source) {
      lines.push(" . : + :".repeat(Math.ceil(cols / 8) + 1).slice(row % 8, row % 8 + cols));
      continue;
    }
    const v = Math.floor((top - y + (row + .5) * height / rows) / h * source.h);
    let line = "";
    for (let col = 0; col < cols; col++) {
      const u = Math.floor((left - x + (col + .5) * width / cols) / w * source.w);
      const i = 4 * (v * source.w + u);
      const light = (source.data[i] + 2 * source.data[i+1] + source.data[i+2]) / 1020
        * (source.data[i+3] / 255);
      line += ramp[Math.round(light * (ramp.length - 1))];
    }
    lines.push(line);
  }
  const layer = document.createElement("pre");
  layer.id = "ca-resolve";
  layer.setAttribute("aria-hidden","true");
  layer.textContent = lines.join("\n");
  Object.assign(layer.style, {
    left:box.left + left * sx + "px", top:box.top + top * sy + "px",
    width:width * sx + "px", height:height * sy + "px",
    fontSize:width * sx / cols / .6 + "px", lineHeight:height * sy / rows + "px"
  });
  layer.onanimationend = layer.onanimationcancel = () => layer.remove();
  canvas.after(layer);
});
new MutationObserver(clearResolve).observe(editor, {attributeFilter:["data-source"]});
// A fresh edit or inspection must immediately show the committed pixels.
for (const type of ["pointerdown", "wheel", "resize"]) {
  window.addEventListener(type, clearResolve, {capture:true, passive:true});
}
window.addEventListener("blur", clearResolve);
window.addEventListener("keydown", event => {
  // The editor's shortcut handler already started the new style's animation.
  if (!event.defaultPrevented || !/^[1-8]$/.test(event.key)) clearResolve();
}, true);
motion.addEventListener("change", clearResolve);
