# Style-switch result cache: verification

Production check of the shared-grid result cache (`src/results.rs`). This is
separate from the prototype study in `style-switch-performance.md`.

## Design

- The app keeps recent results keyed by source generation and the full
  `Settings`. Any slider, style, palette, invert or column change gives a new key.
- Each result holds its grid as an `Arc<Vec<Cell>>` and owns its preview, which
  is a texture or a mesh. Exports read the same slice and do not copy it.
- A result is either on screen or in `recent`, never both. A cache hit moves the
  result back on screen.
- `recent` is LRU within a 96 MB budget. The on-screen result is not counted
  against it, so one result larger than the budget still shows and exports.
- Loading a new image clears `recent`.

## Tests (native)

Native suite: 105 passed, 0 failed, 4 ignored.

New tests:

- `results::tests` (3): LRU order, eviction to budget, and keeping an oversized
  entry out of the cache.
- `going_back_to_a_style_redraws_nothing_and_a_new_one_draws_its_own_cells` in
  `main.rs`:
  - Each upload matches a freshly built texture.
  - Going back to a style uploads nothing.
  - A gamma change uploads exactly one texture.
  - A resize uploads once, then never again.
- `every_change_shows_its_own_result_and_going_back_reuses_it` in `panel.rs`
  runs 21 steps across style, columns, gamma, reset, palette, contrast,
  brightness and invert:
  - Each exported PNG matches a fresh conversion.
  - Revisits reuse the same `Arc`.
  - A new image leaves `recent` empty and never shows the old cells.
- `kept_results_stay_within_budget_and_a_result_past_it_still_shows` in
  `panel.rs` runs 40 steps under small budgets. Parity holds and
  `recent.bytes() <= budget` throughout.

Mutation check: when `Recent::take` is forced to always miss, both behaviour
tests fail.

## Browser A/B (release WASM, headed)

Method:

- Baseline: `879058a`. New: this change.
- Both are `trunk build --release` builds, served locally and driven in the T3
  preview tab.
- Timing is from the style click to the end of work on the frame that shows the
  result. Hashes are read from the canvas pixels.
- The T3 preview cannot set DPR, so every run is at DPR 2. Playwright was not
  used.

### Ink at 700 columns (worst case)

The sequence is Ink, Colour, Ink, Colour, Ink, Colour. Values are medians in ms.

| Case | Build | Cold Ink | Repeat Ink | Repeat Colour |
|---|---|---|---|---|
| Portrait 700, n=5 | base | 767 | 759 | 80 |
| Portrait 700, n=5 | new | 780 | 2.5 | 2.5 |
| Zebra 700, n=4 | base | 639 | 606 | 80 |
| Zebra 700, n=4 | new | 634 | 2.5 | 2.8 |

- Base and new produced the same pixel hash for every step.
- The worst repeat Ink in the new build was 4.1 ms. The base max was 812 ms.
- The zebra run has only 4 repeats because the harness stalled at its 5th
  baseline repeat. The app reported 0 errors.

### Warm default case at 150 columns

| Case | Build | Cold Ink | Repeat Ink | Repeat Colour |
|---|---|---|---|---|
| Portrait 150, n=5 | base | 74 | 74 | 18 |
| Portrait 150, n=5 | new | 84 | 2.6 | 2.3 |

### Export parity after a cache hit

Steps: portrait at 700, then Ink, Colour, Ink (a hit), then export PNG.

Both builds produced a 63,507,052-byte `image/png` with the same sha256
(`d93da472b7047bd8…`).

### Nine-style smoke at 1280×800 and 390×844

Each viewport ran the 9 styles on the portrait at 700 columns.

- At both widths, all 9 hashes match base.
- 0 errors at either width.

## Limits

- Cold switches are unchanged, since the first visit still converts. Ink at 700
  still takes about 0.75 s.
- The budget limits only the results that are kept. It does not limit peak WASM
  memory, and WASM memory never shrinks.

Peak memory after nine styles:

| Viewport | Base | New | Difference |
|---|---|---|---|
| 1280 | 212 MB | 297 MB | +85 MB |
| 390 | 212 MB | 331 MB | +119 MB |

At 390, the difference is larger than the 96 MB budget. This is likely
allocation churn while a new result is built and older ones are still kept.

- Going back to Colour after all eight other styles at 700 is a miss, about
  75 ms, because the budget evicted it.
