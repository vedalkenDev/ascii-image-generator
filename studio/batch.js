import { forWorker } from "./pictures.js";
import { renderModules } from "./render.js";

// The worker acknowledges each picture after adding it to the ZIP. Terminating
// it also cancels synchronous WebAssembly work, independent of Studio previews.
export async function exportPictures(items, recipe, size, signal, progress) {
  const modules = renderModules();
  const worker = new Worker(new URL("batch-worker.js", import.meta.url), {type:"module"});
  try {
    return await new Promise((resolve, reject) => {
      let index = 0;
      async function send() {
        const item = items[index];
        progress(index + 1, items.length);
        try {
          const blob = await forWorker(item.blob);
          signal.throwIfAborted();
          worker.postMessage({modules, name:item.name, frame:item.frame, blob, recipe, size, last:index === items.length - 1});
        } catch (error) {
          reject(error);
        }
      }
      signal.addEventListener("abort", () => reject(signal.reason), {once:true});
      worker.onerror = worker.onmessageerror = () => reject(Error("Could not run the export worker. Try again."));
      worker.onmessage = ({data}) => {
        if (data.error) return reject(Error(`${items[index].name}: ${data.error}`));
        if (data.zip) return resolve(data.zip);
        index++;
        send();
      };
      send();
    });
  } finally {
    worker.terminate();
  }
}
