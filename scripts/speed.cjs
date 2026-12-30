// Times a redraw from the slider event to finished pixels, for both editors.
// GPU=1 uses the graphics card instead of Chromium's software renderer.
const { pathToFileURL } = require('node:url')
const { chromium } = require('playwright-core')

async function run() {
  const args = process.env.GPU ? ['--use-angle=gl', '--enable-gpu', '--ignore-gpu-blocklist'] : []
  const browser = await chromium.launch({executablePath: process.env.CHROME || '/usr/bin/chromium', args})
  try {
    for (const [name, file] of [['blood', 'index.html'], ['reference', 'editor/reference/index.html']]) {
      const page = await browser.newPage()
      for (const [width, height] of [[1366, 768], [2560, 1440]]) {
        await page.setViewportSize({width, height})
        await page.goto(pathToFileURL(file).href)
        await page.waitForSelector('#save:enabled')
        for (const [label, id, detail, zoom] of [
          ['brightness', 'light', 188, 0], ['brightness, max detail', 'light', 299, 0],
          ['brightness, 4x zoom', 'light', 299, 2], ['detail', 'detail', 299, 0]
        ]) {
          const times = await page.evaluate(async ([id, detail, zoom]) => {
            const $ = id => document.getElementById(id)
            $('detail').value = detail
            $('detail').dispatchEvent(new Event('input', {bubbles: true}))
            await new Promise(done => setTimeout(done, 300))
            $('fit').click()
            for (let i = 0; i < zoom; i++) $('plus').click()
            const real = window.requestAnimationFrame
            const times = []
            for (let i = 0; i < 40; i++) {
              const input = $(id)
              input.value = Number(input.value) + (i % 2 ? 1 : -1)
              const start = performance.now()
              let spent
              const drawn = new Promise(done => {
                window.requestAnimationFrame = run => real(() => {
                  const frame = performance.now()
                  run()
                  document.body.offsetHeight
                  // Reading one pixel waits for queued drawing.
                  $('art').getContext('2d').getImageData(0, 0, 1, 1)
                  spent += performance.now() - frame
                  done()
                })
              })
              input.dispatchEvent(new Event('input', {bubbles: true}))
              spent = performance.now() - start
              await drawn
              times.push(spent)
            }
            window.requestAnimationFrame = real
            return times.slice(8).sort((a, b) => a - b)
          }, [id, detail, zoom])
          const at = share => times[Math.floor(times.length * share)].toFixed(1).padStart(6)
          console.log(`${name.padEnd(10)}${`${width}x${height}`.padEnd(11)}${label.padEnd(24)}median ${at(.5)} ms  p95 ${at(.95)} ms`)
        }
      }
      await page.close()
    }
  } finally {
    await browser.close()
  }
}
run().catch(error => {console.error(error); process.exitCode = 1})
