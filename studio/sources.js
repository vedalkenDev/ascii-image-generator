// What a drop or paste could be, and the order worth trying.
// No network and no page state: everything here runs under `node --test`.

const MAX_PICTURES = 3;
const MAX_STEPS = 16;
const MAX_COPIED = 200;
const MAX_TEXT = 100_000;
const IMAGE_PATH = /\.(?:png|jpe?g|webp|gif|bmp|tiff?|svg|avif)$/i;

// An address a fetch could use, exactly as supplied, or "" for anything else.
export function webUrl(raw) {
  const text = (raw ?? "").trim();
  if (/^data:image\//i.test(text) || /^blob:/i.test(text)) return text;
  const url = text.startsWith("//") ? `https:${text}` : text;
  return /^https?:\/\//i.test(url) && URL.canParse(url) ? url : "";
}

const unique = values => [...new Set(values.filter(Boolean))];

// The widest entry. Addresses can hold commas, so entries are found by their
// width or density instead of being split.
export function largest(srcset) {
  let best = "", size = 0;
  for (const [, url, number] of (srcset ?? "").matchAll(/(\S*[^,\s])\s+([\d.]+)[wx](?=\s*(?:,|$))/g)) {
    if (Number(number) > size) [best, size] = [url.replace(/^,+/, ""), Number(number)];
  }
  return best;
}

export function pictureUrls(img) {
  const value = name => webUrl(img.getAttribute(name));
  return unique([value("data-pin-media"), webUrl(largest(img.getAttribute("srcset"))), value("data-src"), value("src")]);
}

// Avatars and icons that come along with a copied stretch of a page.
export function tiny(img) {
  const declared = ["width", "height"].map(name => Number(img.getAttribute(name))).filter(size => size > 0);
  const size = /^https?:\/\/i\.pinimg\.com\/(\d+)x/i.exec(img.getAttribute("src") ?? "")?.[1];
  return declared.some(side => side < 48) || Number(size ?? 100) < 100;
}

export function pageLinks(list, mozilla, plain) {
  const lines = text => (text ?? "").split(/\r?\n/).map(line => line.trim()).filter(Boolean);
  // Comment lines and text/x-moz-url titles are not addresses, so they drop out.
  const links = [...lines(list), ...lines(mozilla)];
  // Copied prose is not an import, even when it holds an address.
  const words = plain?.length > MAX_TEXT ? [] : (plain ?? "").split(/\s+/).filter(Boolean);
  if (words.every(webUrl)) links.push(...words);
  return unique(links.map(webUrl));
}

// Must run inside the event: the browser empties the transfer afterwards.
export function readTransfer(data) {
  if (!data) return {file:null, files:[], pictures:[], links:[]};
  const text = type => { try { return data.getData(type); } catch { return ""; } };
  let files = [...data.files ?? []];
  if (!files.length) files = [...data.items ?? []].filter(entry => entry.kind === "file").map(entry => entry.getAsFile()).filter(Boolean);
  const html = text("text/html");
  // A parsed document is inert: it runs no scripts and loads no images.
  const images = html ? [...new DOMParser().parseFromString(html, "text/html").images] : [];
  const large = images.filter(img => !tiny(img));
  return {
    file: files[0] ?? null,
    files,
    pictures: (large.length ? large : images).map(pictureUrls).filter(urls => urls.length).slice(0, MAX_COPIED),
    links: pageLinks(text("text/uri-list"), text("text/x-moz-url"), text("text/plain")),
  };
}

// Other sizes of a picture on image hosts whose address scheme is known,
// largest first.
export function renditions(raw) {
  const none = {better:[], smaller:[]};
  if (!/^https?:/i.test(raw)) return none;
  const url = new URL(raw);
  if (url.hostname === "i.pinimg.com") {
    const match = url.pathname.match(/^\/(originals|(\d+)x\d*(?:_RS)?)\/((?:[0-9a-f]{2}\/){3}[0-9a-f]+\.\w+)$/i);
    if (!match) return none;
    const width = match[2] ? Number(match[2]) : Infinity;
    const sizes = [["originals", Infinity], ["1200x", 1200], ["736x", 736]];
    const at = keep => sizes.filter(([, size]) => keep(size)).map(([name]) => `https://i.pinimg.com/${name}/${match[3]}`);
    return {better:at(size => size > width), smaller:at(size => size < width)};
  }
  if (url.hostname === "cdn.cosmos.so") {
    const resized = url.searchParams.has("w") || url.searchParams.has("format");
    url.searchParams.delete("w");
    url.searchParams.delete("format");
    const full = url.href;
    url.searchParams.set("format", "webp");
    url.searchParams.set("w", "2048");
    return resized ? {better:[full, url.href], smaller:[]} : {better:[], smaller:[url.href]};
  }
  return none;
}

const PINTEREST = /^(?:[\w-]+\.)*pinterest\.(?:com|info|[a-z]{2}|com?\.[a-z]{2})$/;
const COSMOS = /^(?:www\.)?cosmos\.so$/;
export const SITES = [PINTEREST, COSMOS];

// The address of a picture on Pinterest's or Cosmos's own image host, or "" for
// anything else. The bookmark in picker.js carries this function as source
// text, so it can use nothing outside itself.
export function sitePicture(raw) {
  if (!URL.canParse(raw)) return "";
  const {protocol, hostname, port, username, password, href} = new URL(raw);
  const known = hostname === "i.pinimg.com" || hostname === "cdn.cosmos.so";
  return known && protocol === "https:" && !port && !username && !password ? href : "";
}

// Public pages whose main picture can be looked up. Only the id is kept, so
// nothing else in a pasted address reaches another service.
export function publicPage(raw) {
  if (!/^https?:/i.test(raw)) return null;
  const {hostname, pathname} = new URL(raw);
  if (PINTEREST.test(hostname)) {
    const id = pathname.match(/^\/pin\/(?:[^/]*--)?(\d{1,24})\/?$/)?.[1];
    return id ? {site:"pinterest", id} : null;
  }
  if (COSMOS.test(hostname)) {
    const id = pathname.match(/^\/e\/(\d{1,24})(?:\/(?:canvas|similar))?\/?$/)?.[1];
    return id ? {site:"cosmos", id} : null;
  }
  return null;
}

// The order to try: a better copy of the supplied picture, what was supplied,
// then weaker sources. `lookup` marks an address that may not be a picture.
export function plan({file, pictures, links}) {
  const steps = [], seen = new Set();
  const add = (kind, step) => {
    const key = step.url ?? step.file ?? `${step.page.site} ${step.page.id}`;
    if (seen.has(key)) return;
    seen.add(key);
    steps.push({kind, ...step});
  };
  const picture = (urls, held) => {
    const sizes = urls.map(renditions);
    for (const {better} of sizes) {
      // Past a size the page already supplied, the rest are not upgrades.
      const known = better.findIndex(url => urls.includes(url));
      for (const url of known < 0 ? better : better.slice(0, known)) add("upgrade", {url});
    }
    if (held) add("supplied", {file:held});
    for (const url of urls) add("supplied", {url});
    for (const url of sizes.flatMap(size => size.smaller)) add("fallback", {url});
  };
  picture(pictures[0] ?? [], file);
  for (const urls of pictures.slice(1, MAX_PICTURES)) picture(urls);
  const direct = links.filter(url => !/^https?:/i.test(url) || isImagePath(url) || isImageHost(url));
  for (const url of direct) picture([url]);
  for (const url of links) {
    const page = publicPage(url);
    if (page) add("page", {page});
  }
  if (!steps.length && links.length) add("lookup", {url:links[0]});
  return steps.slice(0, MAX_STEPS);
}

// The picture in a page lookup's answer, tried like a supplied one and named
// after the page.
export function pagePlan({site, id}, url) {
  return plan({file:null, pictures:[[url]], links:[]}).map(step => ({...step, name:`${site}-${id}`}));
}

export function isImagePath(url) {
  return IMAGE_PATH.test(new URL(url).pathname);
}

export function isImageHost(url) {
  return /^https?:\/\/(?:i\.pinimg\.com|cdn\.cosmos\.so)\//i.test(url);
}

// The shared image proxy, for a public picture whose site blocks other pages
// from reading it. "" when the address is private or could carry access.
export function proxied(raw, {convert = false} = {}) {
  if (!/^https?:/i.test(raw)) return "";
  const url = new URL(raw);
  const host = url.hostname;
  const named = /^[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z][a-z0-9-]+$/.test(host);
  const local = /(?:^|\.)(?:localhost|local|internal|intranet|lan|home|corp|test|arpa)$/.test(host);
  if (!named || local || url.port || url.username || url.password) return "";
  const guarded = name => /token|signature|secret|passw|session|credential|policy|expires|auth/i.test(name)
    || /(?:^|[-_])(?:sig|key|hmac|jwt)(?:[-_]|$)/i.test(name);
  if ([...url.searchParams.keys()].some(guarded)) return "";
  url.hash = "";
  return `https://wsrv.nl/?url=${encodeURIComponent(url.href)}${convert ? "&output=png" : ""}`;
}

export function fileName(raw) {
  if (!/^https?:/i.test(raw)) return "dropped image";
  const {hostname, pathname} = new URL(raw);
  if (hostname === "cdn.cosmos.so") return "cosmos image"; // Its paths are bare ids.
  const tail = pathname.split("/").pop();
  try { return decodeURIComponent(tail) || "web image"; } catch { return tail; }
}
