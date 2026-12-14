# Check adaptive ASCII quality

Use two release builds, the same installed Chromium, and the same 50 local reference files. The [source manifest](../../scripts/quality-sources.json) lists the relative paths, Wikimedia Commons pages and exact SHA-256 hashes. The images are separate from the repository. The runner needs Node with playwright-core and a CHROME executable. Scoring needs Python with Pillow and NumPy.

```sh
node scripts/quality-bench.cjs "$BASE_DIST" "$INPUTS" "$REPORT/before"
node scripts/quality-bench.cjs "$NEW_DIST" "$INPUTS" "$REPORT/after"
python3 scripts/quality-score.py "$REPORT/before" "$REPORT/after" > "$REPORT/scores.csv"
REPORT_ID=$(node -e 'console.log(crypto.randomUUID())')
sed "s/__REPORT_ID__/$REPORT_ID/" scripts/quality-review.html > "$REPORT/quality-review.html"
printf 'Report %s\n' "$REPORT_ID"
```

The runner calls the web build's PNG renderer with one adaptive recipe with a 1600-pixel target. The optional fourth argument selects 60 or 112 columns. It defaults to 112. Inputs 001–050 are reference images. Inputs 051–100 are generated sets of ten rotated line fields, concentric curves, lettering samples, stepped exposures and noisy backgrounds. The browser blocks external requests. The input image and rendered PNG remain available for each case.

The scorer checks input equality and matching dimensions. It averages pixels at widths of 32 and 96 pixels to approximate viewing the artwork at two distances. Tone is the correlation of luminance after subtracting the mean. Edge is cosine similarity of the horizontal and vertical gradient fields. Higher scores mean closer agreement on that measurement. Both can miss changes in overall brightness, colour and recognisability. Review the largest regressions individually.

Review the [style proofs](style-standards.md) alongside the automatic renders. A closer match to the source can still be a visual tie.

## What the scores measure

We tested the premise that greater fidelity predicts better typography. A control image with no characters scored higher on all four measures on all 50 references at both widths. To reproduce this control, downsample each grayscale source to the character grid (columns by half the proportional height) with a box filter, then enlarge with nearest-neighbour sampling. Compare it with the source using the same scorer. This favours a mosaic that preserves the input, even when the design calls for pronounced strokes and negative space.

The 60-column portrait 001 also ranked third among the 50 references for improvement in tone at 96 pixels. Its blind recognisability rating was a tie. This is one observation, not an estimate of overall preference.

## Gate a candidate locally

Run the comparison above separately for 60 and 112 columns. Use a fresh report directory and review ID for each width. For 60 columns, append `60` to both benchmark commands. Keep the build order fixed throughout. Check that the scorer reports 100 distinct inputs. Keep Python assertions enabled.

Run the slider benchmark once per build on the same idle machine with the same Chromium version. Use the same pair of timing files for both widths. The slider benchmark uses its own 700-column recipe.

```sh
node scripts/slider-bench.cjs "$BASE_DIST" > "$REPORT/slider-before.json"
node scripts/slider-bench.cjs "$NEW_DIST" > "$REPORT/slider-after.json"
node scripts/quality-gate.mjs "$REPORT/scores.csv" "$REPORT/slider-before.json" "$REPORT/slider-after.json"
```

The command prints JSON. Without ratings, a clean automated comparison exits 3. After blind review, append the expected report ID and the raw rating exports for that width. For a chat round, read the expected ID from its private mapping after voting.

```sh
REPORT_ID=$(node -p "JSON.parse(require('node:fs').readFileSync(process.argv[1], 'utf8')).reportId" "$ROUND/mapping.json")
node scripts/quality-gate.mjs "$REPORT/scores.csv" "$REPORT/slider-before.json" "$REPORT/slider-after.json" "$REPORT_ID" "$ROUND/ratings.json"
```

For offline review, use the ID recorded when you created the page. Replace the last argument with the latest export from each session. Keep the build revisions and width with the evidence. The CSV and timing files contain no build IDs, so the gate cannot verify their provenance.

Both widths must exit 0. These thresholds are developer acceptance criteria. They do not establish statistical significance.

