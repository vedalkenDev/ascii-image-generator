// NODE_PATH=<playwright-core parent> node scripts/library-session-smoke.cjs <Trunk dist>
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const {chromium} = require("playwright-core");

async function run(browser) {
  const page = await browser.newPage();
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  await page.route("https://archive.test/**", route => {
    const file = path.join(process.argv[2], new URL(route.request().url()).pathname.slice(1) || "index.html");
    return fs.existsSync(file) ? route.fulfill({path:file}) : route.abort();
  });
  const ready = () => page.waitForSelector("#ca-studio[data-recipe]:enabled");
  const library = () => page.click("#ca-inbox");
  const tab = name => page.click(`#inbox [data-view="${name}"]`);
  const remember = page.locator("#library-recovery input");
  const recipe = () => page.getAttribute("#ca-studio","data-recipe");
  const waitForEdit = (name, caption, recipe) => page.waitForFunction(([name, caption, recipe]) => {
    const data = document.getElementById("ca-studio").dataset;
    return data.name === name && (!recipe || data.recipe === recipe) &&
      (JSON.parse(data.layout || "{}").caption || "") === caption;
  }, [name, caption, recipe]);
  const saved = () => page.waitForSelector("#ca-studio[data-saved]",{state:"attached"});
  const edit = async (name, style = "") => {
    await page.selectOption("#inbox-style",style);
    await page.getByRole("button",{name:"Edit "+name,exact:true}).click();
    await page.waitForSelector("#inbox",{state:"hidden"});
    await page.waitForFunction(name => document.getElementById("ca-studio").dataset.name === name,name);
  };

  await page.goto("https://archive.test");
  await ready();
  const photos = await page.evaluate(() => {
    const canvas = document.createElement("canvas");
    const context = canvas.getContext("2d");
    return ["coral","silver"].map(color => {
      context.fillStyle = color;
      context.fillRect(0,0,300,150);
      return canvas.toDataURL().split(",")[1];
    });
  });
  const [a,b] = ["Coral.png","Silver.png"];
  await page.setInputFiles("#still-input",photos.map((data,i) => ({
    name:[a,b][i],mimeType:"image/png",buffer:Buffer.from(data,"base64"),
  })));
  await page.locator("#inbox-sheet [data-state=ready]").nth(1).waitFor();
  assert.equal(await remember.isChecked(),false);
  await remember.check();
  await edit(a,"3");
  await page.waitForFunction(() => document.querySelector("#ca-state").textContent.includes("Amber CRT"));
  const amber = await recipe();
  await page.click("#ca-studio");
  await page.click("#studio [aria-label=Layout]");
  await page.click("#studio-type summary");
  await page.fill("#studio [name=caption]","First print");
  await page.press("#studio [name=caption]","Tab");
  await waitForEdit(a,"First print",amber);
  await saved();
  await page.click("#studio #save");
  await page.getByText("Edition saved in this browser.").waitFor();
  await page.click("#studio [aria-label=Library]");
  await page.getByRole("button",{name:"Duplicate"}).click();
  await page.getByRole("button",{name:"First print copy"}).waitFor();
  await page.getByRole("button",{name:"Back to Studio"}).click();
  await page.click("#back");

  await library();
  await tab("looks");
  await page.fill("#library-looks #ca-recipe-name","Warm");
  await page.click("#ca-recipe-save");
  assert.equal(await page.innerText("#ca-recipe-list option:checked"),"Warm");
  await tab("pictures");
  await edit(b,"2");
  await page.waitForFunction(amber => document.querySelector("#ca-studio").dataset.recipe !== amber,amber);
  const terminal = await recipe();
  await waitForEdit(b,"",terminal);
  await saved();
  await page.reload();
  await waitForEdit(b,"",terminal);
  assert.equal(await page.locator("dialog[open]").count(),0);
  await library();
  await edit(a);
  await waitForEdit(a,"First print",amber);
  await saved();
  await page.reload();
  await waitForEdit(a,"First print",amber);
  await library();
  await edit(b,"editor");
  await waitForEdit(b,"",amber);
  await saved();
  await library();
  await page.getByRole("button",{name:"Remove "+b,exact:true}).focus();
  await page.keyboard.press("Enter");
  await page.waitForSelector("#inbox-undo:visible");
  await page.waitForFunction(async () => {
    const store = await import("/studio/archive.js");
    return !(await store.read("draft")) && (await store.read("picture-edits"))?.items.length === 1;
  });
  await edit(a);
  await waitForEdit(a,"First print",amber);
  await saved();
  // Hold the recovered pixels until the user has opened a different file.
  await page.addInitScript(() => {
    const read = Blob.prototype.arrayBuffer;
    Blob.prototype.arrayBuffer = async function () {
      if (this.size === 300*150*4 && !this.type) {
        Blob.prototype.arrayBuffer = read;
        await new Promise(resolve => { window.releaseDraft = resolve; });
      }
      return read.call(this);
    };
  });
  await page.reload();
  await page.waitForFunction(() => !!window.releaseDraft);
  await page.setInputFiles("#still-input",{name:"New.png",mimeType:"image/png",buffer:Buffer.from(photos[1],"base64")});
  await waitForEdit("New.png","");
  await page.evaluate(async () => {
    window.releaseDraft();
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
  assert.equal(await page.getAttribute("#ca-studio","data-name"),"New.png");
  await library();
  await remember.uncheck();
  await page.waitForFunction(async () => {
    const store = await import("/studio/archive.js");
    return !(await store.read("draft")) && !(await store.read("picture-edits"));
  });
  await page.reload();
  await ready();
  await page.waitForSelector("#ca-panel[data-demo]");
  await library();
  assert.equal(await remember.isChecked(),false);
  await tab("projects");
  await page.getByRole("button",{name:"First print copy"}).waitFor();
  await tab("looks");
  assert.equal(await page.innerText("#ca-recipe-list option:checked"),"Warm");
  assert.deepEqual(errors,[]);
  console.log("Library navigation, project duplication, saved looks, recovery, preview priority, removal and opt-out passed.");
}

(async () => {
  const browser = await chromium.launch({headless:true,executablePath:process.env.CHROME,args:["--enable-unsafe-swiftshader"]});
  try { await run(browser); } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
