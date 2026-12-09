# Artwork-first editor verification

The approved pen.dev editor is implemented over the existing App, Style, and typed command bridge. Rendering, the result cache, export encoding, and the extension inbox retain their existing ownership.

Verified on 9 December 2026 against approved frames G0A8V, h0tyzx, and foundation XU3n5. This finishes the uncommitted implementation from cd164be.

## Design comparison

| Approved element | Implemented result |
| --- | --- |
| Thin charcoal header and amber export | Desktop header is 44px. Export includes the actual output dimensions. Replace stays beside the file information. |
| Artwork leads | Full-width canvas, no right sidebar or agent overlay. Desktop controls occupy a compact floating strip and horizontal bottom dock. |
| Columns, brightness, contrast | Columns defaults to 150 with exact entry, 16–700 limits, and step buttons. Tone controls have exact values and sliders. |
| Named styles and fixed symbols | All nine named styles have the approved two-character symbols. The selected style has an amber underline. |
| Contextual options | The active style determines the available mark, palette, and advanced controls. Reset appears after edits. |
| Mobile | At 390×844, the 48px header, 629px stage, 106px two-row tune strip, and 61px horizontal dock fit without page overflow. Options can flip both upward and leftward to stay visible. |
| Palette and type | Archival charcoal, cream, sage, amber, and cyan match the supplied values. IBM Plex Mono regular and semibold are served locally with their OFL license. The existing artwork/export font remains intact. |

The header retains the useful current grid and style status rather than the comp's illustrative source dimensions. Artwork is the uploaded validation image rather than the comp's illustrative nebula. The optional Hide UI control remains available on desktop. The mobile strip includes contextual options beside Columns.

## Functional evidence

T3 browser verification used the release WASM bundle in Chromium at desktop 1440×900 and mobile 390×844 CSS viewports. Saved screenshots were opened and inspected. Screenshot pixel dimensions can differ because T3 scales its captures.

- Empty state loaded, then a local image upload produced a ready preview.
- All nine styles reached ready state with the matching options label. Repeated Colour/Terminal selection returned the expected result. The native cache behavior tests also passed.
- Exact Columns entry 173 produced 173 columns. Entries 2 and 999 clamped to 16 and 700 with visible explanations. The value was restored to 150.
- Brightness 0.17 marked the style Edited. Reset restored 0.00. Spectrum texture accepted 0.31, and Advanced opened.
- H hid the UI while the canvas had focus. Escape restored it. Number key 3 selected Terminal. The listener uses capture because the canvas consumes bubbling keyboard events.
- Escape closed contextual options and restored trigger focus. Escape closed the extension dialog and restored Install ASCII focus.
- Mobile dock scrolling reached Ink on paper. Page width remained 390px. The final options drawer fit inside the viewport at x=74, right=374, with its bottom above the options trigger.
- Every format selection updated its reported measure. PNG, JPEG, WebP, SVG, TXT, ANSI, and HTML are available through the existing encoders.
- A real PNG export completed. The decoded saved Blob measured 3300×1650, matching the header and saved-file message. Its size was 130,722 bytes. T3 reported the completed browser download. The download path was no longer available when evidence was copied, so the screenshots and this decoded result are retained instead.
- No application console errors appeared. Chromium emitted a generated preload-integrity warning. Existing WASM warnings concern rasterize_svg_at and the getrandom dependencies.

## Capability substitutions and limits

Install ASCII opens the existing browser-extension installation dialog and its real download metadata. It does not advertise an npm CLI. Busy feedback is indeterminate and reflects application state. No invented progress percentage, cancellation, transparency, scaling, Show folder, or Hatch-angle controls were added.

This was a bounded smoke test, not a new performance campaign or exhaustive format matrix. Only Chromium was exercised in the browser; mobile used viewport emulation. Native rendering was covered by the existing tests, not a new native visual review. The extension installation instructions and focus behavior were checked; an extension was not installed into the verification browser.

## Checks

- Prior implementation run: full native suite, 106 passed, 4 ignored.
- Final Rust control changes: `cargo test panel::tests -- --test-threads=2`, 15 passed, 0 failed. Native target used `/Volumes/LUQMAAN/projects/ascii-image-generator/target`.
- Final release: `trunk build --release --dist <implementation scratch>/dist`, successful. The last changes were CSS and page keyboard handling; the release was rebuilt and those interactions were checked in the browser.
- `git diff --check` passed.

## Screenshots

- [Desktop default](artwork-first-editor/desktop.png)
- [Mobile default](artwork-first-editor/mobile.png)
- [Desktop contextual options](artwork-first-editor/desktop-options.png)
- [Mobile contextual options after the placement fix](artwork-first-editor/mobile-options.png)
- [Extension installation dialog](artwork-first-editor/extension.png)
- [Validation input](artwork-first-editor/input.png)

## Storage

Internal free space was 50Gi before building and 49Gi before cleanup. The reusable external native target is preserved. The preview server was stopped. An open-file check found no users of the implementation scratch directory. Its disposable internal WASM target, temporary distribution, and scratch build snippets were removed. Repository dist, global caches, downloads, and unrelated validation work are preserved. Internal free space after cleanup is 49Gi. No internal native cache was created.