- The gate requires all 100 unique sample IDs. It computes after minus before for tone and edge at both scales. It reports the five largest losses per group. A drop over 0.030 on any measurement or over 0.002 on any group mean fails. At least one reference from 001 through 050 must visibly differ at the pixel level. The measurements flag losses. Only the blind review can establish a preference.
- Slider runs must match on browser and target. Drag duration, 95th percentile frame gap, maximum frame gap and release time each allow 20% above baseline plus one 60 Hz frame. Updates per second may fall by at most 20%. Inspect raw traces for scheduling noise.
- Blind votes must cover at least ten distinct references. The candidate must win a strict majority of the reviewed images. Each image gets one result, regardless of how often it was reviewed. A win requires more candidate votes than baseline votes and ties combined. One win and nine ties cannot pass. Use only explicit human choices for the current comparison.
- Exit 1 indicates a regression or insufficient gain, even if review remains open. Exit 2 indicates invalid or missing input files. Exit 3 means only visual review remains. Run `node --test scripts/quality-*.test.mjs` to check the tooling.

## Review ten full-size pairs in chat

After running the two benchmarks, set `BASE_REV` and `NEW_REV` to distinct identifiers for the exact builds. Choose a fresh directory for each reviewer and round. This workflow needs only Node and the two benchmark folders. Skip the HTML preparation steps above.

```sh
ROUND="$REPORT/round-1"
node scripts/quality-curate.mjs prepare "$REPORT/before" "$REPORT/after" "$ROUND" "$BASE_REV" "$NEW_REV"
```

Portrait 001 comes first so the reviewer can revisit a previous preference with fresh eyes. The remaining cases appear in random order. They cover bird flight (043), architecture (009, 011), dark scenes (021, 033), fine patterns (014, 023), a graphic (024) and sign lettering (045). Each pair gets an independent random A/B assignment.

Show one pair at a time. Embed both original PNGs directly in chat using absolute paths, labelled **A** and **B**, starting with `01-A.png` and `01-B.png`. Let the reviewer open either at full resolution. Keep the mapping, ratings, earlier preferences and automated scores private until the round ends. Ask for A, B or tie and wait for an explicit choice. Never carry a vote forward from an earlier comparison.

Set `PAIR` to the two-digit pair number (01 through 10) and `CHOICE` to the response (`A`, `B` or `tie`). Record each answer before showing the next pair.

```sh
node scripts/quality-curate.mjs vote "$ROUND" "$PAIR" "$CHOICE"
```

The default criterion is `overall`. Append `silhouette`, `tone`, `texture` or `recognisability` if the reviewer names that reason. The original PNG view uses the existing `fit` category. The first vote creates `ratings.json`. To resume, reuse the same directory and continue with the next unanswered pair. Preparation refuses to overwrite a round.

The private `mapping.json` stores the build IDs, assignments and session ID. The report ID depends on the ordered build IDs, manifest hashes, source PNGs and renders. Prepare a new round whenever a build or input changes. To tally the answers collected so far, run `node scripts/quality-votes.mjs "$ROUND/ratings.json"`.

## Collect blind ratings offline

Record the report ID with the ordered before and after build revisions and render settings. Use a fresh ID whenever either build or the inputs change. The ID identifies the comparison by convention. The review page cannot verify build contents. Give each reviewer the same copy of the page and both render folders. Keep the revision record and scores separate until voting ends.

You can also copy the HTML unchanged and append `#reportId=YOUR_ID` to its local file URL. An embedded ID takes precedence. Use an opaque ID so the address gives no clues.

1. Open `quality-review.html` locally in Chromium. Choose 10 random pairs or all 50. The page randomises the order and swaps sides independently for each pair.
2. Press **V** to cycle through fit, 96 px and 32 px. Compare the same view on both sides.
3. Pick the main reason for your choice. Keys **1** through **5** select overall impression, silhouette, tone, texture or recognisability. Each pair starts at **Overall**.
4. Press **←** or **→** to choose a side, or **T** for a tie. The page advances immediately.
5. Choose **Save ratings** after any vote. The page downloads a JSON snapshot and sends nothing over the network. Closing or reloading ends the session. Keep only the latest snapshot per session for aggregation.

## Combine ratings

Run this command on the exports for one comparison.

```sh
node scripts/quality-votes.mjs "$RATINGS"/ratings-*.json > "$REPORT/preferences.json"
```

The command counts before wins, ties and after wins overall, by viewing scale, by reason and by image. Partial rounds contribute only the votes cast. Reasons describe what drove each vote. Reviewers do not score every criterion independently. Compare counts alongside coverage, since short rounds can include different images.

The command rejects mixed report IDs, duplicate sessions, repeated images within a session and invalid ratings. A session identifies one round, so the session count can differ from the number of people. Keep human preferences separate from automated measurements and test fixtures.

## Check the review controls

Run `node scripts/quality-review-smoke.cjs "$REPORT"` after preparing the comparison. It runs both round lengths offline in headless Chromium and checks keyboard input, image pairing and downloaded ratings. The simulated votes stay in the temporary browser profile.
