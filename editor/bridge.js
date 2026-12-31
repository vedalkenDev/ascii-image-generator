// Connects the browser to the Blood module in studio.wasm.js, since WebAssembly can't reach the
// page itself. Each `page_*` function does what src/page.blood says. Decisions belong in Blood.
const find = selector => document.querySelector(selector)
const art = find('#art')
const source = find('#source')
const preview = art.getContext('2d')
// The full-size artwork, made for each download.
const sheet = document.createElement('canvas')
const lettering = sheet.getContext('2d')
// Blood reads these back, so keep them out of video memory.
const readable = canvas => canvas.getContext('2d', {willReadFrequently: true})
const cells = document.createElement('canvas')
const decoder = new TextDecoder()
const encoder = new TextEncoder()
let studio, state, picked, image, imageUrl

const read = (at, length) => decoder.decode(new Uint8Array(studio.memory.buffer, at >>> 0, length >>> 0))

// Takes (pointer, length) pairs for the first `count` parameters, then plain numbers.
const withText = (count, run) => (...args) => {
  const text = Array.from({length: count}, (_, i) => read(args[2*i], args[2*i+1]))
  return run(...text, ...args.slice(2*count))
}

const page = {
  // Writing the same value again would still cost a layout.
  page_text: withText(2, (at, value) => {
    const element = find(at)
    if (element.textContent !== value) element.textContent = value
  }),
  page_attr: withText(3, (at, name, value) => {
    const element = find(at)
    if (element.getAttribute(name) !== value) element.setAttribute(name, value)
  }),
  page_style: withText(3, (at, name, value) => {
    for (const element of document.querySelectorAll(at)) element.style.setProperty(name, value)
  }),
  page_get: withText(2, (at, name) => Number(name === 'devicePixelRatio' ? devicePixelRatio : find(at)[name])),
  page_put: withText(2, (at, name, value) => { find(at)[name] = value }),
  page_choice: withText(1, group => Array.from(document.getElementsByName(group)).findIndex(input => input.checked)),
  page_click: withText(1, at => find(at).click()),
  page_frame: () => requestAnimationFrame(() => send('frame')),

  async page_decode(request, sample) {
    const url = sample ? demo : URL.createObjectURL(picked)
    const img = new Image()
    img.src = url
    // Some SVGs decode but may not be read back.
    const opened = await img.decode().then(() => {
      const probe = readable(document.createElement('canvas'))
      probe.drawImage(img, 0, 0, 1, 1)
      probe.getImageData(0, 0, 1, 1)
      return true
    }).catch(() => false)
    image = img
    imageUrl = url
    call('studio_decoded', request, opened ? img.naturalWidth : 0, opened ? img.naturalHeight : 0)
    if (!sample) URL.revokeObjectURL(url)
  },
  page_place(width, height) {
    source.width = width
    source.height = height
    const ctx = readable(source)
    ctx.imageSmoothingQuality = 'high'
    ctx.drawImage(image, 0, 0, width, height)
    find('#thumb').src = imageUrl
  },
  page_pixels(width, height, out, length) {
    cells.width = width
    cells.height = height
    const ctx = readable(cells)
    ctx.imageSmoothingQuality = 'high'
    ctx.drawImage(source, 0, 0, width, height)
    new Uint8Array(studio.memory.buffer, out >>> 0, length >>> 0).set(ctx.getImageData(0, 0, width, height).data)
  },

  page_masters(ramp, rampLength, width, height, font, out, length) {
    const text = read(ramp, rampLength)
    const canvas = document.createElement('canvas')
    canvas.width = width
    canvas.height = height * text.length
    const ctx = readable(canvas)
    letter(ctx, font)
    ctx.fillStyle = '#fff'
    for (let i = 0; i < text.length; i++) ctx.fillText(text[i], width/2, height*(i + .5))
    const {data} = ctx.getImageData(0, 0, canvas.width, canvas.height)
    const bytes = new Uint8Array(studio.memory.buffer, out >>> 0, length >>> 0)
    for (let i = 0; i < bytes.length; i++) bytes[i] = data[4*i + 3]
  },
  page_show(width, height, pixels) {
    if (art.width !== width || art.height !== height) {
      art.width = width
      art.height = height
    }
    const data = new Uint8ClampedArray(studio.memory.buffer, pixels >>> 0, width * height * 4)
    preview.putImageData(new ImageData(data, width, height), 0, 0)
  },

  page_sheet(width, height, fill, fillLength, ink, inkLength, font) {
    sheet.width = width
    sheet.height = height
    lettering.fillStyle = read(fill, fillLength)
    lettering.fillRect(0, 0, width, height)
    lettering.fillStyle = read(ink, inkLength)
    letter(lettering, font)
  },
  page_mark(code, opacity, x, y, max) {
    lettering.globalAlpha = opacity
    lettering.fillText(String.fromCharCode(code), x, y, max)
  },
  page_save: withText(1, name => sheet.toBlob(blob => {
    sheet.width = sheet.height = 0
    if (!blob) return send('save-failed')
    const link = document.createElement('a')
    link.href = URL.createObjectURL(blob)
    link.download = name
    link.click()
    setTimeout(() => URL.revokeObjectURL(link.href), 30000)
  })),
  page_answer: withText(2, (id, error) => post(error ? {kind: 'ack', id, ok: false, error} : {kind: 'ack', id, ok: true}))
}

