# Print Studio verification

These checks used the release web build in Chrome on macOS. The test opens the local build via Playwright request interception. Run `node scripts/studio-smoke.cjs dist /tmp/print-check` with CHROME pointing at the browser executable and playwright-core on the Node path. The script creates a disposable profile and uses a simulated camera. Run `scripts/editor-smoke.cjs` with the same arguments for the original editor.

## What changed after the first working build

1. **Recovery.** A reload during the original save delay could lose the last caption. Saves now start immediately and keep one pending snapshot. The test reads the stored caption, reloads, restores the photo and caption, and disables recovery to check draft deletion.
2. **Variations.** Samples of the source brightness guide the exposure range. Locks sit above the contact sheet.
3. **Print layout.** The reduced Teletext preview showed bands from its gutters. Removing those gaps kept the blocks legible. Layout sliders now show their values.
4. **Keyboard use.** Rebuilt sections restore focus to the chosen process or first variation. The shortcuts of the main editor stay outside the dialog.
5. **Output.** The dimensions follow the canvas. A round trip through the archive and a PNG download produced identical bytes for the square Teletext print.

## Evidence and limits

[Browser and native results](checks.txt) · [Contact sheet](explore.png) · [Riso](riso.png) · [Photocopy](photocopy.png) · [Dot matrix](dot-matrix.png) · [Thermal](thermal.png) · [Teletext](teletext.png) · [Archive](archive.png) · [Mobile layout](layout-mobile.png)

The test uses the opening planet and an uploaded sample. Print distinctness was checked on the planet. The media test reopens the recorded WebM and checks camera track shutdown. FFprobe counted frames, then FFmpeg decoded to frame checksums to count unique frames. An early WebM capture dropped one frame under load. Explicit frame requests improved the test result, but real-time recording can still vary.

[GIF](clip.gif) · [WebM](clip.webm) · [MP4](clip.mp4)

No physical camera, screen reader, Firefox, Safari, storage exhaustion or performance benchmark was tested. The module worker handles Studio conversion and GIF encoding. The editor and final canvas composition still use the browser's main thread.

## Review follow-up

The Chrome run verified that all six studies kept the locked 500 columns. Restoring an edition without reloading returned Explore to the eight original styles. With Teletext selected and movement set to Source only, the uploaded WebM changed the preview and produced a [GIF from the uploaded video](source-only.gif) with 29 distinct decoded frames out of 30. Teletext uses no per-frame noise. Unknown-duration files now use real-time playback, but this run used a seekable clip. Odd-sized MP4 playback remains unverified. The five items above group the refinements by topic. The recovery timing fix came during subsequent reload testing.
