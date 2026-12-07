# Ink on paper: switching performance

Baseline: deployed commit `92df2d7` ("keep paper textures within the GPU limit").

## Cause

The Ink preview built the export SVG (one `<ellipse>` per dot), parsed it with usvg and
rasterized it with resvg at up to 3200 px, every time the grid changed. At 400 columns the
Ink sampler runs at 2x columns, so a 4032x3024 still becomes an 800x600 dot grid:
435,126 ellipses, a 32.7 MB SVG string, parse + render on the UI thread.

## Change

- `io::paper_raster` draws the dots straight into a tiny-skia pixmap. Each ellipse is the
  same four kurbo `SvgArc`s at 0.1 tolerance that usvg builds from the SVG, with the same
  3-decimal rounding (`paper_ellipse`), so PNG export (`mosaic_rgba`) is pixel-identical to
  the old SVG route. `kurbo` is now a direct dependency (it was already in the tree via usvg).
- `io::paper_rgba_fit` draws the preview at screen resolution only: side =
  ceil(max(preview rect) x pixels_per_point), capped by `max_texture_side`. Dots are
  area-normalized coverage splats, so density and tone hold at any scale and frame-clipped
  dots do not darken edges.
- The preview texture cache is keyed by `(grid_gen, side)`. Every `rebuild()` bumps
  `grid_gen`, so any setting, colour, density or still change redraws; no stale texture.
- SVG export is unchanged.

## Native renderer (`bench_ink_stages`, ignored test, release, 3 runs)

4032x3024 synthetic still, 400 columns -> 800x600 grid, 435,126 dots, 3200x2400 raster.

| Stage | ms |
|---|---|
| Build SVG string (32.7 MB) | ~300 |
| usvg parse | 1418-1779 |
| resvg render | 1311-1834 |
| **Old export total (via SVG)** | **3121-3671** |
| **New export (`paper_raster`)** | **1846-1919** |
| Differing pixels, old vs new export | 0 |
| **New preview (`paper_rgba_fit`, 2400 px)** | **122-128** |

## Browser latency (the number users feel)

Setup: Chrome 152 in a T3 preview tab, 1280x800 CSS px, DPR 2, tab visible, 60 Hz,
WebGL `MAX_TEXTURE_SIZE` 16384. Both builds made with `trunk build --release` (same command
as `pages.yml`), same toolchain, same shared wasm target dir, served by `python -m
http.server` on localhost (base :8701, new :8702). Same still in both: the archived
`14-animal-zebra.jpg` (1273x1910), giving an 800x1200 dot grid at 400 columns.
Machine load average ~3 on 8 cores.

Method: trusted click via the preview tool. t0 = the click's `pointerdown` timeStamp. A rAF
recorder logs every frame; "settle" = end of the last frame gap > 50 ms, once 1.5 s pass
with none. This captures the whole blocked main thread plus the first painted frame.
Base and new runs were interleaved. Each run starts from Blocks (Blocks switch cost
55-140 ms on both builds and is not counted).

### Look -> Ink on paper, 400 columns

| | Cold (first switch after load) | Warm runs | Median warm |
|---|---|---|---|
| Base `92df2d7` | 6272 | 6050, 6033, 6277, 6260, 5980 | **~6050 ms** |
| New | 410 | 398, 406, 411, 397, 401 | **~401 ms** |

~15x faster. An earlier cold pass with a synthetic-event harness gave base 8662 / 8281 ms.

### Preset "Ink on paper" (320 columns)

| | Warm runs | Median |
|---|---|---|
| Base | 4618, 4568, 10651, 6418, 7102 | **6418 ms** |
| New | 278, 614, 662, 478, 578 | **578 ms** |

~11x faster. Base variance is large (one 10.4 s frame); the new build stays under 0.7 s.

## Fidelity

`cargo test --release`: 82 passed, 0 failed, 5 ignored.

Export-vs-preview fidelity (`export_fidelity_tests`, nocapture):

| Case | mean | worst | bound |
|---|---|---|---|
| ink-200 (preview at full side, 8192 cap, 1x1 compare) | 0.73 | 4.77 | <1.0 / <6.0 |
| ink-200 at 2048 texture limit | 1.80 | 15.99 | <2 / <16 (unchanged) |
| lead-400 | 0 | 0 | |
| stipple-160 | 0 | 0 | |
| chars-120 | 0.99 | 6.17 | |

The Ink full-size case changed from `compare` with a 2x4 block split and worst < 4 to
`compare_on(..., 8192, (1,1))` with mean < 1.0, worst < 6.0: the preview is now a
coverage approximation drawn at the requested side, not the export downsampled, so it is
compared per pixel at its own size. PNG export itself is exact (0 differing pixels above).

Visual check: screenshots of both builds in the Ink view (400 columns, zebra) look the same
in tone, dot density and edges. New-build capture:
`~/.t3/userdata/browser-artifacts/browser-screenshot-localhost-mxd4oyp5-09f037d2.png`.

## Limits

- The preview is an approximation (area-weighted dots at screen size), not pixel-identical
  to the export. Exports are exact.
- The 2048 texture-limit case sits at worst 15.99 against a < 16 bound that this change did
  not touch. Tight margin; a future tweak to dot shading could trip it.
- Resizing the window or changing DPR re-draws the preview at the new side
  (~120-400 ms at 400 columns), where the base kept one fixed 3200 px texture.
- PNG export at 3200 px still takes ~1.9 s native (was 3.1-3.7 s); it is off the switching
  path.
- Browser settings changes (slider/colour) were not timed in the browser; staleness is
  ruled out by the `grid_gen` cache key, which `rebuild()` bumps on every change.
- Single machine, single browser, n=5 per cell.

## Disk

Internal disk free (KB): 10,609,312 before builds; 10,236,924 after base wasm build;
10,212,512 after new build. Wasm builds used one scratch target (~371 MB) on the internal
disk, reused for both builds, and removed afterwards. Native tests used the existing
external target `/Volumes/LUQMAAN/projects/ascii-image-generator/target`.
Wasm sizes: base 7,725,083 B, new 7,728,705 B.
