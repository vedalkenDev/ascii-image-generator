const assert = require('node:assert/strict')
const { pathToFileURL } = require('node:url')
const { chromium } = require('playwright-core')

async function run() {
  const browser = await chromium.launch({executablePath: process.env.CHROME || '/usr/bin/chromium'})
  try {
    const page = await browser.newPage()
    const errors = []
    page.on('pageerror', error => errors.push(error.message))
    page.on('request', request => {
      if (/^https?:/.test(request.url())) errors.push(request.url())
    })
    await page.goto(pathToFileURL('index.html').href)
    await page.waitForSelector('#save:enabled')
    const png = () => page.locator('#art').evaluate(canvas => canvas.toDataURL())
    const initial = await png()
    await page.click('#original')
    assert(await page.isVisible('#source'))
    await page.click('#ascii')
    await page.click('#plus')
    await page.click('#fit')
    await page.click('#paper')
    await page.click('#sets label:nth-child(2)')
    await page.click('#inks input:nth-child(3)')
    await page.selectOption('#size','1600')
    await page.locator('#detail').press('End')
    await page.waitForFunction(() => document.querySelector('#grid').textContent.startsWith('300 '))
    assert((await png()) !== initial)
    await page.click('#reset')
    await page.waitForFunction(() => document.querySelector("#size").value === "2400" && document.querySelector("#grid").textContent.startsWith("188 "))
    assert((await png()) === initial)
    for (const [width,height] of [[100,300],[400,100]]) {
      const data = await page.evaluate(([w,h]) => {
        const canvas = document.createElement('canvas')
        canvas.width = w
        canvas.height = h
        canvas.getContext('2d').fillRect(w/4,h/4,w/2,h/2)
        return canvas.toDataURL().split(',')[1]
      },[width,height])
      await page.setInputFiles('#file',{name:width+'.png',mimeType:'image/png',buffer:Buffer.from(data,'base64')})
      await page.waitForFunction(name => document.querySelector('#filename').textContent === name,width+'.png')
      assert(await page.locator('#thumb').evaluate(img => img.naturalWidth > 0))
      assert(await page.locator('#art').evaluate(canvas => {
        const {width:w,height:h} = canvas
        const ctx = canvas.getContext('2d')
        const input = document.querySelector('#source')
        return Math.abs(w - h*input.width/input.height) <= 2 &&
          ctx.getImageData(w*.4,h*.4,w*.2,h*.2).data.some((n,i)=> i%4===0 && n>100) &&
          ctx.getImageData(0,0,1,1).data[0]===16
      }))
      const pending = page.waitForEvent('download')
      await page.click('#save')
      const download = await pending
      assert.equal(download.suggestedFilename(),width+'-ascii.png')
      const bytes = require('node:fs').readFileSync(await download.path())
      // The PNG header holds the size.
      assert.equal(Math.max(bytes.readUInt32BE(16),bytes.readUInt32BE(20)),2400)
    }
    await page.context().grantPermissions(['clipboard-read','clipboard-write'])
    await page.evaluate(async () => {
      const canvas = document.createElement('canvas')
      canvas.width = 70
      canvas.height = 30
      canvas.getContext('2d').fillRect(0,0,35,30)
      const blob = await new Promise(done => canvas.toBlob(done))
      await navigator.clipboard.write([new ClipboardItem({'image/png':blob})])
    })
    await page.keyboard.press('Control+V')
    await page.waitForFunction(() => document.querySelector('#source').width === 70, null, {timeout:5000})
    await page.setInputFiles('#file',{name:'bad.png',mimeType:'image/png',buffer:Buffer.from('invalid')})
    await page.waitForSelector('#status:text("Could not open")')
    assert(await page.isEnabled('#save'))
    await page.setViewportSize({width:360,height:760})
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    assert.deepEqual(errors,[])
    console.log('MVP smoke checks passed')
  } finally {
    await browser.close()
  }
}
run().catch(error => {console.error(error); process.exitCode=1})
