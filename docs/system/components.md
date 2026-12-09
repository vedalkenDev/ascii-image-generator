# Component registry

| Family | Existing implementation | Status | Notes |
| --- | --- | --- | --- |
| Action button | `press_button` in `src/main.rs` | Proposed | See [button](button.md). Disabled, keyboard and screen-reader behaviour needs review. |
| Choice chip | `chip` in `src/main.rs` | Existing | Used for choices and export actions; behaviour parity is not yet documented. |
| Style card | `style_card` in `src/main.rs` | Existing | Renders the style on the fixed specimen from `src/specimen.rs`, never on the upload. The web sidebar uses the same specimens, prerendered to `assets/styles/*.png`. |
| Web sidebar | `src/panel/web.rs`, `index.html` | Existing | Semantic HTML Style, Adjust, Export panel. Controls post commands; `sync` diff-writes state and never writes into a focused number field. |
| Mark chip | `mark_chip` in `src/main.rs` | Existing | Cells, Shaded and Chars, each with a drawn symbol rather than a font glyph. |
| Chip frame and focus ring | `chip_frame`, `focus_ring` in `src/main.rs` | Existing | Shared fill, border and hover for chips; a 1.5 px accent ring when a control has keyboard focus. |
| Dial | `archive_dial` in `src/main.rs` | Existing | Handles density and look values. |
| Colour picker | `duo_picker` in `src/main.rs` | Existing | Wraps an egui colour editor. |
| Section label | `section` in `src/main.rs` | Existing | Text primitive still needs extraction. |
