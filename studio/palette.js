const panel = document.getElementById("ca-panel");
const radios = 'input[name="colour"]';

function swatch(target) {
  return target.closest('button[name="gradient"]') || target.closest("label")?.querySelector(radios);
}

function preview(control) {
  const value = control ? control.name + ":" + control.value : undefined;
  if (panel.dataset.colourPreview === value) return;
  if (control) panel.dataset.colourPreview = value;
  else delete panel.dataset.colourPreview;
  panel.dispatchEvent(new Event("colour-preview"));
}

let touch, suppressClick;
function cancel() {
  clearTimeout(touch?.timer);
  touch = null;
  preview(null);
}

// Revealing gradient controls can scroll a different swatch under a still
// pointer. Only start a new preview when the user actually moves it.
panel.addEventListener("pointermove", event => {
  if (event.pointerType === "touch" || event.buttons) return;
  const control = swatch(event.target);
  if (control) preview(control);
});
panel.addEventListener("pointerout", event => {
  if (event.pointerType === "touch") return;
  const control = swatch(event.target);
  if (control && !control.closest("label,button").contains(event.relatedTarget)) cancel();
});

panel.addEventListener("focusin", event => {
  const control = swatch(event.target);
  if (control?.matches(":focus-visible") && !touch && !suppressClick) preview(control);
});
panel.addEventListener("focusout", event => {
  if (swatch(event.target) && !touch) cancel();
});
window.addEventListener("keydown", event => {
  if (event.key === "Escape" && (touch || panel.dataset.colourPreview)) {
    event.preventDefault();
    event.stopPropagation();
    cancel();
    return;
  }
  // History can change without moving focus away from a previewed swatch.
  if ((event.metaKey || event.ctrlKey) && /^[zZyY]$/.test(event.key)) cancel();
  suppressClick = null;
  const control = event.target;
  if (!control.matches?.(radios) || event.altKey || event.ctrlKey || event.metaKey) return;
  if (event.key === "Enter") {
    event.preventDefault();
    if (!event.repeat) control.click();
    return;
  }
  // Native radio navigation commits immediately. Let Space or Enter confirm.
  const step = {ArrowLeft:-1, ArrowUp:-1, ArrowRight:1, ArrowDown:1}[event.key];
  if (!step) return;
  event.preventDefault();
  const choices = [...panel.querySelectorAll(radios)];
  choices[(choices.indexOf(control) + step + choices.length) % choices.length].focus();
}, true);

window.addEventListener("pointerdown", event => {
  suppressClick = null;
  const control = swatch(event.target);
  if (!control || event.pointerType !== "touch" || !event.isPrimary) {
    if (!control || touch) cancel();
    return;
  }
  cancel();
  touch = {
    id:event.pointerId,
    timer:setTimeout(() => {
      suppressClick = control;
      preview(control);
    }, 350)
  };
}, true);
for (const type of ["pointerup", "pointercancel", "lostpointercapture"]) {
  window.addEventListener(type, event => {
    if (touch?.id === event.pointerId) cancel();
  }, true);
}
panel.addEventListener("contextmenu", event => {
  if (touch || (suppressClick && suppressClick === swatch(event.target))) event.preventDefault();
});
panel.addEventListener("click", event => {
  const control = swatch(event.target);
  cancel();
  if (control && control === suppressClick) {
    event.preventDefault();
    event.stopImmediatePropagation();
  }
  suppressClick = null;
}, true);
panel.addEventListener("beforetoggle", event => {
  if (event.target.id === "ca-options" && event.newState === "closed") cancel();
}, true);
window.addEventListener("blur", cancel);
document.addEventListener("visibilitychange", cancel);
new MutationObserver(cancel).observe(document.getElementById("ca-studio"), {
  attributes:true, attributeFilter:["data-source", "disabled"]
});
