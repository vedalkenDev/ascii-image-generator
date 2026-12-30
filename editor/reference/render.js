const alphabets = {
  classic: " .:;-+=!oxOX%#@",
  type: " iltrcvunazkZAHMW",
  dots: " .:;!+*%#"
}

function dimensions(image, edge) {
  const scale = edge / Math.max(image.width, image.height)
  return [image.width, image.height].map(n => Math.max(1, Math.round(n * scale)))
}

function sample(image, detail) {
  // Size by the longer edge so portrait photos keep the same glyph scale.
  const [cols, height] = dimensions(image, detail)
  const rows = Math.max(1, Math.round(height / 1.68))
  const buffer = document.createElement('canvas')
  buffer.width = cols
  buffer.height = rows
  const ctx = buffer.getContext('2d')
  ctx.imageSmoothingQuality = 'high'
  ctx.drawImage(image, 0, 0, cols, rows)
  const pixels = ctx.getImageData(0, 0, cols, rows).data
  const tones = new Float32Array(cols * rows)
  const histogram = new Uint32Array(256)
  let count = 0
  for (let i = 0; i < tones.length; i++) {
    const p = 4 * i
    const y = .26 * pixels[p] + .64 * pixels[p+1] + .1 * pixels[p+2]
    tones[i] = y
    if (pixels[p+3] > 32) {
      histogram[Math.round(y)]++
      count++
    }
  }
  function percentile(f) {
    let total = 0
    for (let y = 0; y < 256; y++) {
      total += histogram[y]
      if (total > count * f) return y
    }
    return 0
  }
  // Limit expansion on flat or noisy images. Preserve solid black and white.
  const low = Math.min(80, percentile(.02))
  const high = Math.max(175, percentile(.98))
  const values = tones.map((y, i) => {
    const x = i % cols
    const left = x ? tones[i-1] : y
    const right = x < cols-1 ? tones[i+1] : y
    const mean = (left + right + (tones[i-cols] ?? y) + (tones[i+cols] ?? y)) / 4
    return (y + .65 * (y - mean) - low) / (high - low)
  })
  const silhouette = count > 0 && count < tones.length && percentile(.98) - percentile(.02) < 12
  return {cols, rows, values, pixels, silhouette}
}

function draw(canvas, grid, options) {
  const {cols, rows, values, pixels} = grid
  const {paper, ink, light, contrast, set} = options
  const ctx = canvas.getContext('2d')
  ctx.fillStyle = paper ? '#fffaf0' : '#101010'
  ctx.fillRect(0, 0, canvas.width, canvas.height)
  const w = canvas.width / cols
  const h = canvas.height / rows
  ctx.fillStyle = ink
  ctx.font = 'bold ' + Math.min(w * 1.62, h * 1.05) + 'px monospace'
  ctx.textBaseline = 'middle'
  ctx.textAlign = 'center'
  const ramp = alphabets[set]
  const gain = 2 ** (contrast / 55)
  for (let i = 0; i < values.length; i++) {
    const tone = grid.silhouette ? (paper ? .15 : .85) : values[i]
    const v = Math.min(1, Math.max(0, (tone - .5) * gain + .5 + light / 100))
    const density = paper ? 1-v : v
    const glyph = ramp[Math.round(density * (ramp.length-1))]
    if (glyph === ' ') continue
    ctx.globalAlpha = pixels[4*i+3] / 255 * (.48 + density * .52)
    ctx.fillText(glyph, (i % cols + .5)*w, (Math.floor(i/cols) + .5)*h, w)
  }
  ctx.globalAlpha = 1
}
