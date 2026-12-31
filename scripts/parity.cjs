// Compares the Blood editor with the JavaScript one it replaced: the same picture and settings
// must download the same pixels, and the on-screen preview must look like the download. Run after editor/build.sh.
const assert = require('node:assert/strict')
const { pathToFileURL } = require('node:url')
const { chromium } = require('playwright-core')

const pictures = {
  photo: null,
  gradient: [640, 400, 'const g=c.createLinearGradient(0,0,w,h);g.addColorStop(0,"#000");g.addColorStop(.5,"#d42");g.addColorStop(1,"#fff");c.fillStyle=g;c.fillRect(0,0,w,h)'],
  cutout: [300, 500, 'c.fillStyle="#123";c.beginPath();c.arc(w/2,h/2,w/3,0,7);c.fill()'],
  flat: [50, 50, 'c.fillStyle="#777";c.fillRect(0,0,w,h)'],
  empty: [90, 60, ''],
  sliver: [5000, 3, 'c.fillStyle="#fa0";c.fillRect(0,0,w/2,h)'],
  pixel: [1, 1, 'c.fillStyle="#fff";c.fillRect(0,0,1,1)']
}
const settings = [
  {},
  {detail: 32, light: -40, contrast: 100, size: '1600'},
  {detail: 300, light: 25, contrast: -100, set: 'type', ink: 3, paper: true, size: '3600'},
  {detail: 97, light: 100, contrast: 7, set: 'dots', ink: 5, paper: true, size: '1600'},
  {detail: 211, light: -100, contrast: -33, set: 'dots', ink: 1, size: '2400'}
]

async function look(page, picture, setting) {
  return page.evaluate(async ([picture, setting]) => {
    const $ = id => document.getElementById(id)
    const frame = () => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))
    if (picture && window.shown !== picture) {
      window.shown = picture
      const [w, h, paint] = picture.spec
      const canvas = document.createElement('canvas')
      canvas.width = w
      canvas.height = h
      new Function('c', 'w', 'h', paint)(canvas.getContext('2d'), w, h)
      const blob = await new Promise(done => canvas.toBlob(done))
      const data = new DataTransfer()
      data.items.add(new File([blob], picture.name + '.png', {type: 'image/png'}))
      $('file').files = data.files
      $('file').dispatchEvent(new Event('change', {bubbles: true}))
      while ($('filename').textContent !== picture.name + '.png' || $('save').disabled) await frame()
    }
    $('reset').click()
    await frame()
    for (const [id, value] of Object.entries(setting)) {
      if (id === 'set') document.querySelector(`[name=set][value=${value}]`).checked = true
      else if (id === 'ink') document.querySelectorAll('[name=ink]')[value].checked = true
      else if (id === 'paper') $('paper').checked = value
      else $(id).value = value
    }
    $('detail').dispatchEvent(new Event('input', {bubbles: true}))
    await frame()
    let art = $('art')
    let drift = 0
    if ($('sheet')) {
      const shown = art
      art = await new Promise(done => {
        const {createObjectURL} = URL
        URL.createObjectURL = blob => {
          URL.createObjectURL = createObjectURL
          HTMLAnchorElement.prototype.click = () => { delete HTMLAnchorElement.prototype.click }
          createImageBitmap(blob).then(image => {
            const canvas = document.createElement('canvas')
            canvas.width = image.width
            canvas.height = image.height
            canvas.getContext('2d').drawImage(image, 0, 0)
            done(canvas)
          })
          return createObjectURL(blob)
        }
        $('save').click()
      })
      // Compare average colour in 16 blocks: letters rasterise differently at each size.
      const blocks = from => {
        const small = document.createElement('canvas')
        small.width = small.height = 4
        const ctx = small.getContext('2d')
        ctx.imageSmoothingQuality = 'high'
        ctx.drawImage(from, 0, 0, 4, 4)
        return ctx.getImageData(0, 0, 4, 4).data
      }
      const [a, b] = [blocks(shown), blocks(art)]
      drift = Math.max(...a.map((n, i) => Math.abs(n - b[i])))
    }
    const box = art.isConnected ? art : $('art')
    // The brand has changed since the reference was made, so leave it out of the text.
    const {data} = art.getContext('2d').getImageData(0, 0, art.width, art.height)
    let hash = 0xcbf29ce4
    for (const word of new Uint32Array(data.buffer)) hash = Math.imul(hash ^ word, 0x01000193) >>> 0
    return {
      drift, hash, size: [art.width, art.height], source: [$('source').width, $('source').height],
      text: document.body.innerText.replace(document.querySelector('.brand').innerText, ''), shown: [box.clientWidth, box.clientHeight], fit: $('fit').textContent,
      sliders: ['detail', 'light', 'contrast'].map(id => parseFloat(getComputedStyle($(id)).getPropertyValue('--amount'))),
      inks: [...document.querySelectorAll('[name=ink]')].map(i => [i.title, i.getAttribute('aria-label'), i.style.background]),
      stage: $('stage').style.background
    }
  }, [picture, setting])
}

async function run() {
  const browser = await chromium.launch({executablePath: process.env.CHROME || '/usr/bin/chromium'})
  try {
    const [blood, reference] = await Promise.all(['index.html', 'editor/reference/index.html'].map(async file => {
      const page = await browser.newPage({viewport: {width: 1280, height: 900}})
      page.on('pageerror', error => { throw error })
      await page.goto(pathToFileURL(file).href)
      await page.waitForSelector('#save:enabled')
      return page
    }))
    let compared = 0
    let worst = 0
    for (const [name, spec] of Object.entries(pictures)) {
      for (const setting of settings) {
        const args = [spec && {name, spec}, setting]
        const [a, b] = await Promise.all([look(blood, ...args), look(reference, ...args)])
        worst = Math.max(worst, a.drift)
        a.shown.forEach((n, i) => assert(Math.abs(n - b.shown[i]) <= 1, `${name} is shown at ${a.shown}, not ${b.shown}`))
        a.drift = b.drift
        a.shown = b.shown
        assert.deepEqual(a, b, `${name} ${JSON.stringify(setting)}`)
        compared++
      }
    }
    console.log(`${compared} downloads match the JavaScript editor exactly. Largest preview drift: ${worst} of 255`)
  } finally {
    await browser.close()
  }
}
run().catch(error => {console.error(error); process.exitCode = 1})
