// node scripts/direction-smoke.cjs DIST INPUT OUTPUT
const {chromium} = require('playwright-core');
const path = require('node:path');
const fs = require('node:fs');
const assert = require('node:assert/strict');
const {createHash} = require('node:crypto');
const [dist, input, output] = process.argv.slice(2);

async function run() {
  fs.mkdirSync(output, {recursive:true});
  const browser = await chromium.launch({headless:true, executablePath:process.env.CHROME});
  try {
    const page = await browser.newPage({viewport:{width:1280,height:800},reducedMotion:'reduce'});
    const errors = [];
    page.on('pageerror',e => errors.push(e.message));
    await page.route('**/*',route => {
      const url = new URL(route.request().url());
      const file = path.join(dist, url.pathname==='/'?'index.html':url.pathname);
      return url.origin==='https://ascii.test' && fs.existsSync(file) ? route.fulfill({path:file}) : route.abort();
    });
    await page.goto('https://ascii.test/');
    await page.waitForSelector('#ca-studio[data-recipe]:enabled');
    await page.setInputFiles('#still-input',input);
    await page.waitForFunction(name=>document.querySelector('#ca-studio').dataset.name===name,path.basename(input));
    const styles = await page.locator('.ca-style[data-glyph]').evaluateAll(els=>els.map(el=>el.dataset.glyph));
    assert.equal(styles.length,8);
    const outputs = new Map();
    // Start away from the automatic Colour treatment, then revisit a
    // cached style to catch state leaking from the intervening selections.
    for(const slug of [...styles.slice(1),styles[0],styles[1]]) {
      await page.locator('[data-glyph="'+slug+'"]').click();
      await page.waitForFunction(id=>document.querySelector('#ca-studio').dataset.recipe.split('|')[1]===id,slug);
      const [download] = await Promise.all([page.waitForEvent('download'),page.click('#ca-export')]);
      const bytes = fs.readFileSync(await download.path());
      assert.equal(bytes.toString('ascii',1,4),'PNG');
      assert.ok(Math.max(bytes.readUInt32BE(16),bytes.readUInt32BE(20))>=3000);
      const digest = createHash('sha256').update(bytes).digest('hex');
      if(outputs.has(slug)) assert.equal(digest,outputs.get(slug));
      outputs.set(slug,digest);
      fs.writeFileSync(path.join(output,slug+'.png'),bytes);
    }
    assert.equal(new Set(outputs.values()).size,8);
    assert.deepEqual(errors,[]);
    console.log('Eight distinct full-resolution exports and a repeatable style switch passed.');
  } finally {await browser.close();}
}
run().catch(error=>{console.error(error);process.exitCode=1;});
