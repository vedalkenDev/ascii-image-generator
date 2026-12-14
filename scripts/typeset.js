// The canvas holds only glyphs. Coordinates in analysis pixels are scaled by
// four for print. Each stamp has a measured amount of ink at its actual size.
function compose(img, mode = "auto") {
  const start = performance.now();
  const ratio = img.width / img.height;
  const w = Math.max(1, Math.round(620 * Math.min(1, ratio)));
  const h = Math.max(1, Math.round(620 * Math.min(1, 1 / ratio)));
  function surface(width, height) {
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    return canvas.getContext("2d", { willReadFrequently: true });
  }
  const src = surface(w, h),
    ctx = surface(w * 4, h * 4);
  src.drawImage(img, 0, 0, w, h);
  const pixels = src.getImageData(0, 0, w, h).data;
  // Keep fine features in the detector input independently of the type grid.
  const scale = Math.min(1, 1200 / Math.max(img.width, img.height));
  const mw = Math.max(1, Math.round(img.width * scale)),
    mh = Math.max(1, Math.round(img.height * scale));
  const analysis = surface(mw, mh);
  analysis.drawImage(img, 0, 0, mw, mh);
  const rgba = analysis.getImageData(0, 0, mw, mh).data;
  const map = window.wasmBindings.type_map(new Uint8Array(rgba.buffer), mw, mh);
  const index = (x, y) =>
    2 + 2 * (Math.floor(((y + 0.5) * mh) / h) * mw + Math.floor(((x + 0.5) * mw) / w));
  const people = !!map[0],
    face = !!map[1];
  const analysed = performance.now();
  const clamp = (v) => Math.max(0, Math.min(1, v));
  const gray = new Float32Array(w * h);
  const border = [];
  let transparent = false,
    peak = 0,
    visibleLight = 0,
    visibleArea = 0;
  for (let k = 0; k < gray.length; k++) {
    const i = k * 4,
      x = k % w,
      y = Math.floor(k / w);
    gray[k] = (pixels[i] * 0.25 + pixels[i + 1] * 0.65 + pixels[i + 2] * 0.1) / 255;
    transparent ||= pixels[i + 3] < 255;
    visibleLight += gray[k] * pixels[i + 3];
    visibleArea += pixels[i + 3];
    peak = Math.max(peak, map[1 + index(x, y)]);
    if (k % 3 === 0 && (x < w * 0.08 || x >= w * 0.92 || y < h * 0.06 || y >= h * 0.94))
      border.push(gray[k]);
  }
  border.sort((a, b) => a - b);
  const quantile = (q) => border[Math.floor(q * border.length)];
  const bg = quantile(0.5);
  // Empty alpha is not black paper. Choose the contrast from the visible subject.
  const lightInk = transparent
    ? visibleLight > visibleArea / 2
    : face || bg < 0.55 || quantile(0.15) < 0.28;
  const chalk = mode === "auto" ? lightInk : mode === "chalk";
  const paper = chalk ? "#101112" : "#f6f1e5",
    ink = chalk ? "#ffe8c3" : "#171517";
  ctx.fillStyle = paper;
  ctx.fillRect(0, 0, w * 4, h * 4);
  const stride = w + 1;
  const plane = () => new Float64Array(stride * (h + 1));
  const light = plane(),
    square = plane(),
    subject = plane(),
    marks = plane();
  for (let y = 0; y < h; y++) {
    let a = 0,
      b = 0,
      c = 0,
      d = 0;
    for (let x = 0; x < w; x++) {
      const k = y * w + x,
        t = (y + 1) * stride + x + 1;
      const v = ((chalk ? gray[k] : 1 - gray[k]) * pixels[k * 4 + 3]) / 255;
      a += v;
      b += v * v;
      const p = index(x, y);
      c += map[p + 1] / 255;
      d += map[p] / 180;
      light[t] = light[t - stride] + a;
      square[t] = square[t - stride] + b;
      marks[t] = marks[t - stride] + c;
      subject[t] = subject[t - stride] + d;
    }
  }
  function mean(data, x, y, r, b) {
    x = Math.max(0, x);
    y = Math.max(0, y);
    r = Math.min(w, r);
    b = Math.min(h, b);
    return (
      (data[b * stride + r] - data[b * stride + x] - data[y * stride + r] + data[y * stride + x]) /
      ((b - y) * (r - x))
    );
  }
  // An isolated silhouette on a light field should survive a changing horizon.
  // Grow from strong dark regions into lighter details before omitting specks.
  const keep = new Uint8Array(w * h);
  let isolate = !chalk && !transparent && bg > 0.53;
  if (isolate) {
    const queue = new Int32Array(w * h);
    const threshold = Math.min(0.72, bg - 0.12);
    const cut = new Float32Array(h);
    for (let y = 0; y < h; y++) {
      const span = Math.max(1, Math.round(w * 0.09));
      const side = (mean(light, 0, y - 6, span, y + 7) + mean(light, w - span, y - 6, w, y + 7)) * 0.5;
      cut[y] = Math.min(threshold, 1 - side - 0.12);
    }
    for (let k = 0; k < gray.length; k++) {
      if (keep[k] || gray[k] > cut[Math.floor(k / w)]) continue;
      let end = 1,
        strong = 0;
      queue[0] = k;
      keep[k] = 1;
      for (let i = 0; i < end; i++) {
        const a = queue[i];
        if (gray[a] < Math.min(0.33, threshold - 0.22)) strong++;
        for (const n of [a - 1, a + 1, a - w, a + w]) {
          if (!keep[n] && gray[n] <= cut[Math.floor(n / w)] && Math.abs((n % w) - (a % w)) < 2) {
            queue[end++] = n;
            keep[n] = 1;
          }
        }
      }
      if (strong > Math.max(Math.min(w, h) * 0.09, end * 0.05))
        for (let i = 0; i < end; i++) keep[queue[i]] = 2;
    }
  }
  // A pale subject can fail the silhouette test. Keep its tones in that case.
  if (isolate && !keep.includes(2)) isolate = false;
  const prepared = performance.now();
  const atlas = new Map();
  function glyph(ch, size, bold) {
    const key = ch + size + bold;
    if (atlas.has(key)) return atlas.get(key);
    const g = surface(size * 8, size * 10);
    g.fillStyle = ink;
    g.font = size * 7.7 + "px " + (bold ? "SemiBold" : "Regular");
    g.textBaseline = "alphabetic";
    g.textAlign = "center";
    const m = g.measureText(ch);
    const baseline = size * 5 + (m.actualBoundingBoxAscent - m.actualBoundingBoxDescent) / 2;
    g.fillText(ch, size * 4, baseline);
    if (bold) {
      g.strokeStyle = ink;
      g.lineWidth = size * 0.27;
      g.lineJoin = "round";
      g.strokeText(ch, size * 4, baseline);
    }
    const data = g.getImageData(0, 0, size * 8, size * 10).data;
    let sum = 0;
    for (let j = 3; j < data.length; j += 4) sum += data[j];
    const stamp = { canvas: g.canvas, coverage: sum / (255 * size * size * 24) };
    atlas.set(key, stamp);
    return stamp;
  }
  const ramps = [".:;ioxawM#@", "'!|ltIHLHNM", ".:-=~szwMMM", "./rvxzXNNMW", ".\\rvxzXNNMW"];
  const symbols = [".:;icovauH%", "'!|ltIHHHNM", ".:-=~szzmmm", "./rvxzXNNMW", ".\\rvxzXNNMW"];
  let count = 0;
  const hasSubject = face || people;
  function place(x, y, size) {
    if (x >= w || y >= h) return;
    const right = x + size,
      bottom = y + size * 1.5;
    const cx = Math.min(w - 1, x + (size >> 1)),
      cy = Math.min(h - 1, Math.floor(y + size * 0.75));
    const v = mean(light, x, y, right, bottom);
    const feature = mean(marks, x - 2, y - 2, right + 2, bottom + 2);
    const focus = mean(subject, x, y, right, bottom);
    const local = mean(light, x - 9, y - 9, right + 9, bottom + 9);
    const spread = Math.sqrt(
      Math.max(
        0,
        mean(square, x - 3, y - 3, right + 3, bottom + 3) -
          mean(light, x - 3, y - 3, right + 3, bottom + 3) ** 2,
      ),
    );
    if (
      size > 2 &&
      (spread > 0.019 + 0.12 / size ||
        feature > 0.025 ||
        (focus > 1.035 && spread > 0.025) ||
        right > w ||
        bottom > h)
    ) {
      for (let j = 0; j < 2; j++)
        for (let i = 0; i < 2; i++) place(x + (i * size) / 2, y + j * size * 0.75, size / 2);
      return;
    }
    if (isolate && keep[cy * w + cx] !== 2) return;
    const dx = mean(light, cx, cy - 2, cx + 4, cy + 3) - mean(light, cx - 3, cy - 2, cx + 1, cy + 3);
    const dy = mean(light, cx - 2, cy, cx + 3, cy + 4) - mean(light, cx - 2, cy - 3, cx + 3, cy + 1);
    const edge = Math.hypot(dx, dy);
    const gain = hasSubject ? clamp(focus) : 1;
    const lift = clamp((focus - 1) * 3 + feature);
    const signal = chalk ? Math.pow(v, 0.7 - 0.13 * lift) : isolate ? (v - 0.14) * 1.38 : v;
    const weight = face ? 0.06 + 0.94 * gain : hasSubject && chalk ? 0.84 + 0.16 * gain : 1;
    const power = clamp((signal + (v - local) * (0.82 + 0.62 * lift)) * weight);
    if (power < 0.105 || v === 0) return;
    let family = 0;
    if (edge > 0.12) {
      if (Math.abs(dx) > Math.abs(dy) * 2) family = 1;
      else if (Math.abs(dy) > Math.abs(dx) * 2) family = 2;
      else family = dx * dy > 0 ? 3 : 4;
    }
    const ramp = (
      (Math.imul(x + 7, 103) ^ Math.imul(y + 17, 319) ^ Math.imul(x, y)) % 17 < 8 ? symbols : ramps
    )[family];
    const variation = (Math.imul(x + 1, 16777619) ^ Math.imul(y + 1, 668265263)) >>> 0;
    const slot = Math.round(power * (ramp.length - 1));
    const ch = ramp[Math.min(ramp.length - 1, Math.max(0, slot + (variation % 3) - 1))];
    const stamp = glyph(ch, size, power > 0.47);
    ctx.globalAlpha = clamp(((chalk ? 0.58 : 0.65) * power ** 1.24) / Math.max(0.03, stamp.coverage));
    const ax = mean(light, cx, cy - 6, cx + 9, cy + 7) - mean(light, cx - 8, cy - 6, cx + 1, cy + 7);
    const ay = mean(light, cx - 6, cy, cx + 7, cy + 9) - mean(light, cx - 6, cy - 8, cx + 7, cy + 1);
    const phase = Math.atan2(-ax, ay);
    const turn = (phase - Math.round(phase / Math.PI) * Math.PI) * clamp(Math.hypot(ax, ay) * 7) * 0.84;
    const cosine = Math.cos(turn),
      sine = Math.sin(turn);
    const offset = (variation % 17) / 17 - 0.5;
    ctx.setTransform(
      cosine,
      sine,
      -sine,
      cosine,
      4 * x + size * 2 + size * (((y / 3) % 2) - 0.5),
      4 * y + size * 3 + size * (Math.sin(13 * local) * 0.55 + offset * 3.3),
    );
    ctx.drawImage(stamp.canvas, -size * 4, -size * 5);
    count++;
  }
  for (let y = 0; y < h; y += 6) for (let x = 0; x < w; x += 4) place(x, y, 4);
  ctx.resetTransform();
  ctx.globalAlpha = 1;
  ctx.canvas.info = {
    chalk,
    people,
    face,
    peak,
    count,
    model: analysed - start,
    fields: prepared - analysed,
    type: performance.now() - prepared,
  };
  return ctx.canvas;
}
