// Turns the steps from sources.js into picture bytes.
// Who gets the bytes is up to the caller: a single import hands them to the
// editor, the Inbox keeps them. Both walk the same steps in the same order.
import { isImageHost, pagePlan, proxied, fileName } from "./sources.js";
import { boardPins, clusterPictures } from "./collections.js";

export const MAX_BYTES = 25 * 1024 * 1024;
const MAX_ANSWER = 4 * 1024 * 1024;
const IMAGE_MS = 12_000, ANSWER_MS = 10_000, UPGRADE_MS = 8_000;

// The public reader allows 20 pages a minute for each address on the internet.
const READER_TURNS = 18, READER_WINDOW_MS = 60_000;

export const BLOCKED = "That site does not let other pages read the picture.";

// An Error whose message is written for the person, not for a log.
export class Explained extends Error {}

// No cookies and no referrer. The size limit holds even when the server does
// not declare a length.
async function read(url, {signal, ms, max, headers}) {
  const tooLarge = () => max === MAX_BYTES ? new Explained("That picture is over 25 MB.") : new Error("answer too large");
  const response = await fetch(url, {
    mode:"cors", credentials:"omit", referrerPolicy:"no-referrer", headers,
    signal:AbortSignal.any([signal, AbortSignal.timeout(ms)]),
  });
  const declared = Number(response.headers.get("content-length"));
  if (!response.ok || declared > max) {
    await response.body?.cancel();
    throw response.ok ? tooLarge() : Object.assign(new Error(`HTTP ${response.status}`), {status:response.status});
  }
  const chunks = [], reader = response.body.getReader();
  for (let size = 0;;) {
    const {done, value} = await reader.read();
    if (done) break;
    size += value.length;
    if (size > max) {
      await reader.cancel();
      throw tooLarge();
    }
    chunks.push(value);
  }
  return new Blob(chunks, {type:response.headers.get("content-type") ?? ""});
}

async function readPicture(url, signal) {
  const blob = await read(url, {signal, ms:IMAGE_MS, max:MAX_BYTES});
  if (/^(?:text\/html|application\/(?:json|xhtml)|video\/|audio\/)/i.test(blob.type)) throw new Error("not a picture");
  if (!blob.size) throw new Error("empty");
  return blob;
}

// --- the public reader for Cosmos ---

const turns = [];

// Takes one of the reader's turns. With `wait` it holds the request back until
// the minute has room, so a long list of links finishes instead of failing.
async function readerTurn(signal, wait) {
  for (;;) {
    while (turns.length && Date.now() - turns[0] >= READER_WINDOW_MS) turns.shift();
    if (!wait || turns.length < READER_TURNS) return turns.push(Date.now());
    const ms = turns[0] + READER_WINDOW_MS - Date.now();
    await new Promise((resolve, reject) => {
      const stop = () => { clearTimeout(timer); reject(signal.reason); };
      const timer = setTimeout(() => { signal.removeEventListener("abort", stop); resolve(); }, ms);
      signal.addEventListener("abort", stop, {once:true});
    });
  }
}

// Cosmos does not let other pages read its HTML, so a public reader fetches
// the page and returns it.
async function cosmosPage(path, signal, wait) {
  signal.throwIfAborted();
  await readerTurn(signal, wait);
  try {
    const blob = await read(`https://r.jina.ai/https://www.cosmos.so/${path}`, {
      signal, ms:ANSWER_MS * 2, max:MAX_ANSWER, headers:{"X-Respond-With":"html"},
    });
    return await blob.text();
  } catch (error) {
    if (error.status === 429) throw new Explained("Too many Cosmos links in one minute. Wait a minute and try again.");
    throw error;
  }
}

// --- lookups ---

