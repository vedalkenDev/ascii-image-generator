// The "add what I copied" option. Off until the person turns it on, and off
// again with every page load. While on, it looks at the clipboard once each
// time the page gets focus back. Only a copied picture, or text made up
// entirely of picture links, is passed on. Anything else stays unread by the
// rest of the page: it is compared here and dropped.
import { copiedLinks, typedLinks } from "./intake.js";
import { isImageHost, readTransfer } from "./sources.js";

// A single explicit paste. Do not enable clipboard monitoring.
export async function readPaste() {
  const files = [], text = {};
  if (!navigator.clipboard.read) text["text/plain"] = await navigator.clipboard.readText();
  else for (const item of await navigator.clipboard.read()) {
    const image = item.types.find(type => type.startsWith("image/"));
    if (image) files.push(new File([await item.getType(image)], "Copied image", {type:image}));
    for (const type of ["text/plain", "text/html", "text/uri-list"]) {
      if (item.types.includes(type)) text[type] = await (await item.getType(type)).text();
    }
  }
  const transfer = readTransfer({files, getData:type => text[type]});
  const plain = text["text/plain"]?.trim();
  if (plain && plain.length <= 100_000 && !transfer.links.length && plain.split(/\s+/).every(word => typedLinks(word).length)) {
    transfer.links = typedLinks(plain);
  }
  return transfer;
}

// Only Chromium can read the clipboard without a paste prompt each time.
export async function canWatch() {
  if (!navigator.clipboard?.read || !window.ClipboardItem) return false;
  try { return Boolean(await navigator.permissions.query({name:"clipboard-read"})); } catch { return false; }
}

async function mark(value) {
  const bytes = typeof value === "string" ? new TextEncoder().encode(value) : await value.arrayBuffer();
  return new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)).join();
}

// {mark, transfer}; `transfer` is null when there is nothing to add.
async function look() {
  const items = await navigator.clipboard.read();
  const type = wanted => items.flatMap(item => item.types.filter(name => wanted.test(name)).map(name => [item, name]))[0];
  const get = async found => found ? found[0].getType(found[1]) : null;
  const image = await get(type(/^image\/(?!svg)/));
  if (image) {
    const html = await (await get(type(/^text\/html$/)))?.text() ?? "";
    // The markup is used for one thing: a larger copy on a known image host.
    const {pictures} = readTransfer({files:[], items:[], getData:name => name === "text/html" ? html : ""});
    const known = pictures.length === 1 ? pictures[0].filter(isImageHost) : [];
    const file = new File([image], "copied picture", {type:image.type});
    return {mark:await mark(image), transfer:{file, files:[file], pictures:known.length ? [known] : [], links:[]}};
  }
  const text = await (await get(type(/^text\/plain$/)))?.text() ?? "";
  const links = copiedLinks(text);
  return {mark:await mark(text), transfer:links.length ? {file:null, files:[], pictures:[], links} : null};
}

// `found(transfer)` gets each new copy. `stopped(message)` runs when the
// browser refuses, after which the option is off.
export function createWatch({found, stopped}) {
  let on = false, reading = false, last = "";

  async function check({quiet = false} = {}) {
    if (!on || reading || !document.hasFocus()) return;
    reading = true;
    try {
      const {mark, transfer} = await look();
      const fresh = mark !== last;
      last = mark;
      if (on && fresh && transfer && !quiet) found(transfer);
    } catch (error) {
      // Losing focus halfway is not a refusal, and an empty clipboard is fine.
      if (error.name === "NotAllowedError" && document.hasFocus()) {
        stop();
        stopped("The browser did not allow reading the clipboard. Paste with Ctrl / ⌘ V instead.");
      }
    } finally {
      reading = false;
    }
  }

  // The app's own Copy buttons write here too. What they wrote is noted, so it
  // does not come back as a find.
  const ours = {};
  function noteOwnCopies() {
    for (const name of ["write", "writeText"]) {
      ours[name] = async (...data) => {
        await Clipboard.prototype[name].apply(navigator.clipboard, data);
        check({quiet:true});
      };
      navigator.clipboard[name] = ours[name];
    }
  }

  const onFocus = () => check();

  function stop() {
    on = false;
    last = "";
    window.removeEventListener("focus", onFocus);
    for (const name of Object.keys(ours)) if (navigator.clipboard[name] === ours[name]) delete navigator.clipboard[name];
  }

  return {
    get on() { return on; },
    // Asks for permission and notes what is there now, without adding it.
    async start() {
      on = true;
      noteOwnCopies();
      window.addEventListener("focus", onFocus);
      await check({quiet:true});
      return on;
    },
    stop,
  };
}
