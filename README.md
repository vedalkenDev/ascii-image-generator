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

Try the controls on Alpenglow, the opening mountain landscape, or drop in your own image. Photos open as editable characters in their original colours. Automatic looks adjust to each photo and crop. They use shadow detail, straight edges and foreground contrast to guide exposure and character placement. The renderer checks strokes against neighbouring characters in up to two passes. When two characters fit a contour about equally well, local patterns such as repeated rows, crossing fibres or straight corners guide the choice. These cues describe texture and cannot identify a material with certainty.

In automatic source colour, the renderer estimates how much light each glyph contributes and checks the result against the original at several scales. It adjusts the colour of existing marks to keep silhouettes readable and preserve tonal separation. Manual Focus, custom character ramps and explicit dithering bypass this colour correction. It reduces marks in quiet dark backgrounds and rolls off bright highlights. For frontal portraits, it uses local contrast to locate eyes and lips and can also emphasise brows and the nose. Low-confidence matches fall back to the wider face treatment. See the [quality benchmark](docs/validation/adaptive-quality.md).

The web styles vary the density of marks without changing the number of columns. Colour and Spectrum use different contrast curves, Terminal and Amber CRT can pair adjacent strokes and vary long runs, Newsprint and Hatch emphasise edges before screening, Scan carries detail from skipped rows and Stipple opens up shadows. A recurring dark border can leave more empty space around a contrasting subject. Manual Focus, custom ramps, explicit dithering, grain, inversion and switching off auto levels bypass this pass.

Save an automatic look to reuse your adjustments across pictures. The editor recalculates the treatment for each picture, including Library previews and batch exports. Manual Focus takes priority. Choosing a fixed style keeps that treatment for subsequent imports.

