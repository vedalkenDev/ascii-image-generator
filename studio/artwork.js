import "./palette.js";

const canvas = document.getElementById("the_canvas_id");
const editor = document.getElementById("ca-studio");
const feedback = document.createElement("output");
feedback.className = "ca-original-label";
feedback.style.display = "block";
canvas.title = "Scroll to zoom · Drag to pan when zoomed · Hold for original · Alt/Option + scroll for detail";

function available() {
  return !editor.disabled && editor.dataset.source &&
    !document.querySelector("dialog[open], .ca-drawer:popover-open") &&
    !document.activeElement.matches('textarea, select, [contenteditable], input:not([type=range],[type=radio],[type=checkbox])');
}

let wheelTimer, hideTimer, detail;
function gesture(on) {
  const field = document.getElementById("ca-gesture");
  field.value = String(on);
  field.dispatchEvent(new Event("change", {bubbles:true}));
}
function finishWheel() {
  if (!wheelTimer) return;
  clearTimeout(wheelTimer);
  wheelTimer = null;
  gesture(false);
}

canvas.addEventListener("wheel", event => {
  if (!event.altKey || event.metaKey || event.ctrlKey || event.shiftKey || event.buttons ||
      !event.deltaY || !available() || (!wheelTimer && document.getElementById("ca-gesture").value === "true")) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  const range = document.getElementById("ca-columns");
  if (!wheelTimer) {
    gesture(true);
    detail = range.valueAsNumber;
  }
  clearTimeout(wheelTimer);
  wheelTimer = setTimeout(finishWheel, 260);
  const pixels = event.deltaY * [1, 16, canvas.clientHeight][event.deltaMode];
  detail = Math.max(+range.min, Math.min(+range.max, detail - pixels / 10));
  if (range.valueAsNumber !== Math.round(detail)) {
    range.valueAsNumber = Math.round(detail);
    range.dispatchEvent(new Event("input", {bubbles:true}));
  }
  feedback.textContent = "Detail · " + range.value;
  canvas.after(feedback);
  clearTimeout(hideTimer);
  hideTimer = setTimeout(() => feedback.remove(), 700);
}, {capture:true, passive:false});

// A stationary press uses the same Original toggle as keyboard activation.
let press;
function release() {
  if (!press) return;
  clearTimeout(press.timer);
  if (press.showing && document.getElementById("ca-source").value === "true") {
    document.getElementById("ca-original").click();
  }
  press = null;
}
function hold(event) {
  press = {x:event.clientX, y:event.clientY, timer:setTimeout(() => {
    if (!available() || document.getElementById("ca-source").value === "true") return;
    press.showing = true;
    feedback.remove();
    document.getElementById("ca-original").click();
  }, 400)};
}
canvas.addEventListener("pointerdown", event => {
  if (event.pointerType === "mouse" && event.button === 0 && event.buttons === 1 &&
      !event.altKey && !event.metaKey && !event.ctrlKey && !event.shiftKey && available()) hold(event);
}, true);
window.addEventListener("pointermove", event => {
  if (press && Math.hypot(event.clientX - press.x, event.clientY - press.y) > 4) release();
}, true);
canvas.addEventListener("pointerleave", release);
for (const type of ["pointerup", "pointercancel", "lostpointercapture"]) {
  window.addEventListener(type, release, true);
}
for (const type of ["pointerdown", "blur", "keydown", "visibilitychange"]) {
  window.addEventListener(type, event => {
    if (type === "blur" && event.target !== window) return;
    release();
    finishWheel();
  }, true);
}

// Own canvas touches here. eframe also listens for both pointer and touch events.
canvas.style.touchAction = "none";
canvas.style.webkitTouchCallout = "none";
for (const type of ["touchstart", "touchmove", "touchend", "touchcancel"]) {
  canvas.addEventListener(type, event => {
    event.stopImmediatePropagation();
    if (event.cancelable) event.preventDefault();
  }, {capture:true, passive:false});
}

