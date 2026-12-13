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

// A stationary mouse press uses the same Original toggle as keyboard activation.
// Leave touch, double clicks and drag capture to the canvas.
let press;
function release() {
  if (!press) return;
  clearTimeout(press.timer);
  if (press.showing && document.getElementById("ca-source").value === "true") {
    document.getElementById("ca-original").click();
  }
  press = null;
}
canvas.addEventListener("pointerdown", event => {
  if (event.pointerType !== "mouse" || event.button !== 0 || event.buttons !== 1 ||
      event.altKey || event.metaKey || event.ctrlKey || event.shiftKey || !available()) return;
  press = {x:event.clientX, y:event.clientY, timer:setTimeout(() => {
    if (!available() || document.getElementById("ca-source").value === "true") return;
    press.showing = true;
    feedback.remove();
    document.getElementById("ca-original").click();
  }, 400)};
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
