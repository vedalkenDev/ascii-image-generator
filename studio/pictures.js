// Turns downloaded bytes into what the Inbox keeps: a picture the editor can
// read, a small one for the sheet, and a fingerprint of the original bytes.
import { Explained, MAX_BYTES } from "./resolve.js";

// The editor works at 2048 pixels, so larger copies would only fill the disk.
export const MAX_SIDE = 2048;
const KEEP_BYTES = 4 * 1024 * 1024, THUMB_SIDE = 512;
const EDITOR_READS = new Set(["image/png", "image/jpeg", "image/webp", "image/gif", "image/bmp", "image/tiff", "image/svg+xml"]);

// By content: servers often name the wrong type, or none.
export function sniff(bytes) {
  const text = String.fromCharCode(...bytes.subarray(0, 12));
  if (text.startsWith("\x89PNG")) return "image/png";
  if (text.startsWith("\xff\xd8\xff")) return "image/jpeg";
  if (text.startsWith("GIF8")) return "image/gif";
  if (text.startsWith("RIFF") && text.slice(8) === "WEBP") return "image/webp";
  if (text.startsWith("II*\0") || text.startsWith("MM\0*")) return "image/tiff";
  if (text.slice(4, 8) === "ftyp") return /^(?:avif|avis)/.test(text.slice(8)) ? "image/avif" : "image/heic";
  if (text.startsWith("BM")) return "image/bmp";
  const start = new TextDecoder().decode(bytes.subarray(0, 2048)).replace(/^﻿/, "").trimStart();
  return /^<(?:\?xml|!--|!doctype svg|svg)/i.test(start) && /<svg[\s>]/i.test(start) ? "image/svg+xml" : "";
}

async function fingerprint(bytes) {
  if (!crypto.subtle) return "";
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  return Array.from(digest, byte => byte.toString(16).padStart(2, "0")).join("");
}

// createImageBitmap does not read SVG. An <img> does, and runs nothing in it.
async function decodeVector(blob) {
  const url = URL.createObjectURL(blob);
  try {
    const image = new Image();
    image.src = url;
    await image.decode();
    return image;
  } finally {
    URL.revokeObjectURL(url);
  }
}

function scaled(image, width, height, side) {
  const ratio = Math.min(1, side / Math.max(width, height));
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(width * ratio));
  canvas.height = Math.max(1, Math.round(height * ratio));
  const context = canvas.getContext("2d");
  context.imageSmoothingQuality = "high";
  context.drawImage(image, 0, 0, canvas.width, canvas.height);
  return canvas;
}

const encoded = (canvas, type, quality) => new Promise((resolve, reject) =>
  canvas.toBlob(blob => blob ? resolve(blob) : reject(new Explained("That picture could not be saved.")), type, quality));

// Only SVG needs a document to decode. Rasterize it once, at working size.
export async function forWorker(blob) {
  if (blob.type !== "image/svg+xml") return blob;
  const image = await decodeVector(blob);
  return encoded(scaled(image, image.naturalWidth || THUMB_SIDE, image.naturalHeight || THUMB_SIDE, MAX_SIDE), "image/png");
}

export async function picturePixels(blob, frame) {
  const image = await createImageBitmap(blob).catch(() => {
    throw Error("This browser cannot decode the picture. Deselect it and retry.");
  });
  const scale = Math.min(1, MAX_SIDE / Math.max(image.width, image.height));
  // Crops use the editor's working pixels. Older saved edits omit the full dimensions.
  const width = frame?.w ?? Math.max(1, Math.round(image.width * scale));
  const height = frame?.h ?? Math.max(1, Math.round(image.height * scale));
  const [x,y,w,h] = frame?.crop ?? [0,0,width,height];
  // A damaged saved crop must not allocate an oversized canvas or silently
  // export transparent padding outside the picture.
  if (![width,height,x,y,w,h].every(Number.isInteger) || width > MAX_SIDE || height > MAX_SIDE ||
      x < 0 || y < 0 || w < 1 || h < 1 || x + w > width || y + h > height) {
    image.close();
    throw Error("Invalid crop. Open this picture and choose Full frame.");
  }
  const canvas = new OffscreenCanvas(width, height);
  const context = canvas.getContext("2d", {willReadFrequently:true});
  try {
    context.drawImage(image, 0, 0, width, height);
  } finally {
    image.close();
  }
  const {data} = context.getImageData(x, y, w, h);
  canvas.width = 0;
  return {data:new Uint8Array(data.buffer), w, h};
}

async function read(blob, signal) {
  if (blob.size > MAX_BYTES) throw new Explained("That picture is over 25 MB.");
  const bytes = new Uint8Array(await blob.arrayBuffer());
  signal.throwIfAborted();
  const hash = await fingerprint(bytes);
  const type = sniff(bytes);
  const original = new Blob([bytes], {type});
  let image;
  try {
    image = type === "image/svg+xml" ? await decodeVector(original) : await createImageBitmap(original);
  } catch {
    // Most browsers cannot show TIFF, but the editor opens it.
    if (type === "image/tiff") return {blob:original, thumb:null, width:0, height:0, hash};
    throw new Explained("This browser cannot read that picture.");
  }
  try {
    signal.throwIfAborted();
    // A vector without a size of its own still needs one to be drawn at.
    const width = image.naturalWidth ?? image.width, height = image.naturalHeight ?? image.height;
    const [w, h] = width && height ? [width, height] : [THUMB_SIDE, THUMB_SIDE];
    const keep = EDITOR_READS.has(type) && blob.size <= KEEP_BYTES && (type === "image/svg+xml" || Math.max(w, h) <= MAX_SIDE);
    const photo = type === "image/jpeg" ? "image/jpeg" : "image/webp";
    return {
      blob:keep ? original : await encoded(scaled(image, w, h, MAX_SIDE), photo, .95),
      thumb:await encoded(scaled(image, w, h, THUMB_SIDE), "image/webp", .85),
      width:w, height:h, hash,
    };
  } finally {
    image.close?.();
  }
}

let last = Promise.resolve();

// One at a time: a decoded photo can take over 100 MB of memory.
export function prepare(blob, signal) {
  const next = last.then(() => { signal.throwIfAborted(); return read(blob, signal); });
  last = next.catch(() => {});
  return next;
}
