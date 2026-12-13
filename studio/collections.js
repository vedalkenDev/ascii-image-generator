// Public boards and clusters: recognising their addresses and reading the
// answers about them. No network and no page state, like sources.js.
// The answers come from other sites, so every field is checked and nothing in
// them is ever run.
import { isImageHost } from "./sources.js";

const MAX_LISTED = 200;
const MAX_LABEL = 140;
const MAX_NODES = 200_000;
const MAX_PARTS = 64;

// First path segments that are site pages, not people.
const PAGES = {
  pinterest: new Set(["pin", "ideas", "search", "today", "business", "settings", "categories", "topics", "login", "about", "help", "news", "videos", "shopping", "explore", "resource", "secure", "oauth", "password", "discover"]),
  cosmos: new Set(["e", "explore", "legal", "brand", "discover", "home", "about", "settings", "login", "signup", "search", "api", "blog", "careers", "pricing", "download", "help", "premium", "notifications", "messages"]),
};

// {site, user, slug} for the address of a public board or cluster, or null.
// Only these parts reach another service, never the rest of the address.
export function collection(raw) {
  if (!/^https?:/i.test(raw)) return null;
  const {hostname, pathname} = new URL(raw);
  const site = /^(?:[\w-]+\.)*pinterest\.(?:com|info|[a-z]{2}|com?\.[a-z]{2})$/.test(hostname) ? "pinterest"
    : /^(?:www\.)?cosmos\.so$/.test(hostname) ? "cosmos" : "";
  const [, user, slug] = pathname.match(/^\/([^/]{1,100})\/([^/]{1,200})\/?$/) ?? [];
  // Pinterest's own tabs on a profile start with an underscore.
  if (!site || !user || PAGES[site].has(user.toLowerCase()) || slug.startsWith("_")) return null;
  return {site, user, slug};
}

const plain = slug => { try { return decodeURIComponent(slug); } catch { return slug; } };

const ENTITIES = {amp:"&", lt:"<", gt:">", quot:'"', apos:"'", nbsp:" "};

// Captions arrive with entities and highlight tags. The result is shown as
// text, so this is about reading well, not about safety.
function label(raw) {
  if (typeof raw !== "string") return "";
  const text = raw.slice(0, 2000)
    .replace(/<\/?[a-z][^<>]*>/gi, "")
    .replace(/&(?:#(\d{1,7})|#x([\da-f]{1,6})|(\w{2,6}));/gi, (whole, ten, hex, name) => {
      const code = ten ? Number(ten) : parseInt(hex, 16);
      if (name) return ENTITIES[name.toLowerCase()] ?? whole;
      return code > 31 && code < 0x110000 ? String.fromCodePoint(code) : " ";
    })
    .replace(/\s+/g, " ").trim();
  return text.length > MAX_LABEL ? `${text.slice(0, MAX_LABEL - 1).trimEnd()}…` : text;
}

const count = value => Number.isSafeInteger(value) && value >= 0 ? value : null;

// `total` is what the site says the collection holds, or null when it does
// not say. `skipped` counts listed items with no usable picture.
function listing(title, items, listed, total) {
  const found = new Map();
  for (const item of items) if (item && !found.has(item.key)) found.set(item.key, item);
  const kept = [...found.values()].slice(0, MAX_LISTED);
  return {title, items:kept, skipped:Math.max(0, listed - found.size), total};
}

// Pinterest's widget answer. null when it is not a board.
export function boardPins(answer) {
  const {board, pins} = answer?.data ?? {};
  if (!board || !Array.isArray(pins)) return null;
  const items = pins.map(pin => {
    const id = String(pin?.id ?? "");
    const sizes = Object.values(pin?.images ?? {}).filter(size => typeof size?.url === "string" && isImageHost(size.url));
    const widest = sizes.sort((a, b) => (Number(b.width) || 0) - (Number(a.width) || 0))[0];
    if (!/^\d{1,24}$/.test(id) || !widest) return null;
    return {key:`pinterest:${id}`, name:`pinterest-${id}`, label:label(pin.description), url:widest.url};
  });
  return listing(label(board.name), items, pins.length, count(board.pin_count));
}

