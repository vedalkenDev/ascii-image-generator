# Cosmic Archive - ASCII

Turn a still image into characters, blocks, lines or dots in the browser or desktop app.

This is the ASCII generator for [Cosmic Archive](https://vedalken.dev): cream on near-black, visor colour as light, ASCII as the medium. It is not a photo editor.

## Download

Use it in the browser. Same looks, no install, nothing for Gatekeeper to block:

**[vedalkendev.github.io/ascii-image-generator](https://vedalkendev.github.io/ascii-image-generator/)**

Optional unsigned desktop builds are on the [v0.1.0 release](https://github.com/vedalkenDev/ascii-image-generator/releases/tag/v0.1.0):

- [Windows x64 `.exe`](https://github.com/vedalkenDev/ascii-image-generator/releases/download/v0.1.0/Cosmic-Archive-ASCII-windows-x64.exe)
- [macOS `.dmg`](https://github.com/vedalkenDev/ascii-image-generator/releases/download/v0.1.0/Cosmic-Archive-ASCII-macos.dmg) (Intel and Apple Silicon)

The Windows exe is unsigned. The macOS disk image is **unsigned and not notarized**, so current macOS will show **“Cosmic Archive ASCII.app Not Opened”**. That is Gatekeeper, not a broken app. Prefer the web build. To force the Mac app open:

1. Dismiss **Done**.
2. Open **System Settings → Privacy & Security**, scroll to **Security**.
3. Choose **Open Anyway** for Cosmic Archive ASCII, then confirm.

Or in Terminal, after you copy the app out of the disk image:

```bash
xattr -dr com.apple.quarantine "/Applications/Cosmic Archive ASCII.app"
```

A paid Apple Developer ID and notarization would remove that dialog. This repo does not have those. Linux still builds from source below.

## Styles

| Style | What you get |
| --- | --- |
| **Colour** | Shaded blocks in the still's own colour |
| **Spectrum** | Tone mapped to a light spectrum |
| **Terminal** | Green characters on a dark screen |
| **Amber CRT** | Amber punctuation with phosphor glow |
| **Newsprint** | Ordered dither in paper tones |
| **Hatch** | Pen hatching in sage |
| **Scan** | Scanlines in teal |
| **Stipple** | Cream dots sized by tone |

## Working in the web editor

Try the controls on the opening planet, or drop in your own image. **Suggest** uses the image's light, colour and edges to choose a starting point locally. Undo takes you back.

- **Columns** starts at 500 and accepts 16–700. Switch styles freely. Each remembers its edits while sharing the current column count. For extremely tall images the editor reduces the working grid to fit memory and export limits. The status shows the actual grid.
- **Adjust** lets you combine a medium and palette, change brightness, contrast and grain, and tune the current medium. For example, try Terminal with Dots. **Reset** restores the style and keeps the column count.
- **Pin A** remembers a version. Make another edit and use **A/B** to swap between them. Hold **Original** or the O key to see the source. Scroll over the artwork to zoom around the pointer. Drag to pan while zoomed, or hold Space and drag. Double-click to zoom in or fit. Double-click a slider or press Alt+Home while focused to reset that value.
- **Undo** and **Redo** track up to 64 edits. One slider drag counts as one edit. Use Ctrl or Command with Z, adding Shift to redo.
- **Save recipe** stores one set of settings per style in this browser, including columns. **Apply recipe** restores it on another image. Opening an image keeps the active settings and clears the previous image's history, comparison and inactive style edits.

## Print studio

Open **Studio** with the sample or your own image. **← Editor** returns to the image controls. Both views share a recipe and undo history. A dot on Studio marks a customised print. Loading a different image or project starts a fresh history. Everything runs locally.

- **Explore** renders eight small proofs from the current image. Lock detail, palette, tone or grain before generating six variations. Choosing a proof updates the editor too. Press effects and layout stay on the print.
- **Press** offers Photocopy, Riso, Dot matrix, Thermal and Teletext. They process the source image directly. Choose **Editor** to return to the selected ASCII recipe. Under **Keep original**, preserve the centre or edges of the photograph. Move the soft mask with Centre X and Y and adjust its radius. This works on prints and motion clips.
- **Layout** sets the aspect ratio, crop, position, paper, caption, type, edition number and registration marks. **Download PNG** exports the canvas at 2400 pixels on the long edge. The main editor retains its own export settings.
- **Archive** holds named snapshots in this browser profile. An edition includes the working image (up to 2048 pixels on the long edge), recipe, layout and recent Studio export names. Restore an edition, duplicate or star it, or apply its settings to another image with **Remix settings**. **Save edition** always makes a new snapshot. An opt-in recovery switch keeps one draft for uploaded stills. After a reload open Studio to recover it. Turning off recovery removes the draft. Clearing site storage removes local editions. Back up important editions separately.
- **Archive → Project and style files** saves a `.cosmic` project with the working image, recipe and layout. The file excludes undo history and video. A `.cosmic-style` file saves the recipe, press settings and mask without the photo or captions. Choose **Open project or style** on another machine to restore a print or apply the style to the current image.
- **Motion** plays a still, a local video or an explicitly enabled camera through the selected treatment. **Stop**, leaving Motion and hiding the tab release the camera. **Source only** keeps the grain pattern fixed. Export short silent GIFs or use WebM and MP4 where the browser supports recording. Output targets 30 frames at 10 fps, up to 640 pixels on the long edge. Video recording follows real time and can vary with device speed. Input video and camera streams are never saved to the archive.

Studio requires a modern browser with module workers and OffscreenCanvas. Camera use requires a secure context and browser permission. The print worker runs only while Studio is open. Full-size image composition and the original editor still run on the main thread.

## Run on Linux

Needs a Rust toolchain (`rustup`).

```bash
git clone https://github.com/vedalkenDev/ascii-image-generator.git
cd ascii-image-generator
cargo run --release
```

The web target is the same crate. `trunk build --release` writes `dist/`.

Open a still from the sidebar, or pass a path:

```bash
cargo run --release -- sample.png
```

Drop PNG, JPEG, WebP, GIF, BMP, TIFF, or SVG onto the window. On the web build you can also drag a photo in from another tab (Pinterest, a news site, a gallery). The archive reads the image file when the browser supplies one; otherwise it fetches the image URL. If that site blocks the fetch, save the photo and use **Open image**.

There is no ImageMagick. The exe, the dmg, and the wasm build do not call `magick` and do not need it on `PATH`.

**Opening an SVG** rasterizes it in-process with [resvg](https://github.com/linebender/resvg) (paths, shapes, basic fills; long side capped at 2048px). Filters, scripts, and some text are not ImageMagick-complete. If that fails, the sidebar says to export the still as a PNG or JPEG and open that instead.

**Saving SVG** from **Export** writes the glyph grid as vector XML. That path never rasterizes and never needs magick.

File size is not the limit. After decode, the long side is capped at **2048px** so a 15MB photograph does not take the process down.

## Export

The arrow beside **Export** opens format and size options. Choose an image (PNG, JPEG or WebP), vector (SVG) or text (TXT or ANSI). You can also copy the rendered image or the character grid.

Size targets the long edge at **1600**, **3200** (default) or **4800** pixels. The editor rounds up to whole cells and shows the actual dimensions before export. A 500-column landscape can therefore be 3500 pixels wide at the 3200 setting. Zoom and pan only affect the preview. In Export options, **Preview file and size** encodes the current file and shows its byte count. Download the same bytes from this view. Text previews show up to 16 KiB of source.

PNG, WebP and SVG can leave the background transparent. Areas covered by solid cells remain opaque. JPEG uses a solid background. Text uses the grid dimensions and ignores size and background settings.

## Send images from other sites

**Send to ASCII** is a small browser extension. Right-click an image on any page, choose **Send to ASCII**, and it opens in the generator tab (an open one is reused). Where a site replaces the right-click menu or covers its images with an overlay, click the toolbar button, or press **Alt+Shift+A** (**Option+Shift+A** on Mac), then click the image.

It is not in the Chrome Web Store or on addons.mozilla.org yet, so both installs are manual. The **Install ASCII** button in the generator walks through them and has the downloads. The files are in [`downloads/`](downloads/), with [`SHA256SUMS`](downloads/SHA256SUMS):

| File | SHA-256 |
| --- | --- |
| `send-to-ascii-chromium.zip` | `a324e1f2eb12fe5d44cc8f804eb251d0b8b3505c532c8d34dff53c6cdaa27718` |
| `send-to-ascii-firefox.zip` | `034224db4eabcd1af6e414e383fe615f51bb5ae18ff278c811d924e99af16110` |

### Chrome, Edge, Brave, Arc (Chromium 121 or later)

1. Download `send-to-ascii-chromium.zip` and unzip it somewhere it can stay. The browser loads it from that folder.
2. Open `chrome://extensions` (paste it; pages cannot link to it).
3. Turn on **Developer mode**.
4. **Load unpacked**, then select the unzipped folder.

It stays installed across restarts. Chrome may remind you that developer extensions are on.

### Firefox, Zen (Firefox 140 or later)

1. Download `send-to-ascii-firefox.zip`. Leave it zipped.
2. Open `about:debugging#/runtime/this-firefox`.
3. **Load Temporary Add-on**, then select the ZIP.

Firefox removes unsigned add-ons when it restarts, so this install is **temporary**. A permanent install needs a copy signed by Mozilla, which this one is not yet. Developer Edition, Nightly and ESR can keep it after `xpinstall.signatures.required` is set to `false` in `about:config`; release Firefox cannot.

To sign it (needs AMO API credentials, which this repo does not have):

```bash
npx web-ext sign --channel=unlisted --source-dir extension/build/firefox \
  --api-key="$AMO_JWT_ISSUER" --api-secret="$AMO_JWT_SECRET"
```

The signed `.xpi` can then be linked from the site, and Firefox shows its normal install prompt.

### What it can and cannot read

- It sends the image the page actually shows: the chosen `srcset` candidate, a CSS background, or a `blob:` image (read inside the page). It does not guess at larger originals a site does not serve.
- Images up to 25 MB. Larger ones, and addresses that return a web page instead of an image, are refused with a message in the toolbar popup.
- Permissions: `activeTab` for the page you act on, only for that action, plus the generator site. It only ever sends the image file itself, never a screenshot, so badges, buttons and captions a site draws over an image stay out of the art. When a site refuses to share the file (hotlink protection), nothing is sent: the popup offers to ask for access to that one host and send the original.
- Nothing is uploaded. Images go from the page to the generator tab.

### Troubleshooting

- **No Send to ASCII item.** The site replaces the right-click menu. Use the toolbar button or the shortcut.
- **The generator does not pick the image up.** In Firefox, open the toolbar popup. If it asks for access to the generator site, allow it.
- **Shortcut does nothing.** Another extension may own it. Change it at `chrome://extensions/shortcuts`, or in Firefox under **Manage Extension Shortcuts** in `about:addons`.
- **Not sent: the site answered 403.** Choose **Allow (host) and retry** in the popup.

### Tested

Chrome for Testing (headless) runs `extension/test/e2e.mjs` against local fixtures: a plain image, an image under an overlay, a CSS background, a site with its own right-click menu, a `blob:` image (each checked byte for byte), a hotlink-protected image under page badges and buttons (refused, never imported), cancelling a read, and refusals (junk addresses, oversized files, wrong senders, cross-origin frames, malformed posts). Live sites such as Cosmos, and Zen and other Chromium or Firefox forks, have not been tested end to end.

```bash
node scripts/build-extension.mjs     # extension/build/ and downloads/
trunk build --release --dist /tmp/dist
node extension/test/e2e.mjs --dist /tmp/dist \
  --chrome "<Chrome for Testing executable>" --playwright <dir with node_modules/playwright-core>
```

## License

Personal project for Cosmic Archive. All rights reserved unless a license file is added later.
