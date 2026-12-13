// Sorts a drop, a paste or a typed list into one entry for each picture.
// No network and no page state, like sources.js.
import { collection } from "./collections.js";
import { fileName, isImageHost, isImagePath, plan, proxied, publicPage, webUrl } from "./sources.js";

const MAX_TEXT = 100_000;
const PICTURE_FILE = /\.(?:png|jpe?g|webp|gif|bmp|tiff?|svg|avif|heic|heif)$/i;

const unique = values => [...new Set(values.filter(Boolean))];
const isPicture = file => /^image\//i.test(file.type) || PICTURE_FILE.test(file.name);

// One collection beats the pictures around it: a board's tile carries its
// covers. A held file means the picture itself was dragged.
const wantsCollection = ({files, links}) => !files.length && links.some(collection);

// Whether the Inbox should take this rather than the editor.
export function isBatch({files, pictures, links}) {
  if (files.length) return files.length > 1;
  if (wantsCollection({files, links})) return true;
  if (pictures.length) return pictures.length > 1 && !links.length;
  return links.length > 1;
}

// The same picture in another size, or behind another query, is still the
// same picture on hosts whose address scheme is known.
export function pictureKey(raw) {
  if (!/^https?:/i.test(raw)) return "";
  const url = new URL(raw);
  const pin = url.hostname === "i.pinimg.com" && url.pathname.match(/^\/[^/]+\/(.+)$/)?.[1];
  if (pin) return `pinimg:${pin}`;
  if (url.hostname === "cdn.cosmos.so") return `cosmos-image:${url.pathname}`;
  url.hash = "";
  return url.href;
}

const pageKey = url => {
  const page = publicPage(url);
  return page && `${page.site}:${page.id}`;
};

const shownSource = url => /^https?:/i.test(url ?? "") ? url : "";

function fileEntry(file) {
  return {
    keys:[`file:${file.name}:${file.size}:${file.lastModified}`],
    name:file.name || "picture", label:"", source:"", steps:plan({file, pictures:[], links:[]}),
  };
}

// One picture, with every address that came along with it.
function pictureEntry({file = null, pictures, links}) {
  const steps = plan({file, pictures, links});
  if (!steps.length) return null;
  const page = links.map(publicPage).find(Boolean);
  const first = steps.find(step => step.url)?.url;
  return {
    keys:unique([...links.map(pageKey), ...pictures.slice(0, 1).flat().map(pictureKey), ...pictures.length || file ? [] : links.map(pictureKey)]),
    name:page ? `${page.site}-${page.id}` : file?.name || (first ? fileName(first) : "picture"),
    label:"", source:shownSource(links[0] ?? pictures[0]?.[0]), steps,
  };
}

// {entries, collections, skipped}. An entry is what the queue needs to fetch
// one picture: `keys` say when two are the same, `steps` are for resolve.js.
export function entries({files, pictures, links}) {
  if (files.length > 1) {
    const usable = files.filter(isPicture);
    return {entries:usable.map(fileEntry), collections:[], skipped:files.length - usable.length};
  }
  const [file] = files;
  if (file && !pictures.length && !links.length) {
    return isPicture(file) ? {entries:[fileEntry(file)], collections:[], skipped:0} : {entries:[], collections:[], skipped:1};
  }
  if (!wantsCollection({files, links})) {
    if (pictures.length > 1 && !links.length && !file) {
      return {entries:pictures.map(urls => pictureEntry({pictures:[urls], links:[]})), collections:[], skipped:0};
    }
    if (file || pictures.length) return {entries:[pictureEntry({file, pictures, links})].filter(Boolean), collections:[], skipped:0};
  }
  const wanted = new Map();
  for (const where of links.map(collection).filter(Boolean)) wanted.set(`${where.site}/${where.user}/${where.slug}`.toLowerCase(), where);
  const single = links.filter(url => !collection(url));
  return {
    entries:single.map(url => pictureEntry({pictures:[], links:[url]})).filter(Boolean),
    collections:[...wanted.values()], skipped:0,
  };
}

// Entries for what a board or cluster lists.
export function listedEntries({items}) {
  return items.map(({key, name, label, url}) => ({
    keys:unique([key, pictureKey(url)]), name, label, source:url,
    steps:plan({file:null, pictures:[[url]], links:[]}).map(step => ({...step, name})),
  }));
}

// Addresses in a typed or pasted list, one a line or separated by spaces or
// commas. Commas inside an address stay. "cosmos.so/a/b" counts as well.
export function typedLinks(text) {
  const words = (text ?? "").slice(0, MAX_TEXT).split(/\s+|,(?=https?:\/\/)/i).map(word => word.replace(/^[<("']+|[>)"',;]+$/g, ""));
  return unique(words.map(word => webUrl(/^(?:[a-z0-9-]+\.)+[a-z]{2,}\/\S/i.test(word) ? `https://${word}` : word)));
}

// For the clipboard option, which reads without being pasted to. Returns links
// only when the whole text is links to pictures, and [] for everything else.
export function copiedLinks(text) {
  const words = (text ?? "").trim().split(/\s+/);
  if (!words[0] || text.length > MAX_TEXT) return [];
  const known = raw => {
    const url = webUrl(raw);
    if (!/^https?:/i.test(url)) return false;
    return Boolean(publicPage(url) || collection(url) || isImageHost(url) || (isImagePath(url) && proxied(url)));
  };
  return words.every(known) ? unique(words.map(webUrl)) : [];
}

// Reads other sites only directly, never through the shared image proxy.
export function direct(entry) {
  const own = step => !step.url || isImageHost(step.url);
  return {...entry, steps:entry.steps.map(step => own(step) ? step : {...step, kind:"lookup"})};
}
