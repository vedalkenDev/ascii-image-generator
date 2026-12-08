// Send to ASCII: background.
//
// Takes an image the person chose (context menu or pick mode), reads its
// bytes, keeps them in one durable pending slot, and hands them to the
// generator tab through bridge.js. The slot is cleared only when the
// generator acknowledges that exact transfer.
//
// The build prepends `const CONFIG = { generator, test }`.

const api = globalThis.browser ?? globalThis.chrome;

const GENERATOR = CONFIG.generator;
const GENERATOR_MATCH = GENERATOR + "*";
const MAX_BYTES = 25 * 1024 * 1024;
const MAX_DATA_URL = Math.ceil((MAX_BYTES * 4) / 3) + 256;
const MAX_CANDIDATES = 8;
const FETCH_TIMEOUT_MS = 20000;
const PENDING_TTL_MS = 10 * 60 * 1000;
const ACCEPT = "image/webp,image/png,image/jpeg,image/gif,image/svg+xml;q=0.9,image/*;q=0.5";

// ---------------------------------------------------------------- status

// The popup and badge read one small record of the latest transfer.
async function setStatus(status) {
  const record = { ...status, at: Date.now() };
  await api.storage.session.set({ status: record });
  const badge = { pending: ["…", "#c18d5d"], error: ["!", "#d96350"] }[status.state];
  await api.action.setBadgeText({ text: badge ? badge[0] : "" });
  if (badge) await api.action.setBadgeBackgroundColor({ color: badge[1] });
  return record;
}

async function getStatus() {
  const { status } = await api.storage.session.get("status");
  return status ?? { state: "idle" };
}

// ---------------------------------------------------------------- pending slot

function openDb() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open("send-to-ascii", 1);
    req.onupgradeneeded = () => req.result.createObjectStore("pending");
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

async function slot(mode, fn) {
  const db = await openDb();
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction("pending", mode);
      const req = fn(tx.objectStore("pending"));
      tx.oncomplete = () => resolve(req?.result);
      tx.onerror = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}

const putPending = (transfer) => slot("readwrite", (s) => s.put(transfer, "slot"));
const readPending = () => slot("readonly", (s) => s.get("slot"));
const clearPending = () => slot("readwrite", (s) => s.delete("slot"));

async function clearPendingIf(id) {
  const current = await readPending();
  if (current?.id === id) await clearPending();
  return current?.id === id;
}

// ---------------------------------------------------------------- bytes

function toBase64(buffer) {
  const bytes = new Uint8Array(buffer);
  if (typeof bytes.toBase64 === "function") return bytes.toBase64();
  let out = "";
  for (let i = 0; i < bytes.length; i += 0x8000) {
    out += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
  }
  return btoa(out);
}

