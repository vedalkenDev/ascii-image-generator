// The arithmetic behind the capture crop, in fractions of the frame.

const clamp = value => Math.min(1, Math.max(0, value));

export function dragBox(from, to) {
  const [x1, x2] = [clamp(from.x), clamp(to.x)].sort((a, b) => a - b);
  const [y1, y2] = [clamp(from.y), clamp(to.y)].sort((a, b) => a - b);
  return {x:x1, y:y1, width:x2 - x1, height:y2 - y1};
}

// Whole source pixels for a box, and the size to save them at.
export function cropPixels(box, width, height, longest) {
  const x = Math.min(width - 1, Math.round(box.x * width));
  const y = Math.min(height - 1, Math.round(box.y * height));
  const w = Math.max(1, Math.min(width - x, Math.round(box.width * width)));
  const h = Math.max(1, Math.min(height - y, Math.round(box.height * height)));
  const scale = Math.min(1, longest / Math.max(w, h));
  return {x, y, width:w, height:h, outWidth:Math.max(1, Math.round(w * scale)), outHeight:Math.max(1, Math.round(h * scale))};
}
