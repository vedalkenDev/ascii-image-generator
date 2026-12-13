// One editor for every picture chosen with the bookmark. The bookmark always
// opens a tab, so the tabs of this app agree on which of them takes the
// picture: the one holding the lock. The others queue for it in the order they
// opened, so the next one takes over when it closes.
import { sitePicture } from "./sources.js";

// Other apps can share this origin. The folder keeps them apart, and "/" and
// "/index.html" together.
const NAME = `ascii-pick ${new URL(".", location.href).href}`;
const ANSWER_MS = 2000, AGAIN_MS = 250, SETTLE_MS = 500;

let receiving = false;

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
      hold();
    });
  });
}

const pause = ms => new Promise(resolve => setTimeout(resolve, ms));

// Resolves to true when another tab took the picture. Otherwise this tab holds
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
    return taken;
  } finally {
    channel.removeEventListener("message", listen);
  }
}

// Joins the tabs that can receive a picture. `url` is the one this tab was
// opened with, or "". `accept` gets each picture this tab should take, and
// `left` runs when another tab took it but the browser keeps this one open.
async function joinPicks(url, {accept, left}) {
  if (!navigator.locks || !window.BroadcastChannel) {
    if (url) accept(url);
    return;
  }
  const channel = new BroadcastChannel(NAME), taken = new Set();
  channel.addEventListener("message", ({data}) => {
    if (data?.kind !== "pick") return;
    if (!taken.has(data.id)) {
      const picture = sitePicture(data.url);
      if (!receiving || !picture || !(Date.now() < data.until)) return;
      accept(picture);
      taken.add(data.id);
    }
    channel.postMessage({kind:"taken", id:data.id});
  });
  if (!url) return hold();
  if (!await forward(channel, url)) return accept(url);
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

function takePick() {
  if (!/^#ascii-pick(?:=|$)/.test(location.hash)) return "";
  const raw = location.hash.slice("#ascii-pick=".length);
  history.replaceState(history.state, "", location.pathname + location.search);
  try {
    const url = sitePicture(decodeURIComponent(raw));
    if (url) return url;
  } catch {} // Broken escapes.
  inbox.then(({notice}) => notice("That link does not hold a Pinterest or Cosmos picture."));
  return "";
}

const url = takePick();
const reveal = () => document.documentElement.removeAttribute("data-transferring");
if (!url) reveal();
joinPicks(url, {
  accept(picture) { inbox.then(({accept}) => accept(picture)); },
  left: () => inbox.then(({notice}) => notice("Your picture went to the ASCII tab that was already open. You can close this one.")),
}).finally(reveal);
