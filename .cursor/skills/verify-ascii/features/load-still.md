# Load a still

Load a still puts a photo into the theater so looks can run on it. The archive accepts PNG, JPEG, WebP, GIF, BMP, TIFF, and SVG (SVG is rasterized in-process with resvg; no `magick`), and it must stay alive when the long side is bigger than 2048px.

## Sub-features

- `load-open` opens a still from the sidebar `CHOOSE STILL` / `CHANGE STILL` control.
- `load-drop` loads a still dropped onto the window.
- `load-drop-url` (web) loads a photo dragged from another tab, or a pasted picture, Pinterest pin or Cosmos element address. `studio/import.js` tries each source in turn. When all fail it must say so and offer **Capture**, not hang.
- `load-capture` (web) previews a tab, window or screen live with **Capture → Share screen to crop** and opens the dragged-over part of the frame on show. `studio/capture.js` owns the sharing, the selection and their cleanup.
- `load-inbox` (web) collects several pictures, a list of links, a Pinterest board or a Cosmos cluster in the **Library** and opens the one clicked. `studio/queue.js` owns every entry, its state and what is saved. `studio/inbox.js` draws it.
- `load-cli` loads a still passed as the launch path (`sample.png` or `--still`).
- `load-formats` accepts PNG, JPEG, WebP, GIF, BMP, TIFF, and SVG.
- `load-cap` keeps a still whose long side is over 2048px from taking the process down; the theater still paints.

## How to get to it (user POV)

- Choose `CHOOSE STILL` (or `CHANGE STILL` once a photo is loaded) in the sidebar.
- Click the empty theater (`NO STILL LOADED`) to open the same picker.
- Drop a still onto the window.
- On the web build, drag a photo from another tab, paste its address, or choose **Capture**.
- On the web build, choose **Library**, or drop or paste several pictures, a list of links, or a board or cluster address.
- Start the app with a path: `cargo run --release -- sample.png`.

## Driving it with verify-ascii

Preconditions:

- `verify-ascii doctor` is ok for an instance this run started.
- Fixture `sample.png` exists in the repo root.
- Scratch stills, if needed, live under `$ASCII_VERIFY_DIR` — never overwrite user photos.

