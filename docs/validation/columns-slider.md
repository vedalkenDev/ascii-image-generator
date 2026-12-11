# Columns slider

The Columns control is a horizontal slider with an exact-number field. The shared opening default is 500 columns. The range remains 16–700 with a step of 1.

The implementation retains `Settings.cols` and `Command::Columns`. It removes the step buttons and their handlers and CSS. Both inputs sync from app state without replacing the focused element. The slider uses the existing range styling and fill helper. Its `change` event does not repost the value already sent by `input`.

## Verification

- `cargo test panel::tests -- --nocapture` reported 14 passing tests with no failures, including empty and first-upload defaults, style changes, replacement, exact-number entry, and cache round trips. The remaining `kept_results_stay_within_budget_and_a_result_past_it_still_shows` test was interrupted after about ten minutes. That existing test performs 80 cache-budget/export comparisons at the new default; the full panel suite did not complete.
- `cargo test first_still_opens_in_the_lead_and_a_replacement_keeps_what_was_chosen` passed. The existing test now asserts 500 columns on the first upload.
- `trunk 0.21.14 build --release` passed with a disposable internal WASM target and distribution.
- `git diff --check` passed. The source diff was checked for obsolete stepper references and unrelated changes.
- T3 browser, desktop 1280 × 800: empty and first-upload values were 500. ArrowRight changed both inputs to 501. Focus stayed on the same slider node. Choosing Terminal preserved 501 and the rendered status reported 501 columns.
- T3 browser, mobile viewport 390 × 844: a fresh page opened at 500. ArrowLeft changed both inputs to 499 without focus loss. Uploading the specimen and choosing Spectrum preserved 499. Neither layout had horizontal document overflow.
- The native test build reported the existing unused `Feedback::text` warning. The WASM build reported unused `rasterize_svg_at`, `getrandom`, and `getrandom_04` warnings.

The browser checks used `assets/styles/colour.png`. Mobile verification used a desktop browser resized to a mobile viewport, not physical touch hardware. Native verification used Rust tests, not a native GUI session.

| Before | After | Why |
| --- | --- | --- |
| Columns decrement and increment buttons | Native range slider with readable exact value | Direct selection across the full range, keyboard support, and existing archival control styling |

[Desktop evidence](columns-slider/desktop.png) and [mobile evidence](columns-slider/mobile.png) show the release build.

## Storage

Internal free space was 44 GiB before building and 44 GiB after cleanup. Native tests used `/Volumes/LUQMAAN/projects/ascii-image-generator/target`, which is preserved. No internal native cache was created. The disposable WASM target reached 361 MiB. The preview tab and server were closed, and an open-file/process check found no users of the scratch directory before its removal. The scratch target, distribution, and downloaded build tool were removed. Existing `dist`, downloads, unrelated caches, and pre-existing untracked files were preserved.
