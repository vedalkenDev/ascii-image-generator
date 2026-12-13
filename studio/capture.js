// Shows a tab, window or screen live and opens the part you drag over.
// The crop happens here, so the pointer never has to touch the shared page and
// its hover controls stay hidden. Sharing starts only from a click and ends
// when a frame is taken. That frame stays on this page until it is used.
import { canCapture, cancelImport, deliver, notice } from "./import.js";
import { cropPixels, dragBox } from "./crop.js";

const LONGEST = 2048; // The decoder scales anything larger down to this.
const FRAME_MS = 8_000;
const WHOLE = {x:0, y:0, width:1, height:1};
const UNREADABLE = "That tab or window could not be captured. Try another one, or take a screenshot and choose Open image.";

const dialog = document.createElement("dialog");
dialog.id = "capture";
dialog.setAttribute("aria-labelledby", "capture-title");
dialog.innerHTML = `
  <header><strong id="capture-title">Capture</strong><span id="capture-live">Sharing live</span><button type="button" id="capture-stop" title="Stop sharing and crop the frame shown now">Stop sharing</button><button type="button" data-capture>Capture again</button><button type="button" id="capture-cancel">Cancel</button></header>
  <section><div><video aria-label="Live preview" muted playsinline></video><canvas role="img" aria-label="Captured frame"></canvas><i hidden></i></div></section>
  <footer><output aria-live="polite"></output><button type="button" id="capture-all">Use whole frame</button><button type="button" id="capture-part">Use selection</button><p>Still covered? Paste a public Pinterest pin or Cosmos element link with <kbd>Ctrl / ⌘ V</kbd> to stop sharing and load the image instead.</p></footer>`;
document.body.append(dialog);
const $ = selector => dialog.querySelector(selector);
const frame = $("section div"), video = $("video"), canvas = $("canvas"), outline = $("i"), status = $("output");
const part = $("#capture-part"), all = $("#capture-all");
const badge = $("#capture-live"), stop = $("#capture-stop"), again = $("[data-capture]");

// Set while the browser's own picker is open.
let choosing = null;
// The open capture: {stream, timer, box, drag, sending}. While `stream` is set
// the video shows it live. After that the canvas holds the one frame kept.
// `box` is the selection in fractions of the frame, so it survives a resize.
let session = null;

function say(message) {
  if (session) render(message);
  else notice(message, {capture:true});
}

function explain(error) {
  if (error.name === "NotAllowedError" && /system/i.test(error.message)) {
    return "Your computer blocked the capture. Allow screen recording for this browser in system settings, then try again.";
  }
  if (error.name === "NotAllowedError" || error.name === "AbortError") {
    return "Capture cancelled. To try again, choose Capture and pick the tab or window that shows the picture.";
  }
  return UNREADABLE;
}

// Width and height of the frame on show. Zero until a live one has arrived.
function size() {
  if (!session.stream) return [canvas.width, canvas.height];
  return video.readyState < HTMLMediaElement.HAVE_CURRENT_DATA ? [0, 0] : [video.videoWidth, video.videoHeight];
}

function hint([width, height]) {
  if (!width) return "Waiting for the shared picture…";
  if (session.box) {
    const pixels = cropPixels(session.box, width, height, LONGEST);
    return `${pixels.width} × ${pixels.height} px selected`;
  }
  return session.stream ? "Drag over the live picture to select part of it." : "Sharing stopped. Drag over the picture to select part of it.";
}

function render(message) {
  const {stream, box, sending} = session;
  const [width, height] = size();
  const idle = width > 0 && !sending;
  video.hidden = badge.hidden = stop.hidden = !stream;
  canvas.hidden = again.hidden = Boolean(stream);
  again.disabled = Boolean(sending);
  all.disabled = !idle;
  part.disabled = !idle || !box;
  if (width) frame.style.setProperty("--ratio", width / height);
  outline.hidden = !box;
  if (box) {
    for (const [side, value] of [["left", box.x], ["top", box.y], ["width", box.width], ["height", box.height]]) {
      outline.style[side] = `${value * 100}%`;
    }
  }
  status.textContent = message ?? hint([width, height]);
}

function stopSharing() {
  if (!session) return;
  clearTimeout(session.timer);
  for (const track of session.stream?.getTracks() ?? []) track.stop();
  session.stream = null;
  video.srcObject = null;
}

// Keeps the frame on show now. It is drawn before the tracks stop, because a
// stopped track can leave the video black.
function freeze() {
  if (!session.stream) return;
  [canvas.width, canvas.height] = size();
  canvas.getContext("2d").drawImage(video, 0, 0);
  stopSharing();
}

// Leaves nothing shared, drawn or pending. Safe to call at any point.
function end(message) {
  choosing?.abort();
  session?.sending?.abort();
  stopSharing();
  session = null;
  canvas.width = canvas.height = 0;
  dialog.close();
  if (message) notice(message, {capture:true});
}

