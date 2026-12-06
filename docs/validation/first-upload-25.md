# First-upload validation: 25 stills

Date: 2026-12-06. Base: `cf52f9a` (400-column shaded Colour default). This pass
adds the saturated-hue fix and the strip-label fix described below.

## Sources

25 Wikimedia Commons stills: 23 JPEG, 1 SVG, 1 transparent PNG. They cover
portraits (dark, brown and light skin; street; B&W), landscapes, architecture,
animals, objects, food, night scenes, texture and graphics. The titles, Commons
pages and download URLs are in
[`first-upload-25-manifest.json`](first-upload-25-manifest.json).

## How it was rendered

Renders come from the ignored test `first_upload_survey::write_first_upload_survey`
in `src/main.rs`. It runs with `SURVEY_SOURCES` and `SURVEY_OUT` set, and the card
width defaults to 150. For each still it writes:

- what Save PNG gives (`0-lead`);
- the lead after Reset;
- the five strip cards;
- the four full-size alternatives: Spectrum, Stipple portrait, Newsprint and Blueprint;
- Ink on paper.

Sheets were built with a PIL script. The images live in temporary scratch space and
may be gone later:

| Set | Path |
| --- | --- |
| Stills | `/private/tmp/claude-502/-Users-Admin-Documents-projects-luqmaan-ascii-image-generator/fa1fe2dc-ad4f-4c0e-854d-05e086cc46c5/scratchpad/stills/` |
| Pre-`cf52f9a` sheets | `…/fa1fe2dc-…/scratchpad/sheets-before/` |
| `cf52f9a` renders and sheets | `/private/tmp/claude-502/-Users-Admin-Documents-projects-luqmaan-ascii-image-generator/9e10cb8a-384d-4140-b3bf-df54cf69dab8/scratchpad/head/`, `…/sheets-head/` (byte-identical to the prior worker's `after/`) |
| Final renders and sheets | `…/9e10cb8a-…/scratchpad/final/`, `…/sheets-final/` |
| Lead comparison (source, before, final, Colour card) | `…/9e10cb8a-…/scratchpad/cmp/leads-1..5.png` |
| Browser screenshots | `…/9e10cb8a-…/scratchpad/browser/` |

## Coverage

All of the following were inspected by eye, not inferred from tests:

- all 25 `cf52f9a` sheets, each showing lead, Ink, the four alternatives and the five cards;
- all 25 final leads and Colour cards, side by side with the source and the previous lead.

The fix only changes shaded source-colour cells, and the comparison confirmed that
scope. Ink, the four alternatives and cards 1–4 are byte-identical between
`cf52f9a` and final for 25 of 25 stills. Their assessments below therefore come
from the `cf52f9a` sheets. Lead, lead-after-Reset and the Colour card changed for
25 of 25 stills.

## Fix 1: saturated hues sank to maroon or black (`src/ascii.rs`)

Shaded Blocks picked a glyph by luma (0.2126 R + 0.7152 G + 0.0722 B). Pure red has
a luma of about 0.21, so it landed on `░` at 25% coverage and was blended halfway to
the ground colour, which shows as maroon. Saturated blue fell to a blank cell.

Shaded cells that use the source colour now pick their glyph by the colour's
brightest channel instead. Greys are unchanged, because their max channel equals
their luma. Chars mode, palettes, Ink and the presets are untouched. A new test,
`shaded_cells_keep_saturated_hues_as_bright_as_white`, covers it.

Effect seen on the sheets:

- Reds, oranges and blues come back on 18, 21, 22, 23 and 24.
- Dark coloured shadows lift on 01, 10, 11, 13, 19 and 20. The face shadows, doorways and cat body read again, and the dusk sky on 20 is blue rather than black.
- The greyscale stills 03, 04, 05, 09 and 16 look unchanged.
- No regressions were seen.

## Fix 2: strip labels overlapped on phones (`src/main.rs`)

At 390 and 360 CSS px the card names ran together ("SpectrumStippleNewsprintBlueprint").
A label now shrinks to fit its card, to no smaller than 8 pt, and is clipped to the
card. After a rebuild, all five names were separate and readable at 390, 360 and 768
px.

## Per-image assessment (final)

Abbreviations: Spec = Spectrum, Stip = Stipple portrait, News = Newsprint, Blue = Blueprint.

| # | Still | Lead (Save PNG) | Ink | Spec / Stip / News / Blue | Cards |
| --- | --- | --- | --- | --- | --- |
| 01 | portrait dark skin | Good. Face shadows now hold detail; background slightly posterized. | Good | Good / **face crushed to black** / readable / good | Stip card illegible, News noisy |
| 02 | portrait brown skin | Strong; red tilak bright | Good | Good / dark but readable / readable / good | Stip sparse, News noisy |
| 03 | light skin, beard, B&W | Strong (unchanged) | Fine | OK / readable / dot-grid noise in black background / OK | Stip sparse |
| 04 | smiling street, B&W | Good, slightly dark (unchanged) | Good | OK / muddy / muddy / OK | Very coarse; face hard to read on all cards |
| 05 | B&W elderly man | Good (unchanged) | Good | OK / muddy but recognisable / same / OK | Weak |
| 06 | rainbow | Good; rainbow visible | **Flat, rainbow almost gone** | OK / abstract (horizon only) / abstract / OK | Coarse but readable |
| 07 | dawn river | Faithful; foreground dark | Good | OK / crushed, sparse / weak / OK | Coarse |
| 08 | wilderness | Good; auto-levels push yellow sky toward bluish white | **Very flat, noisy** | OK / OK-ish / OK / OK | OK |
| 09 | station hall | Good (unchanged) | Good | OK / dark, sparse / OK / OK | Busy |
| 10 | blue street | Good; doorways and stairs now hold blue | OK | OK / abstract / mediocre / OK | OK |
| 11 | colonnade | Good; far less shadow crush than before | OK | OK / crushed / OK / OK | Fine (narrow portrait) |
| 12 | lion | Strong | Weaker but recognisable | OK / **lion a black silhouette** / OK / OK | OK |
| 13 | cat in snow | Good; body fur now visible | OK | OK / silhouette / OK / OK | OK |
| 14 | zebra | Excellent | Good | Good / good / good / good | Good |
| 15 | rhea | Recognisable; auto-levels shift pinkish-beige background to yellow | OK | OK / OK / OK / OK | OK |
| 16 | wrenches | Excellent (unchanged) | Good | OK / OK / OK / OK | Small but OK |
| 17 | bottle | Excellent | Good | OK / OK / OK / OK | OK |
| 18 | food display | Good; reds restored | OK | OK / muddy / muddy / OK | Coarse |
| 19 | food table | Good; roast now orange-brown, not black; slight banding on wall | OK | OK / OK / OK / OK | OK |
| 20 | night kimono | Good; dusk sky blue again | OK | OK / dark / OK / OK | Coarse |
| 21 | candle | Good; cushions red, not maroon | OK | OK / dark / OK / OK | OK |
| 22 | fire | Good; performer and red clothing visible (black before) | OK | OK / sparse / OK / OK | OK |
| 23 | craft cards | Good; reds bright, orange card restored | OK | OK / OK / OK / OK | OK |
| 24 | Rubik (SVG) | Good; red, orange and blue facelets faithful | OK | OK / OK / OK / OK | OK |
| 25 | dice (transparent PNG) | Good; brighter and more faithful | OK | OK / OK / OK / OK | Colour card crops the top |

## Known limits, left as is

- **Stipple portrait crushes dark subjects** (01, 07, 11, 12, 13). This is inherent to its intentional shadow cutoff, and the preset was kept as designed.
- **Small Stipple and Newsprint strip cards are sparse or noisy.** At about 50–150 px, dot looks lose faces.
- **Ink on paper is flat on 06 and 08.** It is kept as the original, intentional Ink.
- **Auto-levels shift hue** on 08 and 15.
- **Mild posterization** on 01's background and 19's wall.

## Browser check (headless Chrome, release wasm build)

The T3 preview tab stayed hidden and produced no frames, so its timing would have
been throttled and it was not used. Instead, a release `trunk build` was served
locally and driven with Playwright against system Chrome in headless mode. Each
still was uploaded through the real `#still-input` change event. Timing was
measured from the event to the end of the last long animation frame (> 50 ms),
after which frames stayed smooth for 2 s.

| Viewport | 01 dark skin (1920×2876) | 14 zebra (1273×1910) | 22 fire (1920×1411) |
| --- | --- | --- | --- |
| 1280×800 | 472 ms | 301 ms | 222 ms |
| 390×844 | 481 ms | 268 ms | 191 ms |

Each upload produced one long frame. Screenshots confirm that the 400-column result,
the five strip cards and Save PNG were all on screen afterwards.

Limits of these numbers:

- They were taken on this one Mac with headless Chrome, in a single run each.
- They are not a cross-device benchmark, and do not cover low-end phones.

**Save PNG reachability:**

- At 1280×800, 768×1024, 390×844 and 360×740 (DPR 1), Save PNG sits at the right end of the strip at full button height, with its label inside the button.
- The full Save section (PNG, SVG, TXT, JPEG, WebP, ANSI, Copy text, Copy image) is in the side panel on desktop and in the scrolling bottom panel on phones.

**Not verified:** Retina, meaning DPR 2. Two headless methods contradicted each other:

- With Playwright's `deviceScaleFactor: 2`, egui laid out at half width and drew the UI at twice the size.
- With `--force-device-scale-factor=2`, the page reported DPR 1 while the canvas was 2560 px.

Neither matches a real Retina browser, so DPR 2 behaviour still needs checking in a
visible browser.