function fromBase64(text) {
  if (typeof Uint8Array.fromBase64 === "function") return Uint8Array.fromBase64(text);
  const bin = atob(text);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

// What the bytes are, from their first bytes, never from a header.
function sniff(buffer) {
  const b = new Uint8Array(buffer, 0, Math.min(buffer.byteLength, 4096));
  const at = (i, ...xs) => xs.every((x, k) => b[i + k] === x);
  const ascii = (i, s) => [...s].every((c, k) => b[i + k] === c.charCodeAt(0));
  if (at(0, 0x89, 0x50, 0x4e, 0x47)) return "png";
  if (at(0, 0xff, 0xd8, 0xff)) return "jpeg";
  if (ascii(0, "GIF8")) return "gif";
  if (ascii(0, "RIFF") && ascii(8, "WEBP")) return "webp";
  if (ascii(0, "BM")) return "bmp";
  if (at(0, 0x49, 0x49, 0x2a, 0x00) || at(0, 0x4d, 0x4d, 0x00, 0x2a)) return "tiff";
  if (ascii(4, "ftypavif") || ascii(4, "ftypavis")) return "avif";
  if (ascii(4, "ftyphei") || ascii(4, "ftypmif1")) return "heic";
  const head = new TextDecoder().decode(b).replace(/^﻿/, "").trimStart().toLowerCase();
  if (head.startsWith("<!doctype html") || head.startsWith("<html")) return "html";
  if ((head.startsWith("<?xml") || head.startsWith("<svg") || head.startsWith("<!--")) && head.includes("<svg")) {
    return "svg";
  }
  return null;
}

const UNSUPPORTED = {
  avif: "That image is AVIF, which the generator cannot decode yet.",
  heic: "That image is HEIC, which the generator cannot decode.",
  html: "That address returned a web page, not an image.",
};

class Refused extends Error {
  constructor(message, extra = {}) {
    super(message);
    Object.assign(this, extra);
  }
}

function checkBytes(buffer) {
  if (buffer.byteLength === 0) throw new Refused("The image came back empty.");
  if (buffer.byteLength > MAX_BYTES) throw new Refused(tooLarge(buffer.byteLength));
  const kind = sniff(buffer);
  if (!kind) throw new Refused("That address did not return an image.");
  if (UNSUPPORTED[kind]) throw new Refused(UNSUPPORTED[kind]);
  return kind;
}

function tooLarge(n) {
  return `That image is ${Math.ceil(n / 1048576)} MB. The generator takes up to ${MAX_BYTES / 1048576} MB.`;
}

// ---------------------------------------------------------------- sources

function parseUrl(text) {
  try {
    return new URL(text);
  } catch {
    return null;
  }
}

// Addresses on this machine or the local network are only read when the
// page the person picked from lives there too.
function isPrivateHost(host) {
  const h = host.replace(/^\[|\]$/g, "").toLowerCase();
  if (h === "localhost" || h.endsWith(".localhost") || h.endsWith(".local")) return true;
  if (h.includes(":")) return h === "::1" || /^f[cd]/.test(h) || h.startsWith("fe80:");
  const m = h.match(/^(\d+)\.(\d+)\.(\d+)\.(\d+)$/);
  if (!m) return false;
  const [a, b] = [Number(m[1]), Number(m[2])];
  return a === 10 || a === 127 || a === 0 || (a === 169 && b === 254) || (a === 172 && b >= 16 && b <= 31) || (a === 192 && b === 168);
}

// Keeps only addresses worth reading: http(s) and inline data images.
function cleanCandidates(raw, pageUrl) {
  const page = parseUrl(pageUrl ?? "");
  const seen = new Set();
  const out = [];
  for (const item of Array.isArray(raw) ? raw : []) {
    if (typeof item !== "string" || out.length >= MAX_CANDIDATES) continue;
    if (item.startsWith("data:")) {
      if (item.length <= MAX_DATA_URL && /^data:image\/[\w.+-]+[;,]/i.test(item) && !seen.has(item)) {
        seen.add(item);
        out.push(item);
      }
      continue;
    }
    const url = parseUrl(item);
    if (!url || (url.protocol !== "https:" && url.protocol !== "http:")) continue;
    if (url.username || url.password) continue;
    if (isPrivateHost(url.hostname) && url.hostname !== page?.hostname) continue;
    url.hash = "";
    const href = url.href;
    if (!seen.has(href)) {
      seen.add(href);
      out.push(href);
    }
  }
  return out;
}

function decodeDataUrl(text) {
  const comma = text.indexOf(",");
  const meta = text.slice(5, comma);
  const body = text.slice(comma + 1);
  if (/;base64$/i.test(meta)) return fromBase64(body.replace(/\s+/g, "")).buffer;
  return new TextEncoder().encode(decodeURIComponent(body)).buffer;
}

let inflight = null; // AbortController of the transfer being read

async function fetchBytes(href, signal) {
  const timeout = AbortSignal.timeout(FETCH_TIMEOUT_MS);
  const response = await fetch(href, {
    credentials: "omit",
    referrerPolicy: "no-referrer",
    headers: { Accept: ACCEPT },
    signal: AbortSignal.any([signal, timeout]),
  });
  if (!response.ok) throw new Refused(`The site answered ${response.status} for that image.`, { status: response.status });
  const declared = Number(response.headers.get("content-length"));
  if (declared > MAX_BYTES) throw new Refused(tooLarge(declared));
  const reader = response.body.getReader();
  const chunks = [];
  let total = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    total += value.byteLength;
    if (total > MAX_BYTES) {
      reader.cancel();
      throw new Refused(tooLarge(total));
    }
    chunks.push(value);
  }
  const out = new Uint8Array(total);
  let at = 0;
  for (const c of chunks) {
    out.set(c, at);
    at += c.byteLength;
  }
  return out.buffer;
}