The [frontal face detector](src/ascii/face.rs) and [person segmentation model](src/ascii/person.rs) run locally in the browser using a bundled [OpenCV cascade](https://github.com/opencv/opencv/blob/4.10.0/data/lbpcascades/lbpcascade_frontalface.xml) and MediaPipe Selfie Segmenter under the [Apache 2.0 licence](studio/opencv-license.txt). They estimate where to preserve detail. They do not identify people. Saved looks omit detected locations and masks. Detection can miss small or obscured faces and mistake objects for people.

The web renderer averages the pixels covered by each cell, including partial pixels at the edges. This keeps thin features visible at low Detail. Terminal and Amber CRT also lift shadow detail and order their default characters by ink coverage. Saved looks keep their settings, but renders can differ from earlier versions. Custom characters keep the order you entered.

- Choose **Crop** to frame the picture before conversion. Drag a corner to resize, drag inside to move, or use the arrow keys. Hold Shift for larger steps. Choose a ratio or leave it free. **Apply crop** adds one undo step. To undo a crop later, reopen **Crop**, select **Full frame** and apply. Projects keep the full working image. Saved looks leave each picture’s framing alone.
- **Detail** starts on **Auto**, fitting the character count to the displayed image. Move the slider or enter 16–700 columns to lock the value. Above 320 columns, tone adjustments use a lighter preview while you drag. Release to see the full detail. Copy and export use the full detail. Select **Auto** to follow the screen size again. The style strip previews each treatment on your current image. Each remembers its edits while sharing the current column count. For extremely tall images the editor reduces the working grid to fit memory and export limits. The status shows the actual grid.
- **Adjust** shows controls that apply to the selected treatment, one group at a time. Start with brightness, contrast and focus in **Basics**, or switch to **Shape**, **Colour** or **Texture**. For example, try Terminal with Dots. **Reset** restores the style and keeps the column count.
- In **Adjust → Shape**, choose **Chars** under **Mark** and open **Characters**. Pick a character set to preview it immediately. Edit **Custom characters** from light to dense using 2 to 95 printable ASCII characters. Spaces count. **Reset characters** restores the standard set.
- Open **Adjust → Basics → Focus → Pick on image** and click or tap your subject. This sets **Focus strength** to 50% if it was off. Use **Left to right** and **Top to bottom** for fine adjustments. **Radius** changes its size. Set the strength to zero to turn the effect off. Saved looks keep the position relative to each picture.
- Choose **Adjust → Basics → Focus → Paint focus** to keep several areas sharp. Drag across each subject, then choose **Done**. Each stroke is one edit. **Radius** controls how far the protection extends and **Focus strength** softens the surroundings. **Clear** removes the painted areas. Saved and shared looks include the brush pattern, which scales to the next picture.
- Raise **Edge emphasis** to separate tones along boundaries. Turn on **Follow contours** to trace strong edges. Include `-`, `|`, `/`, and `\` in a custom set for all four directions. Flat areas and missing directions use the tone of the cell.
- For dithering, choose **Grid** (Ordered Bayer), **Fine grain** (Floyd–Steinberg), or **Bold grain** (Atkinson). **Off** removes dithering. **Medium default** restores the medium's original pattern.
- Under **Adjust → Colour → Palette**, hover over a colour or hold a swatch on a touchscreen to preview it. Move away or lift your finger to revert. Click or tap to apply. With a keyboard, use the arrow keys to preview palettes, Enter to apply and Escape to cancel.
- Choose **Gradient** to preview gradient swatches and adjust shadows, midtones and highlights individually. **Undo** reverses a swatch change in one step.
- On touchscreens, pinch to zoom and drag with two fingers to pan. Press and hold the artwork, hold **Original**, or hold the **O** key to see the source. Release to return to your edit. Scroll over the artwork to zoom around the pointer. Hold **Alt** or **Option** while scrolling to change detail. Drag to pan while zoomed, or hold Space and drag. Double-click to zoom in or fit. Double-click a slider or press Alt+Home while focused to reset that value.
- Press **H** or choose **? → Hide controls** to focus on the artwork. Press **Esc** or **H**, or select **×**, to show the controls again.
- **Undo** and **Redo** track up to 64 edits. One slider drag counts as one edit. Use Ctrl or Command with Z, adding Shift to redo. Open the arrow beside **Undo** to see this picture’s edit history. Choose a thumbnail to jump to that edit. You can jump forward again until you make a new edit. History resets when you open another picture.
- Under **Adjust**, enter a name and choose **Save look**. The browser stores the column count, characters, palette, and dithering with the look. Each saved look shows your current picture. Click its preview to apply it, or use **Undo** to return to your previous settings. Older quick saves appear alongside named looks.

- Choose **Share current look** in Adjust or **Share** on a saved look. Copy a link or download a `.cosmic-look` file. Both include the editor settings, including custom characters. Your picture, crop, look name and print layout stay local.
- Open a shared link, or choose **Import look** to paste a link or open a file. Preview it on your picture, then choose **Apply** to change the picture or **Save locally** to keep the look for later.

Once you choose or edit a look, the next image keeps it. A manual Detail value locks the column count independently. Opening an image clears the previous picture’s history and inactive style edits.

## Finish

Select **Finish** to adjust the print on the canvas. The style strip, Library, Undo and Redo stay available. Press **Esc** or select **Adjust** to return to the unframed image. A dot on Finish marks a customised print. Loading a different image or project starts a fresh history. Everything runs locally.

- **Styles** renders eight small proofs from the current image. Lock detail, palette, tone or grain before generating six variations. Choosing a proof updates the editor too. Print effects and layout stay on the print.
- **Effects** offers Photocopy, Riso, Dot matrix, Thermal and Teletext. They process the source image directly. Choose **Editor** to return to the selected ASCII recipe. Under **Keep original**, preserve the centre or edges of the photograph. Move the soft mask with Centre X and Y and adjust its radius. This works on prints and motion clips.
- **Layout** sets the aspect ratio, crop, position, paper, caption, type, edition number and registration marks. **Download print PNG** exports the visible layout at the shared export size. Transparent padding leaves the designed paper intact.
- **Library → Projects** holds named snapshots in this browser profile. An edition includes the working image (up to 2048 pixels on the long edge), recipe, layout and recent print export names. Restore an edition, duplicate or star it, or apply its settings to another image with **Remix settings**. **Save edition** always makes a new snapshot. Enable **Remember my last picture** in Library to restore the latest edit after a reload and remember each Library picture’s settings. Choosing a specific preview overrides the remembered look. Turning recovery off clears the draft and per-picture edits. Saved projects remain. Clearing site storage removes local editions. Back up important editions separately.
- **Finish → Files** saves a `.cosmic` project with the working image, recipe and layout. The file excludes undo history and video. A `.cosmic-style` file saves the recipe, press settings and mask without the photo or captions. Choose **Open project or style** on another machine to restore a print or apply the style to the current image.
- Choose **Motion** to compare movement previews on your image. Pick **Exposure wave**, **Print flicker** or **Reconstruct**, then select **Play**. Reconstruct slides rows of characters into place, holds the image and unwinds. Print effects move strips of the finished print. **Stop** returns to the still. Switch directly to **Adjust** or **Finish** at any time. Select a local video or choose **Start camera** to animate another source. **Source only** keeps the grain pattern fixed. Stopping, leaving Motion or hiding the tab disconnects the camera. Video and camera inputs stay out of saved projects.
- Motion keeps your detail setting. Choose **GIF**, **WebM** or **MP4** to download a silent three-second clip. The long edge defaults to 1920 pixels. Select 1280 or 960 for smaller files. Each clip contains 30 frames at 10 fps. MP4 and WebM require browser support for the corresponding video encoder. If unavailable, choose GIF.

Finish requires a modern browser with module workers and OffscreenCanvas. Camera use requires a secure context and browser permission. The editor and Finish share a worker for previews and print rendering. Full-size image composition and the original editor still run on the main thread.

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

Drop PNG, JPEG, WebP, GIF, BMP, TIFF, or SVG onto the window. The web build can also take pictures from other sites, described in [Bring in pictures from other sites](#bring-in-pictures-from-other-sites).

There is no ImageMagick. The exe, the dmg, and the wasm build do not call `magick` and do not need it on `PATH`.

**Opening an SVG** rasterizes it in-process with [resvg](https://github.com/linebender/resvg) (paths, shapes, basic fills; long side capped at 2048px). Filters, scripts, and some text are not ImageMagick-complete. If that fails, the sidebar says to export the still as a PNG or JPEG and open that instead.

**Saving SVG** from **Export** writes the glyph grid as vector XML. That path never rasterizes and never needs magick.

File size is not the limit. After decode, the long side is capped at **2048px** so a 15MB photograph does not take the process down.

## Export

The arrow beside **Export** opens format and size options. Choose an image (PNG, JPEG or WebP), vector (SVG) or text (TXT or ANSI). You can also copy the rendered image or the character grid.

The editor, Finish and Library ZIP share one size setting. Use **Size** in Finish or during batch selection to change it. The default size mode targets the long edge at **1600**, **3200** (default) or **4800** pixels. The editor rounds up to whole cells and shows the actual dimensions before export. A 500-column landscape can therefore be 3500 pixels wide at the 3200 setting. Zoom and pan only affect the preview. In Export options, **Preview file and size** encodes the current file and shows its byte count. Download the same bytes from this view. Text previews show up to 16 KiB of source.

Choose **Custom** to enter an exact width and height, or **Print** for A4, A5 or US Letter in portrait or landscape. Both modes centre the entire artwork and pad the remaining space. Exact canvases support up to 12 megapixels and 16,383 pixels per side. Print presets calculate dimensions at 300 ppi. PNG and JPEG also include the print density in the file.

PNG, WebP and SVG can leave the background transparent. Areas covered by solid cells remain opaque. JPEG uses a solid background. Text uses the grid dimensions and ignores size and background settings.

## Bring in pictures from other sites

The web build needs no extension for this.

- **Drag** a picture from another tab onto the editor.
- **Paste** a copied picture, a picture's address, a Pinterest pin address (`pinterest.com/pin/...`) or a Cosmos element address (`cosmos.so/e/...`).
- **Library** collects many pictures at once. See [Collect many pictures](#collect-many-pictures).
- The arrow beside **Open image** (or **Replace**) opens two more options. **Pick for ASCII** lets you select a picture on Pinterest or Cosmos even when buttons or badges cover it. See [Pick a picture with a bookmark](#pick-a-picture-with-a-bookmark).
- **Share screen to crop** shows a tab, window or screen you pick as a live preview in the editor. Drag over the part you want, then choose **Use selection**, or choose **Use whole frame**. Either one takes the picture as it looks at that moment and stops sharing.

You select on the preview, so the pointer stays off the original page and its hover controls can fade. The preview keeps updating and the dialog shows **Sharing live** until you stop. **Stop sharing** in the dialog keeps the current frame so you can crop it without sharing. **Cancel** or **Esc** stops sharing and discards the capture, and so does the browser's own stop button. Pick a tab or window where you can, because sharing the screen that holds the editor shows the editor too.

If a badge never leaves the picture, copy the public Pinterest pin or Cosmos element address and paste it while the capture dialog is open. The dialog closes, sharing stops and the editor loads the picture from the link.

If Cosmos stops a drag before it reaches the editor, you can still import the picture. Open the element, copy its web address and paste it here, or choose **Share screen to crop**.

The editor tries a larger copy of the picture first, then the picture as supplied, then smaller copies. If one fails to load or open, it tries the next. **Cancel** stops an import, and a new one replaces it. Pictures from other sites can be up to 25 MB. When nothing works, the message offers **Capture**.

Only screen cropping requires screen sharing. If your browser cannot share a screen, take a screenshot and use **Open image**. Short `pin.it` links are not looked up. Open the pin and copy its full address.

### Pick a picture with a bookmark

Set it up once. Show your bookmarks bar (**⌘⇧B** or **Ctrl+Shift+B**), click the arrow beside **Open image** and drag **Pick for ASCII** onto the bar. If dragging does not work, expand **Bookmark help & copy code**, choose **Copy code**, add a bookmark by hand and paste the code as its address.

If you already have the single-picture bookmark, replace it once to keep picking. The older bookmark still works for one picture at a time.

1. On Pinterest or Cosmos, click **Pick for ASCII** once. The picture under the pointer gets an outline.
2. Click a picture. A tab opens to connect to ASCII. If you already have an editor open, the new tab closes itself. Otherwise it becomes the editor. Return to Pinterest or Cosmos to keep picking.
3. Scroll and click more pictures. They go to the **Library** without opening more tabs or changing your artwork. Clicks on the same picture count once per session.
4. Press **Esc** to stop and use the page's links and buttons again. Leaving the page also stops the picker.

The first picture opens in the editor unless a dialog is open or another picture is loading. In those cases it goes to the Library too. If several editors are open, the oldest takes the pictures. If it does not answer, the new tab can take over.

If you close or reload the editor, click a picture to reconnect. If the picker cannot confirm delivery, check the editor before clicking again. It never resends a picture automatically. Browsers without a shared connection can still send one picture per bookmark click.

The bookmark runs only when you click it. It sends picture addresses directly to the editor you bookmarked. Replace the bookmark if the editor's address changes.

### Collect many pictures

The **Library** reads pictures in the background while you keep working in the editor. Fill it in any of these ways, with the Library open or closed:

- Drop or paste several pictures, or copied page content that holds several.
- Copy one or more links, then press **⌘V** or **Ctrl+V** anywhere in the Library. **Paste from clipboard** reads once and may ask for browser permission.
- Drop or paste the address of a public Pinterest board (`pinterest.com/name/board`) or Cosmos cluster (`cosmos.so/name/cluster`).
- Select several files with **Open image** in the editor or **Choose files** in the Library.

A single image dropped on the canvas opens in the editor. Drop it onto **Add to Library** or the **Library** button to save it without replacing your work. Everything pasted or dropped inside the Library stays there until you select it. A picture that arrives twice is kept once, whether the address matches or the file does.

Pick a style or saved look under **Preview as** to see every picture in the Library with it. Click a picture to open it in the editor with that style. Thumbnails use up to 72 columns for built-in styles and 120 for the current look or saved looks. **Cancel** stops the reading, **Retry** takes up the failed and cancelled pictures again, and **Undo** brings back the last removal or **Clear all**.

For a batch, choose **Export multiple**, then click individual pictures or **Select all**. Choose the current look, a built-in style or a saved look in the footer. Each selected picture keeps its own crop in the preview and the ZIP, even when you apply one look to the whole batch. The preview uses the saved column count. Unselected pictures show the original photos.

Crops stay available while the editor is open. Enable **Remember my last picture and each picture’s edits** in Library to keep them after a reload. To include a full picture again, open it and choose **Crop → Full frame → Apply crop**.

**Export PNGs (.zip)** renders each selected picture at the full recipe column count using the shared size and transparency settings. It leaves your editor image alone. The ZIP limit is 256 MiB. If a file cannot be decoded, deselect it and retry. Cancelling discards the unfinished ZIP. **Exit selection** returns to editing individual pictures.

The Library is saved in this browser and is still there after a reload. Links that were waiting continue. Files that had not been read yet need adding again.

**Read clipboard when I return** is off by default. Turn it on to copy pictures on other sites and have them added when you come back to this tab. The editor then looks at the clipboard each time the tab gets focus. It adds a copied picture, or text made up only of picture, pin, element, board or cluster links, and ignores anything else. The choice is not saved, so it is off again after a reload. Only Chromium browsers offer it.

#### Limits

| What | Limit |
| --- | --- |
| Library | 200 pictures and 400 MB, 25 MB for each picture |
| Reading | 3 pictures at a time, 150 seconds for each |
| Stored copy | Pictures over 2048 pixels or 4 MB are saved at up to 2048 pixels |
| Pinterest board | About 50 pins. The public widget has no further pages |
| Cosmos cluster | The first page, up to 32 elements. Cosmos refuses requests for further pages from other sites |
| Cosmos pages | About 18 a minute through the shared reader. Longer lists wait their turn |

After reading a board or cluster, the Library says how many pictures it found and how many the site counts, such as "49 of 50". To add the rest, open the board and paste the links of the pins you want. Private boards and locked clusters cannot be read.

### What leaves your browser

Requests carry no cookies and no referrer. Local files and captures are never uploaded. Importing from another site can contact:

| Service | Receives | When |
| --- | --- | --- |
| The picture's own site | The picture's address | Always tried first |
| `widgets.pinterest.com` | The pin's number | You paste or drop a pin address |
| `widgets.pinterest.com` | The board's owner and name | You add a board address |
| `r.jina.ai` | `cosmos.so/e/` and the element's number | You paste or drop a Cosmos element address |
| `r.jina.ai` | `cosmos.so/` and the cluster's owner and name | You add a cluster address |
| `wsrv.nl` (image proxy) | The picture's address | The site blocks the direct read, or the format needs converting |

Pinterest's image server blocks direct reads, so its pictures usually go through the proxy. The proxy is skipped for local addresses, addresses with a port or sign-in, and addresses with a token or signature. It is also skipped for links that **Read clipboard when I return** finds on sites other than Pinterest and Cosmos. The address of any other page goes only to that page's own site.

## Browser extension (optional)

**Send to ASCII** is a small browser extension. Right-click an image on any page, choose **Send to ASCII**, and it opens in the generator tab (an open one is reused). Where a site replaces the right-click menu or covers its images with an overlay, click the toolbar button, or press **Alt+Shift+A** (**Option+Shift+A** on Mac), then click the image.

It is not in the Chrome Web Store or on addons.mozilla.org yet, so both installs are manual. The files are in [`downloads/`](downloads/), with [`SHA256SUMS`](downloads/SHA256SUMS):

| File | SHA-256 |
| --- | --- |
| `send-to-ascii-chromium.zip` | `82aa6507d391d3658f09d83c2e3cb113ecf4c0f8eaf5977c9cee371f917bbc88` |
| `send-to-ascii-firefox.zip` | `d6e2ddd23c021e10a61899c1b0bf984c3599f1f14249fd2e7354f5e213bd5729` |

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
