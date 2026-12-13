import { PngZip } from "./png-zip.js";
import { MAX_SIDE } from "./pictures.js";

const zip = new PngZip();
let engine;

async function render(blob, recipe) {
  const image = await createImageBitmap(blob).catch(() => {
    throw Error("This browser cannot decode the picture. Deselect it and retry.");
  });
  const scale = Math.min(1, MAX_SIDE / Math.max(image.width, image.height));
  const w = Math.max(1, Math.round(image.width * scale)), h = Math.max(1, Math.round(image.height * scale));
  const canvas = new OffscreenCanvas(w, h);
  const context = canvas.getContext("2d", {willReadFrequently:true});
  try {
    context.drawImage(image, 0, 0, w, h);
  } finally {
    image.close();
  }
  const {data} = context.getImageData(0, 0, w, h);
  canvas.width = 0;
  return engine.studio_render(new Uint8Array(data.buffer), w, h, recipe, 3200);
}

self.onmessage = async ({data:{modules, name, blob, recipe, last}}) => {
  try {
    if (!engine) {
      engine = await import(modules.js);
      await engine.default({module_or_path:modules.wasm});
    }
    const png = await render(blob, recipe);
    zip.add(name, png);
    self.postMessage({zip:last ? zip.finish() : null});
  } catch (error) {
    self.postMessage({error:error.message || String(error)});
  }
};
