# Cosmic Archive - ASCII

A desktop stills converter. Drop a photo, pick a look, get glyphs you can copy or save.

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

## Looks

The sidebar is a catalog of the loaded still, not a settings form.

| Look | What you get |
| --- | --- |
| **Visor** | Block glyphs with adjustable ordered texture |
| **Blocks** | Block glyphs in the still’s own colour |
| **Crt** | Amber phosphor punctuation, terminal-style |
| **Ansi** | Letter and number glyphs in the still’s colour |
| **Dither** | Bayer stipple, occupied or empty |
| **Hatch** | Diagonal occupancy, sage phosphor |
| **Scan** | Interlace rows, teal phosphor |

The sidebar asks four things in order: **Look**, **Colour**, **Detail**, **Save**. Everything that refines the result lives behind **Tune**.

- **Look**: pick a pattern from the thumbnails, then **Cells** (square mosaic, the default), **Shaded** (cells that show glyph density) or **Chars** (glyphs).
- **Colour**: one row of palette swatches (**Source**, **Spectrum**, **Amber**, **Sage**, **Cream**, **Teal**, **Coral**, **Duo**). Hover a swatch for its name. Colour stays put when you switch looks.
- **Detail**: columns, **16–700**, default **150**.
- **Save**: PNG, SVG, TXT, JPEG, WEBP, ANSI, plus copy text or image.

## Looks and colour

A look determines the mark pattern. Colour is independent and can be used with any look. Look thumbnails reflect the active colour, mark and tuning.

Hover over a question mark next to a section or slider label for a description.

## Tune

Open **Show tuning** for everything that refines rather than chooses:

- **The current look**: its one knob (weight **0.4–4.0**, glow, or chroma), Visor texture (zero restores the original Visor marks), and invert.
- **The current palette**, when it has settings: Spectrum shift, range and image mix; Cream, Teal or Coral strength (starts at zero to keep the original palette); Duo **Ink** and **Paper** pickers.
- **The image**: auto levels, brightness, contrast and gamma, applied to the still before the look.

**Reset tuning** returns all of these to neutral. It keeps your look, palette, mark, detail and Duo colours.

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

Drop PNG, JPEG, WebP, GIF, BMP, TIFF, or SVG onto the window. On the web build you can also drag a photo in from another tab (Pinterest, a news site, a gallery). The archive reads the image file when the browser supplies one; otherwise it fetches the image URL. If that site blocks the fetch, save the photo and use **Choose still**.

There is no ImageMagick. The exe, the dmg, and the wasm build do not call `magick` and do not need it on `PATH`.

**Opening an SVG** rasterizes it in-process with [resvg](https://github.com/linebender/resvg) (paths, shapes, basic fills; long side capped at 2048px). Filters, scripts, and some text are not ImageMagick-complete. If that fails, the sidebar says to export the still as a PNG or JPEG and open that instead.

**Saving SVG** from **Save** writes the glyph grid as vector XML. That path never rasterizes and never needs magick.

File size is not the limit. After decode, the long side is capped at **2048px** so a 15MB photograph does not take the process down.

## Export

From the sidebar **Save**:

- SVG, TXT, ANSI as text or vector
- PNG, JPEG, WEBP of the theater mosaic (not the original still)
- **Copy text** - the glyph grid on the clipboard
- **Copy image** - the mosaic on the clipboard (PNG)

On the web build, downloads go straight to the browser **Downloads** folder. Sage copy reads `saved still.svg` the same way **Copy text** reads `copied text`. Desktop still asks where to put a download.

**Colour** includes **Duo**: the still is read as luma, then mapped from **Ink** to **Paper** (real RGB pickers, under **Tune**). Looks still sit on top.

**SVG** uses the theater grid: CELLS as merged `<rect>` runs, CHARS as one `<text>` row of per-cell `<tspan>`s. Fills are the same 8-bit RGB as the preview. Raster export tiles the same cells (long side about 1600px) so high columns stay abutting instead of an 8px stamp.

## Send images from other sites

**Send to ASCII** is a small browser extension. Right-click an image on any page, choose **Send to ASCII**, and it opens in the generator tab (an open one is reused). Where a site replaces the right-click menu or covers its images with an overlay, click the toolbar button, or press **Alt+Shift+A** (**Option+Shift+A** on Mac), then click the image.

It is not in the Chrome Web Store or on addons.mozilla.org yet, so both installs are manual. The **Send images** button in the generator walks through them and has the downloads. The files are in [`downloads/`](downloads/), with [`SHA256SUMS`](downloads/SHA256SUMS):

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
- Permissions: `activeTab` for the page you act on, only for that action, plus the generator site. When a site refuses to share an image (hotlink protection), the extension sends a screen capture of it, labelled `(screen)`, and the popup offers to ask for access to that one host and send the original.
- Nothing is uploaded. Images go from the page to the generator tab.

### Troubleshooting

- **No Send to ASCII item.** The site replaces the right-click menu. Use the toolbar button or the shortcut.
- **The generator does not pick the image up.** In Firefox, open the toolbar popup. If it asks for access to the generator site, allow it.
- **Shortcut does nothing.** Another extension may own it. Change it at `chrome://extensions/shortcuts`, or in Firefox under **Manage Extension Shortcuts** in `about:addons`.
- **Not sent: the site answered 403.** Choose **Allow (host) and retry** in the popup.

### Tested

Chrome for Testing (headless) runs `extension/test/e2e.mjs` against local fixtures: a plain image, an image under an overlay, a CSS background, a site with its own right-click menu, a `blob:` image, a hotlink-protected image, and refusals (junk addresses, oversized files, wrong senders, cross-origin frames, malformed posts). Live sites such as Cosmos, and Zen and other Chromium or Firefox forks, have not been tested end to end.

```bash
node scripts/build-extension.mjs     # extension/build/ and downloads/
trunk build --release --dist /tmp/dist
node extension/test/e2e.mjs --dist /tmp/dist \
  --chrome "<Chrome for Testing executable>" --playwright <dir with node_modules/playwright-core>
```

## License

Personal project for Cosmic Archive. All rights reserved unless a license file is added later.
