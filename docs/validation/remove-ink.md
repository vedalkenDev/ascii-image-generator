# Remove Ink on paper

Ink on paper is removed from the public style catalog. The eight remaining styles keep their order. Stipple, Newsprint, and the Columns slider default of 500 are unchanged.

`Style::ALL` owns the native cards, web dock, and typed style command indexes. The keyboard handler resolves numbered shortcuts against that dock. Keys 1–8 select styles. Key 9 returns without handling the event. The public `Style::Ink` variant, glyph mapping, glyph CSS, and `assets/styles/ink.png` are removed.

Low-level `Look::InkPaper` rendering, export, and fidelity fixtures remain. Fixtures now construct their settings directly. No public style command selects that look. This change does not rewrite the renderer or change rendering algorithms.

## Verification

- `cargo test style::tests -- --nocapture` passed all 6 tests, including the exact eight-style order and absence of an Ink look in the catalog.
- `cargo test panel::tests -- --skip kept_results_stay_within_budget_and_a_result_past_it_still_shows --skip every_change_shows_its_own_result_and_going_back_reuses_it` passed all 13 selected tests. Dock and parser checks reject Ink names and the former index 8. The two longer cache/export campaigns were outside this catalog check.
- `cargo test web_style_specimens_exist_for_every_style` passed. Every remaining style has its specimen PNG.
- `trunk build --release` passed, including an incremental rebuild after the keyboard change. Compiler warnings concern the existing unused Feedback text method, SVG raster helper, and getrandom dependencies.
- Release browser smoke at 1280 × 800 showed eight styles in order and no Ink entry. After a generated PNG upload, shortcuts 1–8 selected indexes 0–7. Key 9 left Stipple selected and did not prevent the event. Columns remained 500.
- At 390 × 844, all eight style radio controls selected successfully. The range and exact-number controls both remained 500. The page width was 390, with the existing horizontally scrollable dock.
- `git diff --check` passed. No performance benchmark or exhaustive cache-budget campaign was run.

[Desktop evidence](remove-ink/desktop.png) and [mobile evidence](remove-ink/mobile.png) show Stipple in the release build.

## Storage

Internal free space was 44 GiB before builds and 44 GiB after cleanup. Native tests used the preserved external cache at `/Volumes/LUQMAAN/projects/ascii-image-generator/target`. The disposable internal WASM target reached 361 MiB and its distribution reached 7.4 MiB. The preview tab and server were closed. Process and open-file checks found no active users before those two scratch directories were removed. Existing caches, distributions, downloads, validation history, and unrelated untracked files were preserved.
