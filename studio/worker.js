import {picturePixels} from "./pictures.js";
import {printPixels} from "./render.js";

let engine, cached, pixels, encoder;
async function run({modules, source, recipe, layout, side, gif}) {
  if (!engine) {
    engine = await import(modules.js);
    await engine.default({module_or_path: modules.wasm});
  }
  if (gif) {
    if (gif.first) {
      encoder?.free();
      encoder = new engine.StudioGif(gif.width,gif.height);
    }
    const bytes = encoder.frame(gif.pixels);
    if (!gif.last) return bytes;
    const trailer = encoder.finish();
    encoder = null;
    const result = new Uint8Array(bytes.length + trailer.length);
    result.set(bytes);
    result.set(trailer,bytes.length);
    return result;
  }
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