function nameFrom(href, kind) {
  if (!href || href.startsWith("data:")) return `image.${kind ?? "png"}`;
  const last = (parseUrl(href)?.pathname ?? "").split("/").filter(Boolean).pop() ?? "";
  let name = "";
  try {
    name = decodeURIComponent(last);
  } catch {
    name = last;
  }
  name = name.replace(/[\u0000-\u001f<>"`]/g, "").slice(0, 80);
  if (!name) return `image.${kind ?? "png"}`;
  return /\.[a-z0-9]{2,5}$/i.test(name) || !kind ? name : `${name}.${kind}`;
}

// Tries each address in order. Returns the first that is a usable image, or
// throws the most telling reason and every host that refused to answer.
async function readFirst(candidates, signal) {
  let reason = null;
  const blocked = new Set();
  for (const href of candidates) {
    if (signal.aborted) throw new Refused("Cancelled.");
    try {
      const buffer = href.startsWith("data:") ? decodeDataUrl(href) : await fetchBytes(href, signal);
      const kind = checkBytes(buffer);
      return { buffer, kind, href };
    } catch (e) {
      if (signal.aborted) throw new Refused("Cancelled.");
      if (e instanceof Refused) {
        reason ??= e;
        if (e.status === 401 || e.status === 403) blocked.add(parseUrl(href)?.host);
      } else {
        // A network or CORS failure: the site did not let the extension read it.
        const host = parseUrl(href)?.host;
        if (host) blocked.add(host);
      }
    }
  }
  const error = reason ?? new Refused("The site did not let the extension read that image.");
  error.blocked = [...blocked].filter(Boolean);
  throw error;
}

// The last resort: what is on screen inside the picked element's box.
async function captureRegion(tab, rect, viewport) {
  const dataUrl = await api.tabs.captureVisibleTab(tab.windowId, { format: "png" });
  const shot = await createImageBitmap(await (await fetch(dataUrl)).blob());
  const scale = shot.width / Math.max(1, viewport.width);
  const sx = Math.max(0, Math.round(rect.x * scale));
  const sy = Math.max(0, Math.round(rect.y * scale));
  const sw = Math.min(shot.width - sx, Math.round(rect.width * scale));
  const sh = Math.min(shot.height - sy, Math.round(rect.height * scale));
  if (sw < 4 || sh < 4) throw new Refused("The picked image is not on screen.");
  const canvas = new OffscreenCanvas(sw, sh);
  canvas.getContext("2d").drawImage(shot, sx, sy, sw, sh, 0, 0, sw, sh);
  const blob = await canvas.convertToBlob({ type: "image/png" });
  return blob.arrayBuffer();
}

// ---------------------------------------------------------------- generator tab

async function generatorTab(source) {
  const tabs = await api.tabs.query({ url: GENERATOR_MATCH });
  if (tabs.length === 0) return null;
  const score = (t) => (t.windowId === source?.windowId ? 2e13 : 0) + (t.lastAccessed ?? 0);
  return tabs.sort((a, b) => score(b) - score(a))[0];
}

// Brings the generator forward and makes sure its bridge pulls the slot.
async function wakeGenerator(source) {
  const tab = await generatorTab(source);
  if (!tab) {
    const opened = await api.tabs.create({
      url: GENERATOR,
      ...(source?.id != null ? { index: source.index + 1, openerTabId: source.id, windowId: source.windowId } : {}),
    });
    return { tabId: opened.id, opened: true };
  }
  await api.tabs.update(tab.id, { active: true });
  await api.windows.update(tab.windowId, { focused: true }).catch(() => {});
  try {
    await api.tabs.sendMessage(tab.id, { type: "poke" });
  } catch {
    // The bridge is missing (tab predates the install, or is reloading).
    await api.scripting.executeScript({ target: { tabId: tab.id }, files: ["bridge.js"] }).catch(() => {});
  }
  return { tabId: tab.id, opened: false };
}

// ---------------------------------------------------------------- transfer

// One picked image, from addresses to a queued transfer.
async function send(tab, pick) {
  inflight?.abort();
  const controller = new AbortController();
  inflight = controller;
  const candidates = cleanCandidates(pick.candidates, tab?.url);
  const label = pick.name || nameFrom(candidates[0]);
  await setStatus({ state: "pending", stage: "reading", name: label });
  try {
    let result;
    try {
      if (candidates.length === 0) throw new Refused("There is no readable image address there.");
      result = await readFirst(candidates, controller.signal);
    } catch (e) {
      if (controller.signal.aborted || !pick.rect || !tab) throw e;
      // The original was not readable; send what is on screen, and say so.
      const buffer = await captureRegion(tab, pick.rect, pick.viewport).catch(() => {
        throw e;
      });
      result = { buffer, kind: "png", href: null, capture: true, blocked: e.blocked ?? [], reason: e.message };
    }
    if (controller.signal.aborted) throw new Refused("Cancelled.");
    const name = result.capture
      ? `${stem(label)} (screen).png`
      : result.href.startsWith("data:") && pick.name
        ? `${stem(pick.name)}.${result.kind}`
        : nameFrom(result.href, result.kind);
    const transfer = {
      id: crypto.randomUUID(),
      name,
      bytes: result.buffer,
      size: result.buffer.byteLength,
      capture: !!result.capture,
      at: Date.now(),
    };
    await putPending(transfer);
    await setStatus({
      state: "pending",
      stage: "delivering",
      id: transfer.id,
      name,
      size: transfer.size,
      capture: transfer.capture,
      label,
      blocked: result.blocked ?? [],
      retry: result.capture ? retryable(candidates) : null,
    });
    const woke = await wakeGenerator(tab);
    return { ok: true, name, capture: transfer.capture, opened: woke.opened };
  } catch (e) {
    const message = e instanceof Refused ? e.message : "Could not read that image.";
    if (message === "Cancelled.") return { ok: false, cancelled: true, error: message };
    const blocked = e.blocked ?? [];
    await setStatus({ state: "error", name: label, label, message, blocked, retry: retryable(candidates) });
    return { ok: false, error: message, blocked };
  } finally {
    if (inflight === controller) inflight = null;
  }
}

const stem = (name) => name.replace(/\.[a-z0-9]{2,5}$/i, "") || "image";
// Only real addresses are kept for a retry after access is granted.
const retryable = (candidates) => candidates.filter((c) => !c.startsWith("data:"));

async function cancel() {
  inflight?.abort();
  inflight = null;
  await clearPending();
  return setStatus({ state: "idle", message: "Cancelled." });
}

// ---------------------------------------------------------------- in-page helpers

async function injectUi(tabId, frameId) {
  const target = frameId ? { tabId, frameIds: [frameId] } : { tabId };
  await api.scripting.executeScript({ target, files: ["picker.js"] });
  return target;
}

async function startPick(tab) {
  if (!tab?.id) return { ok: false, error: "No page to pick from." };
  try {
    const target = await injectUi(tab.id);
    await api.scripting.executeScript({ target, func: () => globalThis.__sendToAscii.start() });
    return { ok: true };
  } catch {
    return { ok: false, error: "This page does not allow extensions. Try a regular web page." };
  }
}

async function fromContextMenu(info, tab) {
  let pick = { candidates: [info.srcUrl] };
  try {
    const target = await injectUi(tab.id, info.frameId);
    const [{ result }] = await api.scripting.executeScript({
      target,
      func: (src) => globalThis.__sendToAscii.describe(src),
      args: [info.srcUrl],
    });
    if (result?.candidates?.length) pick = result;
  } catch {
    // Restricted page: fall back to the address the browser reported.
  }
  // Frames other than the top one cannot be cropped from a tab capture.
  if (info.frameId) delete pick.rect;
  const result = await send(tab, pick);
  if (!result.ok && !result.cancelled) {
    await api.scripting
      .executeScript({
        target: { tabId: tab.id },
        func: (text) => globalThis.__sendToAscii?.toast(text, "error"),
        args: [result.error],
      })
      .catch(() => {});
  }
  return result;
}

// ---------------------------------------------------------------- messages

const fromGenerator = (sender) =>
  sender.id === api.runtime.id && sender.tab && sender.frameId === 0 && (sender.url ?? "").startsWith(GENERATOR);
const fromPopup = (sender) =>
  sender.id === api.runtime.id && !sender.tab && sender.url === api.runtime.getURL("popup.html");
const fromPicker = (sender) => sender.id === api.runtime.id && sender.tab?.id != null;

async function handle(message, sender) {
  const type = message && typeof message === "object" ? message.type : null;
  switch (type) {
    case "take": {
      if (!fromGenerator(sender)) return null;
      const t = await readPending();
      if (!t) return null;
      if (Date.now() - t.at > PENDING_TTL_MS) {
        await clearPending();
        await setStatus({ state: "error", name: t.name, message: "The transfer expired before the generator opened." });
        return null;
      }
      return { id: t.id, name: t.name, b64: toBase64(t.bytes) };
    }
    case "result": {
      if (!fromGenerator(sender) || typeof message.id !== "string") return null;
      const status = await getStatus();
      // A load timeout keeps the slot so a reload can still deliver it.
      if (message.keep) {
        if (status.id === message.id) {
          await setStatus({ ...status, state: "pending", stage: "waiting", message: String(message.error ?? "") });
        }
        return true;
      }
      if (!(await clearPendingIf(message.id))) return false;
      if (message.ok) {
        await setStatus({ ...status, state: "sent", stage: null, message: null });
      } else {
        await setStatus({ ...status, state: "error", stage: null, message: String(message.error ?? "The generator could not open it.").slice(0, 300) });
      }
      return true;
    }
    case "picked": {
      if (!fromPicker(sender)) return null;
      return send(sender.tab, {
        candidates: message.candidates,
        name: typeof message.name === "string" ? message.name.slice(0, 80) : "",
        rect: sender.frameId === 0 ? validRect(message.rect) : null,
        viewport: validViewport(message.viewport),
      });
    }
    case "start-pick": {
      if (!fromPopup(sender)) return null;
      const [tab] = await api.tabs.query({ active: true, currentWindow: true });
      return startPick(tab);
    }
    case "cancel":
      if (!fromPopup(sender) && !fromPicker(sender)) return null;
      return cancel();
    case "retry": {
      if (!fromPopup(sender)) return null;
      const status = await getStatus();
      if (!status.retry?.length) return { ok: false, error: "Nothing to retry." };
      return send(null, { candidates: status.retry, name: status.label ?? status.name });
    }
    case "open": {
      if (!fromPopup(sender)) return null;
      const [tab] = await api.tabs.query({ active: true, currentWindow: true });
      const existing = await generatorTab(tab);
      if (existing) {
        await api.tabs.update(existing.id, { active: true });
        await api.windows.update(existing.windowId, { focused: true }).catch(() => {});
      } else {
        await api.tabs.create({ url: GENERATOR });
      }
      return true;
    }
    case "status":
      if (!fromPopup(sender)) return null;
      return getStatus();
    default:
      return null;
  }
}

function validRect(r) {
  const ok = r && ["x", "y", "width", "height"].every((k) => Number.isFinite(r[k]));
  return ok && r.width > 0 && r.height > 0 ? { x: r.x, y: r.y, width: r.width, height: r.height } : null;
}

function validViewport(v) {
  return v && Number.isFinite(v.width) && v.width > 0 ? { width: v.width } : { width: 1 };
}

api.runtime.onMessage.addListener((message, sender, sendResponse) => {
  handle(message, sender).then(sendResponse, () => sendResponse(null));
  return true;
});

// ---------------------------------------------------------------- entry points

api.runtime.onInstalled.addListener(() => {
  api.contextMenus.removeAll(() => {
    api.contextMenus.create({ id: "send-image", title: "Send to ASCII", contexts: ["image"] });
    api.contextMenus.create({ id: "pick", title: "Pick an image to send to ASCII", contexts: ["page", "link", "frame"] });
  });
});

api.contextMenus.onClicked.addListener((info, tab) => {
  if (info.menuItemId === "send-image" && info.srcUrl) fromContextMenu(info, tab);
  if (info.menuItemId === "pick") startPick(tab);
});

api.commands.onCommand.addListener((command, tab) => {
  if (command !== "start-pick") return;
  if (tab) startPick(tab);
  else api.tabs.query({ active: true, currentWindow: true }).then(([t]) => startPick(t));
});

if (CONFIG.test) {
  // Test builds only: lets the automated suite drive the same entry points
  // a person reaches through browser chrome it cannot click.
  globalThis.__test = { handle, fromContextMenu, startPick, readPending, getStatus, cancel };
}
