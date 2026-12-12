# Cosmic Archive · Ten Double Diamond rounds

Each round started from the existing editor. The alternatives below are design choices, not claims about user research or A/B results.

| Round | Discover | Define | Develop | Deliver and check |
| --- | --- | --- | --- | --- |
| 1 · Identity | The tab had no distinct icon. | Recognize the site away from the editor. | Compare a wordmark with the planet already in Transit. | A small orbit icon and a [sharing card](../../../assets/archive-card.png) made from the renderer. Checked the local assets. |
| 2 · Opening | A cold load showed a blank work area. | Acknowledge loading without delaying input. | Consider a fixed sequence or a trace tied to real startup. | The orbit draws while the module loads. [Opening plate](intro.png) gives way to the canvas on readiness. |
| 3 · First image | Transit looked like an existing upload. | Distinguish the sample from someone's file. | Compare permanent instructions with a sample-only label. | [Sample and open action](opening.png) change on file selection. |
| 4 · Drop | An outline gave no clue what would happen. | Explain which edits survive. | Compare a fixed hint with a contextual target. | [Drop feedback](drop.png) changes after upload and clears on exit. |
| 5 · Styles | A selection could vanish when the window narrowed. | Keep the current treatment identifiable. | Compare forced centering with scrolling only when clipped. | Fixed marks and conditional scrolling keep [Amber visible](width-390.png). |
| 6 · Sliders | Rendering may lag behind a moving hand. | Show the requested value immediately. | Compare redrawing every event with deferring conversion. | The field follows the thumb. Release flushes the last value and Undo restores the start. |
| 7 · Comparison | A/B hid what was pinned. | Make comparison discoverable. | Compare another toolbar row with contextual help. | The reference names the saved style and grid width. Press ? for shortcuts or hold O for the original. |
| 8 · Drawers | Phone options moved from the desktop direction. | Tie motion to placement. | Compare a universal fade with a short bottom entrance. | [Phone drawer](adjust-360.png) leaves the art visible. Touch simulation checked opening and closing. |
| 9 · Export | The size unit could wrap alone. Pointer exit could restart a timer on a focused link. | Keep the download readable and reachable. | Compare a wider toast with grouping file details underneath. | Narrow notices group size and units. Hover and keyboard focus each pause dismissal. |
| 10 · Access | Some repeated interactions animated even for keyboard use. | Keep controls immediate across input modes. | Compare shorter transitions with skipping them for keyboard navigation and reduced motion. | Checked the reduced-motion setting, keyboard shortcuts and small touch layouts. |

## Reproduce

Build with `trunk build --release`. Run `node scripts/editor-smoke.cjs dist <screenshot-directory>` with Playwright Core on the Node path and CHROME set to the Chromium executable. The test serves local files through request interception. [Results](checks.txt) cover the integrated build.

The review used Chromium with emulated viewports. Physical touch devices, Firefox, Safari and social-site link extraction remain unverified. The sharing URL assumes the existing GitHub Pages path.
