import { PngZip } from "./png-zip.js";
import { picturePixels } from "./pictures.js";

const zip = new PngZip();
let engine;

self.onmessage = async ({data:{modules, name, blob, recipe, last}}) => {
  try {
    if (!engine) {
      engine = await import(modules.js);
      await engine.default({module_or_path:modules.wasm});
    }
    const {data, w, h} = await picturePixels(blob);
    const png = engine.studio_render(data, w, h, recipe, 3200);
    zip.add(name, png);
    self.postMessage({zip:last ? zip.finish() : null});
  } catch (error) {
    self.postMessage({error:error.message || String(error)});
  }
};
