# Component registry

| Family | Existing implementation | Status | Notes |
| --- | --- | --- | --- |
| Action button | `press_button` in `src/main.rs` | Proposed | See [button](button.md). Disabled, keyboard and screen-reader behaviour needs review. |
| Choice chip | `chip` in `src/main.rs` | Existing | Used for choices and export actions; behaviour parity is not yet documented. |
| Look card | `look_card` in `src/main.rs` | Existing | Renders the look on the fixed specimen from `src/specimen.rs`, never on the upload, so the card reads the same at every size and for every still. |
| Preset chip | `preset_chip` in `src/main.rs` | Existing | Specimen preview plus a wrapped name. Two across; a lone last preset spans the row. |
| Mark chip | `mark_chip` in `src/main.rs` | Existing | Cells, Shaded and Chars, each with a drawn symbol rather than a font glyph. |
| Alternative card | `alternative_card` in `src/main.rs` | Existing | The upload in another treatment, under the preview. Names shrink to fit (7 to 11 px) and keep a gap. |
| Chip frame and focus ring | `chip_frame`, `focus_ring` in `src/main.rs` | Existing | Shared fill, border and hover for chips; a 1.5 px accent ring when a control has keyboard focus. |
| Dial | `archive_dial` in `src/main.rs` | Existing | Handles density and look values. |
| Colour picker | `duo_picker` in `src/main.rs` | Existing | Wraps an egui colour editor. |
| Section label | `section` in `src/main.rs` | Existing | Text primitive still needs extraction. |
