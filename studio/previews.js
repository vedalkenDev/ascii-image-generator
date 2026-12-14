import { forWorker } from "./pictures.js";
import { renderModules } from "./render.js";

// One visible job at a time. Terminating this worker leaves Finish alone.
const jobs = new Map(), visible = new Set();
let active, worker, cachedSource, cachedFrame;
const observer = new IntersectionObserver(changes => {
  for (const {target, isIntersecting} of changes) {
    if (isIntersecting && jobs.has(target)) visible.add(target);
    else {
      visible.delete(target);
      releaseCanvas(target);
    }
  }
  schedule();
});

// A Library can hold 200 originals. Keep canvas pixels only for visible cards.
function releaseCanvas(card) {
  const canvas = card.querySelector("canvas");
  if (canvas && card.dataset.drawn) {
    canvas.width = 0;
    delete card.dataset.drawn;
  }
}

// Render above 512 to avoid the engine's 120-column thumbnail cap.
export function preview(card, source, recipe, side = 640, frame) {
  const previous = jobs.get(card);
  if (previous && previous.source === source && previous.recipe === recipe && previous.side === side && previous.frame === frame) return;
  if (!previous && !source) return;
  if (!source) releaseCanvas(card);
  delete card.dataset.drawn;
  delete card.dataset.previewError;
  if (source) {
    jobs.set(card, {card, source, recipe, side, frame});
    observer.observe(card);
  } else {
    observer.unobserve(card);
    jobs.delete(card);
    visible.delete(card);
  }
  schedule();
}

let frame;
function schedule() {
  frame ||= requestAnimationFrame(draw);
}

function stop() {
  worker?.terminate();
  worker = active = cachedSource = cachedFrame = null;
}

function draw() {
  frame = null;
  if (active) {
    if (visible.has(active.card) && jobs.get(active.card) === active) return;
    stop();
  }
  for (const card of visible) {
    if (card.dataset.drawn || card.dataset.previewError) continue;
    start(jobs.get(card));
    return;
  }
  if (!visible.size) stop();
}

async function start(job) {
  active = job;
  const {card, source, recipe} = job;
  function fail() {
    if (active !== job) return;
    if (jobs.get(card) === job) card.dataset.previewError = "true";
    stop();
    schedule();
  }
  try {
    let pixels;
    if (cachedSource !== source || cachedFrame !== job.frame) {
      if (source instanceof Blob) {
        pixels = {blob:await forWorker(source), frame:job.frame};
        if (active !== job || jobs.get(card) !== job) return;
      } else {
        const {width, height} = document.getElementById("ca-studio").dataset;
        pixels = {w:+width, h:+height, data:window.wasmBindings.studio_pixels()};
      }
    }
    worker ??= new Worker(new URL("worker.js", import.meta.url), {type:"module"});
    worker.onerror = worker.onmessageerror = fail;
    worker.onmessage = ({data:{result}}) => {
      if (!result) return fail();
      try {
        if (active !== job || jobs.get(card) !== job) return;
        // The editor measures the first canvas on the page for its insets.
        const canvas = card.querySelector("canvas") || document.createElement("canvas");
        canvas.width = result.width;
        canvas.height = result.height;
        canvas.getContext("2d").drawImage(result, 0, 0);
        if (!canvas.isConnected) card.querySelector("img").src = canvas.toDataURL();
        card.dataset.drawn = recipe;
        active = null;
      } catch {
        fail();
      } finally {
        result.close();
        schedule();
      }
    };
    worker.postMessage({modules:renderModules(), source:pixels, recipe, layout:{effect:"Editor"}, side:job.side},
      pixels?.data ? [pixels.data.buffer] : []);
    cachedSource = source;
    cachedFrame = job.frame;
  } catch {
    fail();
  }
}
