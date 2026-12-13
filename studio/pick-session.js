// The lock owner takes the first picture over BroadcastChannel. A new bookmark
// also hands that editor a private port for subsequent clicks.
import { SITES, sitePicture } from "./sources.js";

// Other apps can share this origin. The folder keeps them apart, and "/" and
// "/index.html" together.
const NAME = `ascii-pick ${new URL(".", location.href).href}`;
const ANSWER_MS = 2000, AGAIN_MS = 250, SETTLE_MS = 500;

let receiving = false;
const connections = new Set();
function disconnect() {
  for (const close of connections) close();
}
window.addEventListener("pagehide", disconnect);

// Resolves once this tab holds the lock, or to false when it will not get it.
function hold(options = {}) {
  return new Promise(resolve => {
    let held = false;
    navigator.locks.request(NAME, options, lock => {
      held = Boolean(lock);
      if (held) receiving = true;
      resolve(held);
      return lock && new Promise(() => {}); // Held until the tab closes.
    }).catch(() => {
      resolve(false);
      if (!held) return;
      // Another tab got no answer from this one and took over.
      receiving = false;
      disconnect();
      hold();
    });
  });
}

const pause = ms => new Promise(resolve => setTimeout(resolve, ms));

// Returns the transfer id when another tab took the picture. Otherwise this tab holds
// the lock by the end, or the browser does not allow locks at all.
async function forward(channel, url) {
  const id = crypto.randomUUID(), until = Date.now() + ANSWER_MS;
  let taken = false, answer;
  const answered = new Promise(resolve => { answer = resolve; });
  const listen = ({data}) => {
    if (data?.kind !== "taken" || data.id !== id) return;
    taken = true;
    answer();
  };
  channel.addEventListener("message", listen);
  try {
    // Asking again covers an editor that closes meanwhile: either the next one
    // in the queue answers, or the lock is free.
    while (!taken && Date.now() < until) {
      if (await hold({ifAvailable:true})) return false;
      channel.postMessage({kind:"pick", id, url, until});
      await Promise.race([answered, pause(AGAIN_MS)]);
    }
    // Nothing is accepted after `until`. An answer given just before it can
    // still be waiting behind this page's own loading.
    if (!taken) await Promise.race([answered, pause(SETTLE_MS)]);
    if (!taken) await hold({steal:true});
    return taken && id;
  } finally {
    channel.removeEventListener("message", listen);
  }
}

// Only the elected editor keeps a port. An echo confirms that the editor
// accepted the address, independently of whether the image can be fetched.
function bind(port, first, accept) {
  const seen = new Set([first]);
  const close = () => {
    connections.delete(close);
    port.postMessage("closed");
    port.close();
  };
  connections.add(close);
  port.onclose = port.onmessageerror = close;
  port.onmessage = ({data}) => {
    const url = typeof data === "string" && sitePicture(data);
    if (!url) return close();
    if (!seen.has(url)) {
      seen.add(url);
      accept(url);
    }
    port.postMessage(url);
  };
  port.postMessage(first);
}

// BroadcastChannel cannot transfer a MessagePort. Only the tab that accepted
// this id joins the named worker, then confirms receipt before the sender exits.
function bridge(channel, id, port, receive) {
  return new Promise(resolve => {
    let worker;
    const finish = ok => {
      clearTimeout(timer);
      channel.removeEventListener("message", paired);
      worker?.port.close();
      resolve(ok);
    };
    const paired = ({data}) => {
      if (data?.kind === "paired" && data.id === id) finish(true);
    };
    const timer = setTimeout(() => finish(false), ANSWER_MS);
    try {
      worker = new SharedWorker(new URL("./pick-worker.js", import.meta.url), id);
      worker.onerror = () => finish(false);
      if (port) {
        channel.addEventListener("message", paired);
        channel.postMessage({kind:"pair", id});
        worker.port.postMessage(null, [port]);
      } else {
        worker.port.onmessage = ({ports}) => {
          if (!receiving) return finish(false);
          receive(ports[0]);
          channel.postMessage({kind:"paired", id});
          finish(true);
        };
        worker.port.postMessage(null);
      }
    } catch { finish(false); }
  });
}

