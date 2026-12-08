// Send to ASCII: bridge, a content script on the generator page only.
//
// Pulls the pending transfer from the background, waits until the
// generator says it is listening, posts the bytes to the page, and reports
// the page's ack back so the background can clear its slot.

(() => {
  const api = globalThis.browser ?? globalThis.chrome;
  if (globalThis.__sendToAsciiBridge) {
    globalThis.__sendToAsciiBridge.pull();
    return;
  }

  const READY_TIMEOUT_MS = 90000;
  const ACK_TIMEOUT_MS = 30000;
  const fromPage = (e) => e.source === window && e.origin === location.origin && e.data?.channel === "cosmic-archive";
  const isReady = () => document.documentElement.dataset.sendToAscii === "1";

  // Resolves true once the app's inbox is listening, false on timeout.
  function ready() {
    if (isReady()) return Promise.resolve(true);
    return new Promise((resolve) => {
      const done = (value) => {
        window.removeEventListener("message", onMessage);
        observer.disconnect();
        clearTimeout(timer);
        resolve(value);
      };
      const onMessage = (e) => fromPage(e) && e.data.kind === "ready" && done(true);
      const observer = new MutationObserver(() => isReady() && done(true));
      const timer = setTimeout(() => done(false), READY_TIMEOUT_MS);
      window.addEventListener("message", onMessage);
      observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-send-to-ascii"] });
    });
  }

  function decode(b64) {
    if (typeof Uint8Array.fromBase64 === "function") return Uint8Array.fromBase64(b64).buffer;
    const bin = atob(b64);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out.buffer;
  }

  function handOver(transfer) {
    return new Promise((resolve) => {
      const done = (result) => {
        window.removeEventListener("message", onMessage);
        clearTimeout(timer);
        resolve(result);
      };
      const onMessage = (e) => {
        if (fromPage(e) && e.data.kind === "ack" && e.data.id === transfer.id) {
          done({ ok: e.data.ok === true, error: typeof e.data.error === "string" ? e.data.error : null });
        }
      };
      const timer = setTimeout(
        () => done({ ok: false, keep: true, error: "The generator did not answer. Reload it to try again." }),
        ACK_TIMEOUT_MS,
      );
      window.addEventListener("message", onMessage);
      window.postMessage(
        { channel: "send-to-ascii", v: 1, kind: "still", id: transfer.id, name: transfer.name, bytes: decode(transfer.b64) },
        location.origin,
      );
    });
  }

  let busy = false;
  async function pull() {
    if (busy) return;
    busy = true;
    try {
      for (let round = 0; round < 4; round++) {
        const transfer = await api.runtime.sendMessage({ type: "take" });
        if (!transfer) return;
        if (!(await ready())) {
          await api.runtime.sendMessage({
            type: "result",
            id: transfer.id,
            ok: false,
            keep: true,
            error: "The generator is still loading. It will pick the image up once it opens.",
          });
          return;
        }
        const result = await handOver(transfer);
        await api.runtime.sendMessage({ type: "result", id: transfer.id, ...result });
        if (result.keep) return;
      }
    } finally {
      busy = false;
    }
  }

  // Lets the generator's install dialog say the extension is already here.
  document.documentElement.dataset.sendToAsciiExtension = api.runtime.getManifest().version;
  globalThis.__sendToAsciiBridge = { pull };
  api.runtime.onMessage.addListener((message) => {
    if (message?.type === "poke") pull();
  });
  pull();
})();
