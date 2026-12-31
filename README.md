# ASCII Studio

Open [index.html](index.html) in a modern browser. The editor works offline with the files in this checkout. No install, server or build is required.

Choose **Open image**, drop a picture or paste one. The sample is editable. Use **Original** to compare the framing and **+** to inspect individual letters. **Download PNG** always saves the full ASCII artwork, including the background, regardless of zoom or comparison mode.

- **Detail** changes the number of characters along the long edge. Lower it for more visible marks. Increase it if the subject loses definition.
- **Brightness** and **Contrast** change the tones before character selection. Light background reverses the mapping and switches to darker inks.
- **PNG size** changes output resolution independently of detail. The long edge can be 1600, 2400 or 3600 pixels.
- New images keep the current settings. **Reset** restores all settings for the current image. Reloading clears the session.

## Why this editor

The artwork has to work at two distances. The whole frame should read as the subject, and individual marks should read as type. In the [earlier quality study](docs/validation/adaptive-quality.md), a mosaic without characters beat all 50 references on similarity measures at both tested widths. Those scores alone cannot select a good ASCII treatment.

The previous browser app spread decisions across automatic treatments, adjustment tabs, print layout and motion. For a single PNG, you only need to decide which marks describe the picture, how much detail survives, and how the ink sits on the background. The new editor keeps those decisions beside one canvas. The canvas shows a fast preview. Downloading letters the full-size artwork from the same characters and settings.

[The renderer](editor/src/picture.blood) downsamples to rectangular cells, uses a bounded percentile stretch and emphasises local edges. It maps tone to a printable character and varies its opacity. A nearly uniform transparent cutout uses alpha to preserve its silhouette. The app uses the browser's monospace font, so glyph shapes can differ across systems.

## How it is built

The editor is written in [Blood](https://blood-lang.org) and compiled to WebAssembly. [picture.blood](editor/src/picture.blood) turns pixels into characters. [studio.blood](editor/src/studio.blood) holds the state and decides what each event changes. [preview.blood](editor/src/preview.blood) draws the visible part of the artwork at screen resolution, so it keeps up with a slider. The browser letters the full-size sheet only for downloads. [page.blood](editor/src/page.blood) lists what the editor asks of the browser. WebAssembly cannot reach the page itself, so [bridge.js](editor/bridge.js) carries out those requests and forwards events.

After changing a `.blood` file, run `editor/build.sh`. It checks, tests and compiles the editor into `editor/studio.wasm.js`, which is committed so the page still opens without a build. It needs Blood 0.0.28, Clang with WebAssembly support, and `wasm-ld` from LLD or a Rust toolchain. Blood is pre-alpha and changes between releases, so `editor/package.blood` pins the version.

## Scope and verification

The editor reads PNG, JPEG, WebP, AVIF, BMP and GIF stills supported by the browser. It checks for images above 80 megapixels after decoding and limits the working image to 4096 pixels on the long edge. Very large files can exceed browser memory. Images stay in the tab. There is no project storage, animation, batch processing or extension inbox.

Run `node scripts/mvp-smoke.cjs` with playwright-core available and Chromium at `/usr/bin/chromium` or set `CHROME`. The test checks local operation, comparison, reset, aspect ratio, transparent silhouettes, PNG equality, failed imports, clipboard paste and mobile width.

The [Send to ASCII extension](LEGACY.md#browser-extension-optional) opens a picture from any page in this editor. `node extension/test/e2e.mjs` tests that with the real extension in Chromium. The header of the file lists its options.

The JavaScript version this replaced is in [editor/reference](editor/reference/index.html). `node scripts/parity.cjs` checks that both editors download identical pixels across seven pictures and five groups of settings, and that the preview matches the download. `node scripts/speed.cjs` times a redraw in each. Set `GPU=1` to use the graphics card.

Pages publishes the static editor only. The [previous application](LEGACY.md) remains in the repository. Trunk targets [legacy.html](legacy.html) for the previous WebAssembly editor. Its tests, desktop builds and documentation are separate from this MVP.

## Credits

The bundled demo is a resized JPEG of [Looking into the eyes](https://commons.wikimedia.org/wiki/File:Looking_into_the_eyes.jpg) by Shreemit27, under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). The resized image and sample adaptations use the same licence. Keep the credit and licence with shared adaptations of the sample. The image is embedded in [demo.js](editor/demo.js) to allow local canvas export from a file URL.

Interface typography uses [IBM Plex Mono](assets/IBMPlexMono-OFL.txt).