async function joinPicks({url, port, fallback}, {accept, left}) {
  if (!navigator.locks || !window.BroadcastChannel) {
    if (url) accept(url);
    if (port) bind(port, url, accept);
    return;
  }
  const channel = new BroadcastChannel(NAME), taken = new Map();
  channel.addEventListener("message", ({data}) => {
    if (data?.kind === "pair" && receiving && taken.has(data.id)) {
      const first = taken.get(data.id);
      taken.delete(data.id);
      bridge(channel, data.id, null, picker => bind(picker, first, accept));
      return;
    }
    if (data?.kind !== "pick") return;
    if (!taken.has(data.id)) {
      const picture = sitePicture(data.url);
      if (!receiving || !picture || !(Date.now() < data.until)) return;
      accept(picture);
      taken.set(data.id, picture);
      setTimeout(() => taken.delete(data.id), ANSWER_MS + SETTLE_MS);
    }
    channel.postMessage({kind:"taken", id:data.id});
  });
  if (!url) return hold();
  const id = await forward(channel, url);
  if (!id) {
    accept(url);
    if (port) bind(port, url, accept);
    return;
  }
  if (port && !await bridge(channel, id, port)) fallback();
  window.close();
  await pause(SETTLE_MS);
  left();
  hold();
}

// The head and the Library import this same module. Join once, even if the
// Library is still loading, and deliver accepted picks in order when it arrives.
let connectPicks;
const inbox = new Promise(resolve => { connectPicks = resolve; });
export { connectPicks };

// A pairing fragment contains no picture. Only the actual opener can submit
// the first one, once, in response to this tab's challenge.
function pair(id, origin) {
  const source = window.opener;
  window.opener = null;
  if (!source || !URL.canParse(origin)) return {};
  const site = new URL(origin);
  if (site.origin !== origin || site.protocol !== "https:" || site.port || !SITES.some(re => re.test(site.hostname))) return {};
  return new Promise(resolve => {
    const finish = value => {
      clearTimeout(timer);
      window.removeEventListener("message", receive);
      resolve(value);
    };
    const receive = event => {
      if (event.source !== source || event.origin !== origin || event.data?.kind !== "ascii-pair" || event.data.id !== id) return;
      const url = typeof event.data.url === "string" && sitePicture(event.data.url);
      if (!url || event.ports.length !== 1) return;
      finish({url, port:event.ports[0], fallback:() => source.postMessage({kind:"ascii-single", id}, origin)});
    };
    const timer = setTimeout(() => finish({}), ANSWER_MS);
    window.addEventListener("message", receive);
    source.postMessage({kind:"ascii-ready", id}, origin);
  });
}

async function takePick() {
  if (!/^#ascii-pick(?:=|$)/.test(location.hash)) return {};
  const raw = location.hash.slice("#ascii-pick=".length);
  history.replaceState(history.state, "", location.pathname + location.search);
  const request = /^pair:([a-f0-9-]{36}):(.+)$/.exec(raw);
  if (request) {
    const pick = await pair(request[1], request[2]);
    if (!pick.port) window.close();
    return pick;
  }
  try {
    const url = sitePicture(decodeURIComponent(raw));
    if (url) return {url};
  } catch {} // Broken escapes.
  inbox.then(({notice}) => notice("That link does not hold a Pinterest or Cosmos picture."));
  return {};
}

const reveal = () => document.documentElement.removeAttribute("data-transferring");
takePick().then(pick => {
  if (!pick.url) reveal();
  return joinPicks(pick, {
    accept(picture) { inbox.then(({accept}) => accept(picture)); },
    left: () => inbox.then(({notice}) => notice("Your picture went to the ASCII tab that was already open. You can close this one.")),
  });
}).finally(reveal);
