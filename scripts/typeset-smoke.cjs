// trunk build --release --features typeset-proof
// node scripts/typeset-smoke.cjs <dist> [input image] [proof.png]
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const smoke = require("./auto-adjust-smoke.cjs");

smoke(async page => {
  const input = process.argv[3] || path.join(__dirname, "../sample.png");
  const previous = await page.getAttribute("#ca-studio", "data-source");
  await page.setInputFiles("#still-input", input);
  await page.waitForFunction(({name, previous}) => {
    const studio = document.querySelector("#ca-studio");
    return studio.dataset.source !== previous && studio.dataset.name === name && !studio.disabled;
  }, {name:path.basename(input), previous});

  for (const family of ["Regular", "SemiBold"]) {
    const font = fs.readFileSync(path.join(__dirname, "../assets/IBMPlexMono-" + family + ".ttf"));
    await page.evaluate(async ({family, data}) => {
      const face = new FontFace(family, "url(data:font/ttf;base64," + data + ")");
      document.fonts.add(await face.load());
    }, {family, data:font.toString("base64")});
  }
  await page.addScriptTag({path:path.join(__dirname, "typeset.js")});

  const proof = await page.evaluateHandle(() => {
    const {type_map, studio_pixels} = window.wasmBindings;
    if (!type_map) throw new Error("Build the website with --features typeset-proof");
    for (const [length,w,h] of [[0,0,1], [3,1,1], [5,1,1], [4,0xffffffff,0xffffffff]]) {
      if (type_map(new Uint8Array(length),w,h).length) throw new Error("Invalid RGBA accepted");
    }
    const transparent = type_map(new Uint8Array(4),1,1);
    if (transparent.join() !== "0,0,180,0") throw new Error("Unexpected type_map bytes");
    // Black and white cutouts both need ink. The transparent surround stays blank.
    const cutout = document.createElement("canvas");
    cutout.width = cutout.height = 64;
    const pen = cutout.getContext("2d");
    for (const colour of ["black", "white"]) {
      pen.fillStyle = colour;
      pen.fillRect(20, 20, 24, 24);
      const result = compose(cutout);
      const ctx = result.getContext("2d");
      const paper = ctx.getImageData(0,0,1,1).data[0];
      const marked = (x,y) => ctx.getImageData(x,y,100,100).data.some(
        (value,i) => i%4 === 0 && Math.abs(value-paper) > 24);
      if (!marked(result.width/2,result.height/2) || marked(100,100))
        throw new Error(colour + " cutout lost its shape");
    }
    const {width,height} = document.querySelector("#ca-studio").dataset;
    const source = document.createElement("canvas");
    source.width = +width;
    source.height = +height;
    const pixels = new Uint8ClampedArray(studio_pixels());
    source.getContext("2d").putImageData(new ImageData(pixels,+width,+height),0,0);
    const canvas = compose(source,"auto");
    const read = c => c.getContext("2d").getImageData(0,0,c.width,c.height).data;
    const expected = read(canvas);
    if (canvas.info.count === 0) throw new Error("Proof is blank");
    function compare(other, label) {
      if (other.width !== canvas.width || other.height !== canvas.height)
        throw new Error(label + " dimensions changed");
      const actual = read(other);
      const mismatch = expected.findIndex((value,i) => value !== actual[i]);
      if (mismatch !== -1) throw new Error(label + " differs at byte " + mismatch);
    }
    compare(compose(source,"auto"), "Repeat render");
    return {canvas, compare};
  });

  const pending = page.waitForEvent("download");
  await proof.evaluate(async ({canvas}) => {
    const link = document.createElement("a");
    link.href = URL.createObjectURL(await new Promise(resolve => canvas.toBlob(resolve,"image/png")));
    link.download = "typeset-proof.png";
    link.click();
  });
  const download = await pending;
  assert.equal(download.suggestedFilename(), "typeset-proof.png");
  const png = fs.readFileSync(await download.path());
  assert.equal(png.subarray(0,8).toString("hex"), "89504e470d0a1a0a");
  const size = await proof.evaluate(async ({compare}, data) => {
    const image = new Image();
    image.src = "data:image/png;base64," + data;
    await image.decode();
    const decoded = document.createElement("canvas");
    decoded.width = image.naturalWidth;
    decoded.height = image.naturalHeight;
    decoded.getContext("2d").drawImage(image,0,0);
    compare(decoded, "Downloaded PNG");
    return [decoded.width,decoded.height];
  }, png.toString("base64"));
  if (process.argv[4]) await download.saveAs(process.argv[4]);
  console.log(input, size.join("x"), "repeat render and downloaded proof match pixel for pixel.");
}).catch(error => { console.error(error); process.exitCode = 1; });
