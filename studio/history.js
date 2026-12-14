const dialog = document.getElementById("history-dialog");
const strip = document.getElementById("history-strip");
const editor = document.getElementById("ca-studio");
const previews = new Map();
const previewBudget = 8 * 1024 * 1024;

new MutationObserver(() => previews.clear()).observe(editor,{attributeFilter:["data-picture"]});

function remember(key,blob) {
  if (blob.size > previewBudget) return;
  previews.set(key,blob);
  let bytes = 0;
  for (const png of previews.values()) bytes += png.size;
  for (const [oldest,png] of previews) {
    if (bytes <= previewBudget) break;
    previews.delete(oldest);
    bytes -= png.size;
  }
}

function openHistory() {
  const current = strip.querySelector('[aria-current="true"]');
  if (!current || dialog.open) return;
  dialog.showModal();
  current.focus();
  current.scrollIntoView({block:"nearest",inline:"center"});

  const {picture,fullWidth,fullHeight} = editor.dataset;
  const keys = new Map();
  for (const button of strip.children) {
    const {crop,recipe} = button.dataset;
    keys.set(button,JSON.stringify([picture,crop,recipe]));
  }
  const history = new Set(keys.values());
  for (const key of previews.keys()) {
    if (!history.has(key)) previews.delete(key);
  }
  const source = document.createElement("canvas");
  source.width = 0;
  const sample = document.createElement("canvas");
  const intermediate = document.createElement("canvas");
  let lastCrop, pixels;
  const pending = new Set();
  const urls = [];
  let frame;

  function preview(button) {
    const api = window.wasmBindings;
    if (!source.width) {
      source.width = +fullWidth;
      source.height = +fullHeight;
      const pixels = new Uint8ClampedArray(api.studio_original().buffer);
      source.getContext("2d").putImageData(new ImageData(pixels,source.width,source.height),0,0);
    }
    const {crop,recipe} = button.dataset;
    const [x,y,w,h] = crop ? crop.split(",").map(Number) : [0,0,source.width,source.height];
    const scale = Math.min(1,384 / Math.max(w,h));
    const width = Math.max(1,Math.round(w * scale));
    const height = Math.max(1,Math.round(h * scale));
    if (!pixels || lastCrop !== crop) {
      // A single bilinear draw skips thin lines. Halve in stages before the final fit.
      let input = source, sx = x, sy = y, sw = w, sh = h;
      do {
        const output = input === intermediate ? sample : intermediate;
        output.width = Math.max(width,Math.round(sw / 2));
        output.height = Math.max(height,Math.round(sh / 2));
        output.getContext("2d",{willReadFrequently:true}).drawImage(input,sx,sy,sw,sh,0,0,output.width,output.height);
        input = output;
        sx = sy = 0;
        sw = input.width;
        sh = input.height;
      } while (sw > width || sh > height);
      pixels = new Uint8Array(input.getContext("2d").getImageData(0,0,width,height).data.buffer);
      lastCrop = crop;
    }
    const png = api.studio_render(pixels,width,height,recipe,192);
    return new Blob([png],{type:"image/png"});
  }

  function draw(canRender) {
    if (!dialog.open) return;
    for (const button of pending) {
      const key = keys.get(button);
      let blob = previews.get(key);
      if (!blob && !canRender) continue;
      pending.delete(button);
      visible.unobserve(button);
      try {
        if (!blob) {
          canRender = false;
          blob = preview(button);
          remember(key,blob);
        }
        const url = URL.createObjectURL(blob);
        urls.push(url);
        button.querySelector("img").src = url;
      } catch {
        button.querySelector("img").alt = "Preview unavailable";
      }
    }
    if (!frame && pending.size) frame = requestAnimationFrame(() => {
      frame = null;
      draw(true);
    });
  }
  const visible = new IntersectionObserver(entries => {
    for (const {target,isIntersecting} of entries) {
      if (isIntersecting) pending.add(target);
      else pending.delete(target);
    }
    draw(false);
  },{root:strip});
  for (const button of keys.keys()) visible.observe(button);
  const changed = new MutationObserver(() => {
    if (strip.contains(current)) dialog.close();
  });
  changed.observe(editor,{attributes:true,attributeFilter:["data-picture","data-recipe","data-crop","data-layout","aria-expanded"]});
  // The close event can arrive after the next strip has opened.
  const closed = new MutationObserver(() => {
    closed.disconnect();
    changed.disconnect();
    visible.disconnect();
    visible.takeRecords();
    cancelAnimationFrame(frame);
    for (const url of urls) URL.revokeObjectURL(url);
    source.width = sample.width = intermediate.width = 0;
    pixels = null;
    if (!strip.contains(current)) return;
    strip.replaceChildren();
    document.getElementById("ca-history").focus({preventScroll:true});
  });
  closed.observe(dialog,{attributeFilter:["open"]});
}

new MutationObserver(openHistory).observe(strip,{childList:true});
strip.addEventListener("click",event => {
  if (event.target.closest("button")) dialog.close();
});
strip.addEventListener("keydown",event => {
  const button = event.target.closest("button");
  if (!button) return;
  const next = {
    ArrowLeft:button.previousElementSibling, ArrowRight:button.nextElementSibling,
    Home:strip.firstElementChild, End:strip.lastElementChild,
  }[event.key];
  if (next) {
    event.preventDefault();
    next.focus();
  }
});
dialog.addEventListener("click",event => {
  if (event.target === dialog) dialog.close();
});