- **CLI entry.** Launch with the seed still. Run `.cursor/skills/verify-ascii/scripts/verify-ascii launch`. Doctor is ok, the plate shows `sample.png`, and the theater is not `NO STILL LOADED`.
- **Proof of CLI load.** Capture the loaded theater. Run `.cursor/skills/verify-ascii/scripts/verify-ascii screenshot load-cli`. The artifact shows ASCII in the theater and `sample.png` in the sidebar plate.
- **Open still.** On a `--empty` instance, choose `CHOOSE STILL`. Run `.cursor/skills/verify-ascii/scripts/verify-ascii launch --empty` then `.cursor/skills/verify-ascii/scripts/verify-ascii click open.still`. On desktop an xdg-portal file dialog appears and the button may read `Opening…`. On web the browser file picker opens from a user click, without an Opening flash. Pick `sample.png`. After dismiss, the theater shows the still and the plate names it.
- **Empty-theater picker.** On a `--empty` instance, click the theater. Run `.cursor/skills/verify-ascii/scripts/verify-ascii click theater`. The same picker appears as `CHOOSE STILL`.
- **Drag-drop.** On a `--empty` instance, drop `sample.png` onto the Cosmic Archive window (the verification PID, not a foreign one). The theater loads the still without using the picker. If the harness cannot synthesize a Wayland drop, record `load-drop` as unreachable with that reason — do not mark it verified via CLI.
- **Web image import.** On the wasm build, drag an image from another tab (Pinterest CDN `i.pinimg.com` is the named case), then paste a public `pinterest.com/pin/…` address and a public `cosmos.so/e/…` address. The theater loads each one. Start a second import while one runs and only the second opens. Choose **Cancel** and nothing opens. Extra evidence: `node --test scripts/import-sources.test.mjs`. Those tests do not replace a real drag when one is possible.
- **Collector.** Choose **Capture → Open floating collector**. Drop an image, then paste a public pin link in the small window. Verify that the editor stays unchanged and no screen picker opens. Choose **View Library** and verify both pictures appear.
- **Capture.** On the wasm build in a desktop browser, choose **Capture → Share screen to crop** and pick a tab whose picture has hover controls. The dialog shows **Sharing live** and `#capture video` follows changes in the tab. Drag a rectangle and choose **Use selection**. The theater shows that part as it looked at the click, without the hover controls, and the browser's sharing indicator is gone before the crop opens. **Use whole frame** (`#capture-all`) does the same for the full frame. Dismissing the browser's picker shows a message with **Capture**, not an error state.
- **Capture, frozen frame.** With the preview live and a rectangle drawn, choose **Stop sharing** (`#capture-stop`). Every track ends, `#capture canvas` replaces the video and the rectangle stays. Change the shared tab and confirm the canvas does not follow. **Use selection** still opens the crop. **Capture again** starts a new live preview, and dismissing its picker keeps the frozen frame.
- **Capture, cleanup.** End a live preview with **Cancel**, **Esc**, the browser's own stop button, and by closing the shared tab. Each time the dialog closes, every track ends, `#capture canvas` is 0 wide and the still is unchanged. The last two also show a message with **Capture**.
- **Capture, pasted link.** With the preview live, paste a public Pinterest pin or Cosmos element address. The dialog closes, every track ends and the theater loads the linked picture. Paste plain text instead and the dialog stays open with a message.
- **Library.** On the wasm build, drop two or more pictures on the editor. `#inbox` opens, each `#inbox-sheet li` reaches `data-state="ready"` and the theater still shows the earlier still. Paste a public board address, then a public cluster address. `#inbox-notes` gives the number found and the number the site counts. Pick a style in `#inbox-style` and the cards redraw. Click a card and the theater loads that picture with the style. Reload the page and the cards are still there. Extra evidence: `node --test scripts/inbox.test.mjs`.
- **Library, recovery.** Choose **Cancel** (`#inbox-cancel`) during a run. Ready cards stay, the others read `cancelled` and **Retry** (`#inbox-retry`) finishes them. Add the same board again and no card appears twice. Remove a card, then choose **Clear**. **Undo** after either one brings back what it removed.
- **Library, clipboard option.** In Chromium, confirm `#inbox-watch` is off after every load. Turn it on, copy a sentence elsewhere and return. Nothing is added. Copy a picture or a pin address and return. One card is added.
- **Formats.** For each of PNG, JPEG, WebP, GIF, BMP, TIFF, SVG, launch `--still` a scratch file of that type into `$ASCII_VERIFY_DIR`. Magick may mint those fixtures if it is on the machine; it is not part of the product. A tiny SVG fixture is enough: `<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="#cc2020"/></svg>`. Run `.cursor/skills/verify-ascii/scripts/verify-ascii launch --still $ASCII_VERIFY_DIR/fmt.<ext>` then `screenshot load-<ext>`. Each theater paints glyphs and the process stays up.
- **2048 cap.** Make a still with long side > 2048px in `$ASCII_VERIFY_DIR` (any tool; magick is only a fixture helper). Run `verify-ascii launch --still $ASCII_VERIFY_DIR/wide.jpg` then `screenshot load-cap`. Doctor stays ok; the window still paints; the process does not exit.
- **Extra evidence (not a substitute).** Run `.cursor/skills/verify-ascii/scripts/verify-ascii cargo-tests`. `load_gif_roundtrip`, `load_jpeg_over_max_side`, `downscale_caps_long_side`, `import_svg_rasterizes_without_magick`, and `import_svg_caps_long_side` pass.

## Gotchas

- `CHOOSE STILL` / theater click open the picker. Native rfd may show `Opening…` until confirmed or cancelled. Web does not. Dismiss with `verify-ascii key Escape` if you are not completing the pick. Never leave the dialog up across another journey.
- Clicking `open.still` on a foreign Cosmic Archive window is a failed isolation check, not a load proof.
- A still SVG that resvg cannot parse must surface coral copy telling the user to open a PNG or JPEG instead, not a silent empty theater. That is a failed format journey, not a skip. Production does not call `magick`.
- File size is not the limit; the long side is. A small-byte image with a huge pixel size is the cap case.
- Drag-drop is a listed entry point. Proving only `--still` does not prove `load-drop`.
- Web imports are CORS-limited, so blocked pictures go through the `wsrv.nl` proxy. A message that offers **Capture** after both fail is the product behaving, not a miss, unless the browser also supplied a File and that File was ignored.
- A board lists about 50 pins and a cluster lists its first page, up to 32 elements. A note such as `32 of 479` is correct. A note that claims every picture when the site counts more is a miss.
- Library cards are drawn only while the dialog is open. Open it before waiting on a card's `data-state`.
- If Cosmos cancels a drag before a drop event arrives, test Cosmos with a pasted element address or **Capture**.