// Each lookup returns the address of the page's main picture. Both name the
// item by id alone, and only a picture on the site's own image host counts.
const lookups = {
  // Pinterest's public widget service. Its "not found" is final: a pin it does
  // not show publicly is not passed on to anyone else.
  async pinterest(id, signal) {
    const blob = await read(`https://widgets.pinterest.com/v3/pidgets/pins/info/?pin_ids=${id}`, {signal, ms:ANSWER_MS, max:MAX_ANSWER});
    const images = Object.values(JSON.parse(await blob.text()).data?.[0]?.images ?? {});
    return images.sort((a, b) => b.width - a.width)[0]?.url;
  },
  async cosmos(id, signal, wait) {
    const page = new DOMParser().parseFromString(await cosmosPage(`e/${id}`, signal, wait), "text/html");
    return page.querySelector('meta[property="og:image"]')?.content;
  },
};

export const SITE = {pinterest:"Pinterest", cosmos:"Cosmos"};

async function lookUp({site, id}, signal, wait) {
  const url = await lookups[site](id, signal, wait);
  if (!url || !isImageHost(url)) throw new Explained(`${SITE[site]} does not show that picture publicly.`);
  return url;
}

const collections = {
  async pinterest({user, slug}, signal) {
    const blob = await read(`https://widgets.pinterest.com/v3/pidgets/boards/${user}/${slug}/pins/`, {signal, ms:ANSWER_MS, max:MAX_ANSWER});
    return boardPins(JSON.parse(await blob.text()));
  },
  async cosmos(where, signal) {
    return clusterPictures(await cosmosPage(`${where.user}/${where.slug}`, signal, true), where);
  },
};

// The pictures a public board or cluster lists for other sites. This is often
// only part of it: see `summary` in collections.js.
export async function readCollection(where, signal) {
  const what = {pinterest:"board", cosmos:"cluster"}[where.site];
  let found;
  try {
    found = await collections[where.site](where, signal);
  } catch (error) {
    if (error instanceof Explained || signal.aborted) throw error;
    if (error.status !== 404) throw new Explained(`${SITE[where.site]} did not answer. Check your connection and retry.`);
  }
  if (!found?.items.length) throw new Explained(`${SITE[where.site]} shows no pictures there. Check that the ${what} is public and not empty.`);
  return found;
}

// --- one picture ---

// Tries one address directly, then through the image proxy. Throws when
// neither gives a picture `accept` can use. `patience` limits the reading
// only: once the bytes are in, they count.
async function openAddress({kind, url, name = fileName(url)}, accept, patience) {
  let failure, unreadable = false;
  try {
    const blob = await readPicture(url, patience);
    unreadable = true;
    return await accept(blob, name);
  } catch (error) {
    patience.throwIfAborted();
    failure = error;
  }
  // Same bytes would fail again, so ask for a format that does read.
  const proxy = kind === "lookup" ? "" : proxied(url, {convert:unreadable});
  if (!proxy) throw failure;
  return accept(await readPicture(proxy, patience), name);
}

// Works down `steps` and returns what `accept(blob, name)` made of the first
// picture it took. Throws an Explained when none worked. `looking(site)` runs
// before a page lookup, and `wait` queues behind the reader's limit.
export async function firstPicture(steps, accept, {signal, looking, wait = false}) {
  // Bound all upgrade attempts together so the supplied URL still gets a turn.
  let brief;
  let reason = "";
  for (const queue = [...steps]; queue.length && !signal.aborted;) {
    const step = queue.shift();
    try {
      if (step.page) {
        looking?.(SITE[step.page.site]);
        queue.unshift(...pagePlan(step.page, await lookUp(step.page, signal, wait)));
        continue;
      }
      if (step.file) return await accept(step.file, step.file.name);
      if (step.kind === "upgrade") brief ??= AbortSignal.any([signal, AbortSignal.timeout(UPGRADE_MS)]);
      return await openAddress(step, accept, step.kind === "upgrade" ? brief : signal);
    } catch (error) {
      // Why a better copy failed says nothing about the picture supplied.
      if (error instanceof Explained && step.kind !== "upgrade") reason = error.message;
    }
  }
  throw new Explained(reason || BLOCKED);
}