// The values a Cosmos page hands to its own scripts. They are JSON except for
// a bare `undefined`, which becomes null here. Brackets count only outside
// strings, so a caption cannot end a value early, and a value that never closes
// ends with its script, so it cannot swallow the ones after it.
function* pushed(html) {
  let at = 0;
  for (let part = 0; part < MAX_PARTS; part++) {
    const marker = html.indexOf("ApolloSSRDataTransport", at);
    const call = marker < 0 ? -1 : html.indexOf(".push(", marker);
    if (call < 0) return;
    const close = html.indexOf("</script", call), limit = close < 0 ? html.length : close;
    const pieces = [];
    let from = call + 6, depth = 0, quoted = false, end = 0;
    for (let i = from; i < limit && !end; i++) {
      const c = html[i];
      if (quoted) {
        if (c === "\\") i += 1;
        else if (c === '"') quoted = false;
      } else if (c === '"') quoted = true;
      else if (c === "{" || c === "[") depth += 1;
      else if (c === "}" || c === "]") {
        depth -= 1;
        if (depth <= 0) end = i + 1;
      } else if (c === "u" && html.startsWith("undefined", i)) {
        pieces.push(html.slice(from, i), "null");
        i += 8;
        from = i + 1;
      }
    }
    at = end || limit;
    if (!end) continue;
    pieces.push(html.slice(from, end));
    let value;
    try { value = JSON.parse(pieces.join("")); } catch { continue; }
    if (value && typeof value === "object") yield value;
  }
}

function* objects(root) {
  const stack = [root];
  for (let seen = 0; stack.length && seen < MAX_NODES; seen++) {
    const node = stack.pop();
    yield node;
    for (const value of Object.values(node)) if (value && typeof value === "object") stack.push(value);
  }
}

function element(tile) {
  const id = String(tile?.id ?? "");
  const media = tile?.media;
  // A video's own address is not a picture, but its still frame is.
  const url = [media?.url, media?.thumbnail?.url].find(value => typeof value === "string" && isImageHost(value) && !/\.(?:mp4|webm|mov|m3u8)(?:$|\?)/i.test(value));
  const shown = (tile?.contentAccessibility ?? "ACCESSIBLE") === "ACCESSIBLE" && !tile?.hasIllegalReports;
  if (!/^\d{1,24}$/.test(id) || !url || !shown) return null;
  const caption = tile.generatedCaption;
  return {key:`cosmos:${id}`, name:`cosmos-${id}`, label:label(typeof caption === "string" ? caption : caption?.text), url};
}

// The first page of a cluster, out of the HTML of its public page. The page
// also carries avatars and covers of other clusters, so only the cluster's own
// list counts. null when the page holds no such list.
export function clusterPictures(html, {slug}) {
  const same = plain(slug).toLowerCase();
  const tiles = new Map();
  let total = null, title = "", found = false;
  for (const value of pushed(html)) {
    for (const node of objects(value)) {
      if (node.__typename === "Cluster" && !title && String(node.slug).toLowerCase() === same) title = label(node.name);
      const list = node.clusterConnections;
      if (!Array.isArray(list?.items)) continue;
      found = true;
      total = count(list.meta?.count) ?? total;
      for (const entry of list.items) {
        const tile = entry?.element;
        if (tile && !tiles.get(String(tile.id))) tiles.set(String(tile.id), element(tile));
      }
    }
  }
  return found ? listing(title, [...tiles.values()], tiles.size, total) : null;
}

// What to tell the person about a collection that was read. It never claims
// more than the site listed.
export function summary({site, slug}, {title, items, skipped, total}) {
  const name = (title || plain(slug)).replace(/[.\s]+$/, "");
  const held = items.length + skipped;
  const limit = {
    pinterest:"Pinterest shared part of this board.",
    cosmos:"Cosmos shared the first page.",
  }[site];
  const missing = total !== null && total > held;
  const parts = [total === null || total < held ? `${items.length} listed in ${name}.` : `${items.length} of ${total} from ${name}.`];
  if (skipped) parts.push(`${skipped} had no picture to read.`);
  if (missing) parts.push(`${limit} Paste links for the rest.`);
  else if (total === null) parts.push("There may be more.");
  return {text:parts.join(" "), partial:missing || total === null || skipped > 0};
}
