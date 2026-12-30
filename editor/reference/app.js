const $ = id => document.getElementById(id)
const form = $('controls')
const source = $('source')
const art = $('art')
const viewport = $('viewport')
const inks = [
  ['Ivory', '#fff0cf', '#201e19'], ['Amber', '#ff923e', '#bd4600'],
  ['Mint', '#81f4bc', '#007c55'], ['Blue', '#79bfff', '#1658b2'],
  ['Lavender', '#c6a2ff', '#6733a9'], ['Rose', '#ff859c', '#ba2048']
]
inks.forEach(([name], i) => {
  const input = document.createElement('input')
  input.type = 'radio'
  input.name = 'ink'
  input.value = i
  input.defaultChecked = i === 0
  input.title = name
  input.setAttribute('aria-label', name)
  $('inks').append(input)
})

let grid, zoom = 1, request = 0, frame
function fit() {
  const scale = Math.min(viewport.clientWidth / art.width, viewport.clientHeight / art.height) * zoom
  for (const canvas of [source, art]) {
    canvas.style.width = art.width * scale + 'px'
    canvas.style.height = art.height * scale + 'px'
  }
  $('fit').textContent = zoom === 1 ? 'Fit' : zoom * 100 + '%'
  $('minus').disabled = zoom === 1
  $('plus').disabled = zoom === 4
}
function magnify(value) {
  zoom = value
  fit()
  viewport.scrollLeft = (viewport.scrollWidth - viewport.clientWidth)/2
  viewport.scrollTop = (viewport.scrollHeight - viewport.clientHeight)/2
}
new ResizeObserver(fit).observe(viewport)
$('minus').onclick = () => magnify(zoom / 2)
$('plus').onclick = () => magnify(zoom * 2)
$('fit').onclick = () => magnify(1)

function compare(original) {
  source.hidden = !original
  art.hidden = original
  $('original').setAttribute('aria-pressed', original)
  $('ascii').setAttribute('aria-pressed', !original)
}
$('original').onclick = () => compare(true)
$('ascii').onclick = () => compare(false)

function render() {
  cancelAnimationFrame(frame)
  const paper = $('paper').checked
  $('stage').style.background = paper ? '#fffaf0' : '#101010'
  const colours = inks.map(row => row[paper ? 2 : 1])
  Array.from(form.elements.ink).forEach((input,i) => {
    input.style.background = colours[i]
    input.title = i ? inks[i][0] : paper ? 'Black' : 'Ivory'
    input.setAttribute('aria-label', input.title)
  })
  for (const slider of form.querySelectorAll('[type=range]')) {
    slider.previousElementSibling.value = slider.value
    slider.style.setProperty('--amount', 100*(slider.value-slider.min)/(slider.max-slider.min)+'%')
  }
  if (!source.width) return
  for (const option of $('size').options) {
    option.text = dimensions(source, +option.value).join(' × ')
  }
  const [width,height] = dimensions(source, +$('size').value)
  art.width = width
  art.height = height
  grid ??= sample(source, +$('detail').value)
  draw(art, grid, {
    paper, ink: colours[form.elements.ink.value], set: form.elements.set.value,
    light: +$('light').value, contrast: +$('contrast').value
  })
  $('grid').textContent = grid.cols + ' × ' + grid.rows + ' characters'
  fit()
}
for (const option of $('size').options) option.value = option.text
source.width = 0
form.oninput = event => {
  if (event.target.id === 'detail') grid = null
  compare(false)
  cancelAnimationFrame(frame)
  frame = requestAnimationFrame(render)
}
form.onreset = () => {
  grid = null
  compare(false)
  cancelAnimationFrame(frame)
  frame = requestAnimationFrame(render)
}
render()

async function loadImage(file) {
  const id = ++request
  const url = file ? URL.createObjectURL(file) : demo
  $('status').textContent = 'Opening image…'
  $('save').disabled = true
  try {
    if (file && !/^image\/(png|jpeg|webp|avif|bmp|gif)$/i.test(file.type)) throw Error()
    const img = new Image()
    img.src = url
    await img.decode()
    if (id !== request) return
    const edge = Math.max(img.naturalWidth, img.naturalHeight)
    if (!edge || img.naturalWidth * img.naturalHeight > 80000000) throw Error()
    const scale = Math.min(1, 4096 / edge)
    source.width = Math.max(1, Math.round(img.naturalWidth * scale))
    source.height = Math.max(1, Math.round(img.naturalHeight * scale))
    const ctx = source.getContext('2d')
    ctx.imageSmoothingQuality = 'high'
    ctx.drawImage(img, 0, 0, source.width, source.height)
    $('thumb').src = url
    $('filename').textContent = file?.name || 'White tiger.jpg'
    $('credit').hidden = !!file
    grid = null
    compare(false)
    render()
    magnify(1)
    $('status').textContent = 'Drop an image here or paste from your clipboard'
  } catch {
    if (id === request) $('status').textContent = 'Could not open image. Try a PNG, JPEG or WebP up to 80 MP.'
  } finally {
    if (file) URL.revokeObjectURL(url)
    if (id === request) $('save').disabled = !source.width
  }
}
$('open').onclick = () => $('file').click()
$('file').onchange = event => {
  const file = event.target.files[0]
  if (file) loadImage(file)
  event.target.value = ''
}
window.ondragover = event => {
  event.preventDefault()
  document.body.classList.add('drag')
}
window.ondragleave = event => {
  if (!event.relatedTarget) document.body.classList.remove('drag')
}
window.ondrop = event => {
  event.preventDefault()
  document.body.classList.remove('drag')
  if (event.dataTransfer.files.length) loadImage(event.dataTransfer.files[0])
}
window.onpaste = event => {
  const file = event.clipboardData.files[0]
  if (file) loadImage(file)
}
form.onsubmit = event => {
  event.preventDefault()
  compare(false)
  render()
  const name = $('filename').textContent.replace(/\.[^.]*$/, '') + '-ascii.png'
  art.toBlob(blob => {
    if (!blob) {
      $('status').textContent = 'PNG export failed. Try a smaller size.'
      return
    }
    const link = document.createElement('a')
    link.href = URL.createObjectURL(blob)
    link.download = name
    link.click()
    setTimeout(() => URL.revokeObjectURL(link.href), 30000)
  })
}
loadImage()