// The Send to ASCII extension talks to the page through messages the window sends itself. The
// other end is extension/src/bridge.js.
const post = message => window.postMessage({channel: 'cosmic-archive', v: 1, ...message}, location.origin)

function receive({source: from, origin, data}) {
  if (from !== window || origin !== location.origin) return
  if (data?.channel !== 'send-to-ascii' || data.v !== 1 || data.kind !== 'still' || typeof data.id !== 'string') return
  const bytes = data.bytes instanceof ArrayBuffer ? data.bytes : new ArrayBuffer(0)
  // Browsers recognise other pictures by their bytes, but SVG only by its type.
  const isText = /^\s*</.test(decoder.decode(bytes.slice(0, 64)))
  picked = new Blob([bytes], {type: isText ? 'image/svg+xml' : ''})
  call('studio_receive', data.id, typeof data.name === 'string' ? data.name : '', bytes.byteLength)
}

function letter(ctx, font) {
  ctx.font = 'bold ' + font + 'px monospace'
  ctx.textBaseline = 'middle'
  ctx.textAlign = 'center'
}

// Text arguments are copied into the module for the length of the call.
function call(name, ...args) {
  if (!studio) return
  const held = []
  const values = args.flatMap(arg => {
    if (typeof arg !== 'string') return [arg]
    const bytes = encoder.encode(arg)
    const at = studio.blood_alloc(bytes.length || 1, 16) >>> 0
    if (!at) throw Error('Out of memory')
    new Uint8Array(studio.memory.buffer, at, bytes.length).set(bytes)
    held.push([at, bytes.length || 1])
    return [at, bytes.length]
  })
  try {
    studio[name](state, ...values)
    for (const [at, length] of held) studio.blood_free(at, length)
  } catch (error) {
    fail(error)
  }
}
const send = event => call('studio_event', event)
const open = file => {
  if (!file) return
  picked = file
  call('studio_open', file.name, file.type)
}

// A trapped module refuses further calls, so stop sending them.
function fail(error) {
  studio = null
  find('#status').textContent = 'The editor stopped working. Reload the page to continue.'
  find('#save').disabled = true
  console.error(error)
}

async function start() {
  const bytes = Uint8Array.from(atob(studioWasm), c => c.charCodeAt(0))
  const {instance} = await WebAssembly.instantiate(bytes, {env: page})
  studio = instance.exports
  studio.__wasm_call_ctors?.()
  state = studio.studio_start()

  const controls = find('#controls')
  for (const button of document.querySelectorAll('button[type=button]')) {
    button.onclick = () => send('click ' + button.id)
  }
  controls.oninput = event => send(event.target.id === 'detail' ? 'input detail' : 'input')
  controls.onreset = () => send('reset')
  controls.onsubmit = event => {
    event.preventDefault()
    send('submit')
  }
  find('#file').onchange = event => {
    open(event.target.files[0])
    event.target.value = ''
  }
  new ResizeObserver(() => send('resize')).observe(find('#viewport'))
  find('#viewport').onscroll = () => send('scroll')
  window.ondragover = event => {
    event.preventDefault()
    send('drag')
  }
  window.ondragleave = event => {
    if (!event.relatedTarget) send('drag-end')
  }
  window.ondrop = event => {
    event.preventDefault()
    send('drag-end')
    open(event.dataTransfer.files[0])
  }
  // Chromium has no window.onpaste.
  document.addEventListener('paste', event => open(event.clipboardData.files[0]))
  // The extension only runs on the published page. A page opened from disk has no origin to check.
  if (location.origin !== 'null') {
    window.addEventListener('message', receive)
    document.documentElement.dataset.sendToAscii = '1'
    post({kind: 'ready'})
  }
}
start().catch(fail)
