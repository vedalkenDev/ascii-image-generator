import { PngZip } from "./png-zip.js";
import { picturePixels } from "./pictures.js";

const zip = new PngZip();
let engine;

self.onmessage = async ({data:{modules, name, frame, blob, recipe, size, last}}) => {
  try {
    if (!engine) {
      engine = await import(modules.js);
      await engine.default({module_or_path:modules.wasm});
    }
    const {data, w, h} = await picturePixels(blob, frame);
    const {edge = 0, width = 0, height = 0, print = false, transparent} = size;
    const png = engine.studio_export(data, w, h, recipe, edge, width, height, print, transparent);
    zip.add(name, png);
    self.postMessage({zip:last ? zip.finish() : null});
  } catch (error) {
    self.postMessage({error:error.message || String(error)});
  }
};
