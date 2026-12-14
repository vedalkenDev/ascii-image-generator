import {picturePixels} from "./pictures.js";
import {printPixels} from "./render.js";

let engine, cached, pixels;
async function run({modules, source, recipe, layout, side, gif}) {
  if (!engine) {
    engine = await import(modules.js);
    await engine.default({module_or_path: modules.wasm});
  }
  if (gif) return engine.studio_gif(gif.width, gif.height, gif.frames);
  if (source) {
    cached = source.blob ? await picturePixels(source.blob, source.frame) : source;
    pixels = cached.data || new Uint8Array(await cached.pixels.arrayBuffer());
  }
  return printPixels(pixels,cached.w,cached.h,recipe,layout,side,engine);
}
self.onmessage = async ({data}) => {
  try {
    const result = await run(data);
    self.postMessage({result},[data.gif ? result.buffer : result]);
  } catch(error) {
    self.postMessage({error:String(error)});
  }
};
