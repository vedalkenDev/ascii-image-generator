// node scripts/quality-review-smoke.cjs REPORT (a paired benchmark)
const {chromium} = require('playwright-core');
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const {pathToFileURL} = require('node:url');

async function run() {
  const browser = await chromium.launch({headless:true, executablePath:process.env.CHROME});
  try {
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    const url = pathToFileURL(path.resolve(process.argv[2],'quality-review.html'));
    url.hash = 'reportId=smoke';
    await page.context().setOffline(true);
    const save = async () => {
      const [download] = await Promise.all([page.waitForEvent('download'),page.click('#save')]);
      return JSON.parse(fs.readFileSync(await download.path()));
    };
    for (const count of [10,50]) {
      await page.goto("about:blank");
      await page.goto(url.href);
      await page.click('[data-round="'+count+'"]');
      for (let n=0;n<count;n++) {
        await page.waitForSelector('[data-vote=left]:enabled');
        const pair = await page.locator('#pair img').evaluateAll(images => images.map(img=>img.getAttribute('src')));
        assert.equal(pair.length,2);
        assert.notEqual(pair[0],pair[1]);
        assert.equal(pair[0].split('/')[1],pair[1].split('/')[1]);
        if (n===0) {
          await page.keyboard.press('v');
          await page.keyboard.press('4');
          await page.keyboard.press('ArrowLeft');
          const partial = await save();
          assert.equal(partial.votes.length,1);
          assert.equal(partial.votes[0].choice,pair[0].split('/')[0]);
          assert.equal(partial.votes[0].criterion,'texture');
          assert.equal(partial.votes[0].scale,'96');
        } else {
          await page.keyboard.press('t');
        }
      }
      const result = await save();
      assert.equal(result.roundSize,count);
      assert.equal(new Set(result.votes.map(v=>v.id)).size,count);
      assert.equal(result.votes.filter(v=>v.choice==='tie').length,count-1);
    }
    assert.deepEqual(errors,[]);
    console.log('Offline short and full reviews, keyboard, random sides and partial downloads passed.');
  } finally {await browser.close();}
}
run().catch(error=>{console.error(error);process.exitCode=1;});