const fingers = new Map();
function span() {
  const [a, b = a] = fingers.values();
  return {
    x:(a.clientX + b.clientX) / 2,
    y:(a.clientY + b.clientY) / 2,
    distance:Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY)
  };
}
canvas.addEventListener("pointerdown", event => {
  if (event.pointerType !== "touch") return;
  event.stopImmediatePropagation();
  event.preventDefault();
  if (!available()) return;
  canvas.setPointerCapture(event.pointerId);
  fingers.set(event.pointerId, event);
  if (event.isPrimary && fingers.size === 1) hold(event);
}, true);
canvas.addEventListener("pointermove", event => {
  if (!fingers.has(event.pointerId)) return;
  event.stopImmediatePropagation();
  const before = span();
  fingers.set(event.pointerId, event);
  if (fingers.size > 2 || press) return;
  const after = span();
  const scale = before.distance && after.distance ? after.distance / before.distance : 1;
  const rect = canvas.getBoundingClientRect();
  const field = document.getElementById("ca-inspect");
  // Pointer coordinates are CSS pixels. The backing store can be lower
  // resolution than the display, while egui measures positions in points.
  const sx = canvas.width / (rect.width * devicePixelRatio);
  const sy = canvas.height / (rect.height * devicePixelRatio);
  field.value = [(before.x - rect.left) * sx, (before.y - rect.top) * sy,
    (after.x - before.x) * sx, (after.y - before.y) * sy, scale].join(",");
  field.dispatchEvent(new Event("change", {bubbles:true}));
}, true);
for (const type of ["pointerup", "pointercancel", "lostpointercapture"]) {
  canvas.addEventListener(type, event => {
    if (event.pointerType !== "touch") return;
    event.stopImmediatePropagation();
    fingers.delete(event.pointerId);
  }, true);
}
window.addEventListener("blur", () => fingers.clear());
document.addEventListener("visibilitychange", () => fingers.clear());

// A modal layer keeps placement separate from hold, drag, pinch and wheel.
document.addEventListener("click", event => {
  if (event.target.id !== "ca-pick-focus" || editor.disabled || !editor.dataset.source) return;
  document.getElementById("ca-options").hidePopover();
  const field = document.getElementById("ca-place-focus");
  const dialog = document.createElement("dialog");
  dialog.id = "ca-focus-picker";
  dialog.setAttribute("aria-label", "Pick a focus point on the image");
  dialog.innerHTML = '<div class="ca-focus-area"><i></i></div>' +
    '<form method="dialog">Pick a focus point <button autofocus>Cancel</button></form>';
  document.body.append(dialog);
  const area = dialog.querySelector(".ca-focus-area");
  const guide = area.firstElementChild;
  let image, start;

  function mark(x, y) {
    guide.style.left = x + "px";
    guide.style.top = y + "px";
  }
  function layout() {
    if (!field.dataset.bounds) return;
    const [x, y, w, h, left, top, width, height] = field.dataset.bounds.split(",").map(Number);
    const box = canvas.getBoundingClientRect();
    const sx = box.width / canvas.width, sy = box.height / canvas.height;
    image = new DOMRect(box.left + x * sx, box.top + y * sy, w * sx, h * sy);
    Object.assign(area.style, {
      left:box.left + left * sx + "px", top:box.top + top * sy + "px",
      width:width * sx + "px", height:height * sy + "px"
    });
    mark((x - left + w * document.getElementById("ca-focus-x").valueAsNumber) * sx,
      (y - top + h * document.getElementById("ca-focus-y").valueAsNumber) * sy);
  }
  const bounds = new MutationObserver(records => {
    if (records.some(record => record.target === editor)) dialog.close();
    else layout();
  });
  bounds.observe(editor, {attributes:true, attributeFilter:["data-source", "disabled"]});
  bounds.observe(field, {attributes:true, attributeFilter:["data-bounds"]});
  const resize = new ResizeObserver(layout);
  resize.observe(canvas);
  dialog.addEventListener("close", () => {
    bounds.disconnect();
    resize.disconnect();
    dialog.remove();
  });
  dialog.addEventListener("pointerdown", e => {
    start = e.target === area && e.isPrimary && e.button === 0 ? e : null;
    if (start) mark(e.offsetX, e.offsetY);
  });
  area.addEventListener("pointermove", e => {
    if (start && Math.hypot(e.clientX - start.clientX, e.clientY - start.clientY) > 8) start = null;
    if (e.isPrimary) mark(e.offsetX, e.offsetY);
  });
  dialog.addEventListener("pointercancel", () => { start = null; });
  area.addEventListener("click", e => {
    if (!start || Math.hypot(e.clientX - start.clientX, e.clientY - start.clientY) > 8) return;
    start = null;
    const x = (e.clientX - image.left) / image.width;
    const y = (e.clientY - image.top) / image.height;
    field.value = [x.toFixed(2), y.toFixed(2)].join(",");
    field.dispatchEvent(new Event("change", {bubbles:true}));
    dialog.close();
  });
  dialog.showModal();
  layout();
});