function start(stream) {
  stopSharing();
  canvas.width = canvas.height = 0;
  const own = session = {stream, box:null, drag:null, sending:null, timer:setTimeout(end, FRAME_MS, UNREADABLE)};
  // The browser's own stop button, or the shared tab closing. Stopping the
  // tracks here does not fire this.
  stream.getVideoTracks()[0].addEventListener("ended", () => {
    if (session === own && own.stream) end("Sharing ended before a picture was taken. Choose Capture to share again.");
  }, {once:true});
  video.muted = true;
  video.srcObject = stream;
  video.play().catch(() => {}); // Rejects when the stream goes away first.
  render();
  if (!dialog.open) dialog.showModal();
  stop.focus();
}

async function capture() {
  if (choosing) return;
  cancelImport();
  if (!canCapture) {
    say("This browser cannot capture a tab or window. Take a screenshot, then choose Open image.");
    return;
  }
  const own = choosing = new AbortController();
  let stream;
  try {
    const options = {
      video:{displaySurface:"browser", cursor:"never"}, audio:false,
      selfBrowserSurface:"exclude", surfaceSwitching:"exclude",
    };
    if ("CaptureController" in window) {
      options.controller = new CaptureController();
      // Stay here, where the crop is, instead of jumping to the shared tab.
      try { options.controller.setFocusBehavior("no-focus-change"); } catch {}
    }
    stream = await navigator.mediaDevices.getDisplayMedia(options);
  } catch (error) {
    if (!own.signal.aborted) say(explain(error));
    return;
  } finally {
    choosing = null;
  }
  // Closed, or replaced by a paste, while the picker was still open.
  if (own.signal.aborted) for (const track of stream.getTracks()) track.stop();
  else start(stream);
}

async function use(box) {
  freeze();
  const own = session;
  const {x, y, width, height, outWidth, outHeight} = cropPixels(box, canvas.width, canvas.height, LONGEST);
  const piece = document.createElement("canvas");
  piece.width = outWidth;
  piece.height = outHeight;
  const context = piece.getContext("2d");
  context.imageSmoothingQuality = "high";
  context.drawImage(canvas, x, y, width, height, 0, 0, outWidth, outHeight);
  const {signal} = own.sending = new AbortController();
  render("Opening the capture…");
  try {
    const blob = await new Promise(resolve => piece.toBlob(resolve, "image/png"));
    if (!blob) throw new Error("The capture could not be saved. Try a smaller area.");
    await deliver(blob, "capture.png", {signal});
    if (session === own) end();
  } catch (error) {
    if (session !== own) return;
    own.sending = null;
    render(error.message);
  }
}

const place = event => {
  const bounds = frame.getBoundingClientRect();
  return {x:(event.clientX - bounds.left) / bounds.width, y:(event.clientY - bounds.top) / bounds.height};
};
function select(box) {
  session.box = box;
  render();
}
frame.addEventListener("pointerdown", event => {
  if (event.button !== 0 || !event.isPrimary || !session || session.sending || !size()[0]) return;
  event.preventDefault();
  frame.setPointerCapture(event.pointerId);
  session.drag = {...place(event), left:event.clientX, top:event.clientY};
});
frame.addEventListener("pointermove", event => {
  const drag = session?.drag;
  if (!drag || !event.isPrimary) return;
  // A click or a twitch clears the selection instead of cropping to a speck.
  const tiny = Math.abs(event.clientX - drag.left) < 6 || Math.abs(event.clientY - drag.top) < 6;
  select(tiny ? null : dragBox(drag, place(event)));
});
for (const type of ["pointerup", "pointercancel"]) {
  frame.addEventListener(type, event => {
    const drag = session?.drag;
    if (!drag || !event.isPrimary) return;
    session.drag = null;
    const still = event.clientX === drag.left && event.clientY === drag.top;
    if (still || type === "pointercancel") select(null);
  });
}

// The first frame, and any later change in the shared window's size.
for (const type of ["loadeddata", "resize"]) {
  video.addEventListener(type, () => {
    if (!session?.stream || !size()[0]) return;
    clearTimeout(session.timer);
    render();
  });
}

part.addEventListener("click", () => use(session.box));
all.addEventListener("click", () => use(WHOLE));
stop.addEventListener("click", () => {
  if (!size()[0]) return end(); // Nothing has arrived to keep.
  freeze();
  render();
  all.focus();
});
$("#capture-cancel").addEventListener("click", () => end());
dialog.addEventListener("cancel", event => {
  event.preventDefault();
  end();
});
window.addEventListener("pagehide", () => end());
// A pasted or dropped picture or link is opening instead.
window.addEventListener("ca-import", () => end());
window.addEventListener("paste", () => {
  if (session && !session.sending) render("That paste held no picture or web address.");
});
document.addEventListener("click", event => {
  if (event.target instanceof Element && event.target.closest("[data-capture]")) capture();
});
