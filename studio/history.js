const dialog = document.getElementById("history-dialog");
const strip = document.getElementById("history-strip");
const editor = document.getElementById("ca-studio");

function openHistory() {
  const current = strip.querySelector('[aria-current="true"]');
  if (!current || dialog.open) return;
  dialog.showModal();
  current.focus();
  current.scrollIntoView({block:"nearest",inline:"center"});

  const {fullWidth,fullHeight} = editor.dataset;
  const source = document.createElement("canvas");
  source.width = 0;
  const sample = document.createElement("canvas");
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
    const width = sample.width = Math.max(1,Math.round(w * scale));
    const height = sample.height = Math.max(1,Math.round(h * scale));
    const ctx = sample.getContext("2d",{willReadFrequently:true});
    ctx.drawImage(source,x,y,w,h,0,0,width,height);
    const pixels = ctx.getImageData(0,0,width,height).data;
    const png = api.studio_render(new Uint8Array(pixels.buffer),width,height,recipe,192);
    const url = URL.createObjectURL(new Blob([png],{type:"image/png"}));
    urls.push(url);
    button.querySelector("img").src = url;
  }

  function draw() {
    frame = null;
    const button = pending.values().next().value;
    if (!button || !dialog.open) return;
    pending.delete(button);
    visible.unobserve(button);
    try {
      preview(button);
    } catch {
      button.querySelector("img").alt = "Preview unavailable";
    }
    if (pending.size) frame = requestAnimationFrame(draw);
  }
  const visible = new IntersectionObserver(entries => {
    for (const {target,isIntersecting} of entries) {
      if (isIntersecting) pending.add(target);
      else pending.delete(target);
    }
    if (!frame && pending.size) frame = requestAnimationFrame(draw);
  },{root:strip});
  for (const button of strip.children) visible.observe(button);
  const changed = new MutationObserver(() => dialog.close());
  changed.observe(editor,{attributes:true,attributeFilter:["data-picture","data-recipe","data-crop","data-layout","aria-expanded"]});
  dialog.addEventListener("close",() => {
    changed.disconnect();
    visible.disconnect();
    cancelAnimationFrame(frame);
    for (const url of urls) URL.revokeObjectURL(url);
    source.width = sample.width = 0;
    strip.replaceChildren();
    document.getElementById("ca-history").focus({preventScroll:true});
  },{once:true});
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
