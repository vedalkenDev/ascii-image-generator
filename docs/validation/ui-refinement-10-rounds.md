# UI refinement: ten rounds

Goal: refine the control panel without changing its period. The archive instrument stays: near-black surface, cream text, sage labels, amber values, cyan accent, one monospace face. The side selectors stop showing the user's photo as a shrunken thumbnail, because a thumbnail of an arbitrary upload fails differently at every size and for every still. They show a fixed specimen or a drawn symbol, with a clear name.

Image algorithms, tuning and export are unchanged. The one exception is curation: the Blueprint preset and the Blueprint alternative are gone at the user's request.

## References

Principles are borrowed. No reference's look is copied: there is no Gridnik lettering, no Olympic pictogram style, no Chicago bitmap face, and no Emigre layout.

| Source | Principle taken | Where it shows |
| --- | --- | --- |
| Wim Crouwel and Total Design. Stedelijk Museum, [Wim Crouwel: Mr. Gridnik](https://www.stedelijk.nl/en/news/wim-crouwel-mr-gridnik-2) and [A Graphic Odyssey](https://www.stedelijk.nl/en/exhibitions/wim-crouwel-a-graphic-odyssey) | One grid module governs every element, and type and image both sit on it. | Preset and Look cards share one width rule; a lone last card spans its row; card previews use one aspect. |
| Otl Aicher and the Ulm school. [SFMOMA, Otl Aicher](https://www.sfmoma.org/exhibition/otl-aicher/); [Smithsonian, Aicher's Olympic pictograms](https://www.smithsonianmag.com/innovation/this-graphic-artists-olympic-pictograms-changed-urban-design-forever-180978256/); [Cambridge University Library blog](https://languagecollections-blog.lib.cam.ac.uk/2022/05/13/otl-aicher-a-visual-communication-innovator/) | A set of symbols built from one system, so each reads as a member of the family and as itself. | The Cells, Shaded and Chars symbols are drawn on the same 12 by 8 pixel grid. |
| Susan Kare. [MoMA, Apple Macintosh OS icon sketchbook](https://www.moma.org/collection/works/188382) | Design at the pixel size the mark is seen at, not larger and scaled down. | Mark symbols are painted at their shown size; card names are measured at each size rather than scaled. |
| Zuzana Licko and Emigre. [Emigre No. 15 essay](https://emigre.com/Essays/ZuzanaLicko/Emigre15); [Emigre, Lo-Res](https://www.emigre.com/EF.php?fid=101) | Treat resolution as material. Choose what survives at low resolution instead of fighting it. | A Chars card falls back to a colour mosaic below 3 px per glyph instead of drawing illegible characters. |

## Rounds

Screenshots are at 2x device pixel ratio, so they double as the retina check. Full screens are halved and saved as JPEG; crops are full resolution. All live in [ui-refinement/](ui-refinement/).

### 1. Baseline

Issue: Look and Preset cards were the upload shrunk to 64 or so columns. On a dark still most cards were near-black; on a busy still they were noise. Each card looked different on every upload, so the cards taught nothing about the treatment.
Decision: keep the period. Replace the photo on side cards; keep the photo in the strip under the preview, which answers a different question ("this still, another way").
Evidence: `r1-base-1280-owl.jpg`.

### 2. Fixed specimen

Issue: a side card needs a subject that shows tone, form and colour the same way every time.
Decision: `src/specimen.rs` draws one 192x96 still in code: a lit sphere on a dark ground, then a grey ramp over a hue sweep. Every Look and Preset card renders that still. A test holds its tone range and chroma.
Evidence: `r2-specimen-1280-empty.png`. Cards read the same before any upload.

### 3. Preset grid

Issue: presets were a single column of photo rows, the tallest block in the panel.
Decision: two-across chips, 40 px tall, specimen preview at 1.6:1 and a wrapped name. A lone last chip spans the row, as in the Look grid.
Evidence: `r3-presets-1280-owl.jpg`.

### 4. Mark symbols

Issue: the Cells, Shaded and Chars row had text only and no visual tie to what each mark does.
Decision: `mark_chip` paints a small symbol per mark on one 12 by 8 pixel grid, through the same `chip_frame` as other chips so states match.
Evidence: `r4-marks-crop.png`.

### 5. Chars legibility

Issue: at the shared thumbnail width, character cards turned into grey hash.
Decision: character treatments get fewer columns (`THUMB_CHAR_COLS`, 16; `ALT_CHAR_COLS`, 30) so a glyph has room. Below 3 px per glyph the card shows a mosaic.
Evidence: `r5-chars-crop.png`.

### 6. Type hierarchy

Issue: section labels, values and card names were close in size and weight.
Decision: section labels keep the `::` marker in sage with the value in amber, right-aligned. Card names sit in subtle text and turn cream when selected.
Evidence: `r6-type-1280-parrot.jpg`.

### 7. Focus, hover and selection

Issue: keyboard focus on painted chips was invisible.
Decision: `focus_ring` draws a 1.5 px cyan ring when a control has focus. Tab reaches presets, looks and marks; Enter applies them.
Evidence: `r7-focus-crop.png`, `r7-kb-crop.png` (Enter on a focused preset applied it).

### 8. Narrow widths

Issue: at 768, 390 and 360 the grids and strip had to hold without overlap.
Decision: grids keep two or three across and span the lone card. Strip names shrink to fit.
Evidence: `r8-768-empty.jpg`, `r8-390-parrot.jpg`.

### 9. Curation

Issue: the user does not want Blueprint. The fifth strip slot needed a replacement or nothing.
Decision: removed the Blueprint preset and alternative. The generic blue colour remains available through Colour. Compared Amber CRT and Terminal in the slot on the same still. Amber CRT was dim and echoed the warm colours already in the strip. Terminal was brighter, kept the subject readable and is the only green. Terminal took the slot. Presets were reordered so Terminal and Amber CRT pair on one row.
"Ink on paper" appears as both a Look and a Preset on purpose: the preset is that look at 320 columns with levels off.
Evidence: `r8-amber-strip-crop.png`, `r8-terminal-strip-crop.png`.

### 10. Consistency polish

Issue: at 768, adjacent strip names touched, and scaling the font by an estimate still clipped "Spectrum" because glyphs snap to the pixel grid. At 360, "Newsprint" and "Terminal" clipped at the 8 px floor.
Decision: leave a 6 px gap, measure each candidate size, and allow down to 7 px.
Evidence: before, `r10-768-strip-crop.png` and `r10b-360-strip-crop.png`. After, `r10b-768-strip-crop.png`, `r10c-360-strip-crop.png`, `r10b-1280-owl.jpg`, `r10c-360-owl.jpg`.

## Checks

- `cargo test`: 77 passed, 0 failed, 4 ignored, no warnings.
- `trunk build --release`: success.
- `python3 scripts/check-design-system.py`: exit 0.
- Rendered in the T3 preview at 1280, 768, 390 and 360 CSS px, all at 2x.

## Limitations

- On phones the Terminal strip card is a green mosaic, because its glyphs are under 3 px there. This is the designed fallback.
- The `(?)` section help is hover only, so it is not reachable by touch or keyboard.
- 7 px strip names at 360 are legible on 2x screens and marginal on 1x.
- The build drive (exFAT) twice left a zero-filled wasm; a fresh target directory fixed it. No code change.
