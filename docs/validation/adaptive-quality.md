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

The runner calls the web build's PNG renderer with one adaptive recipe at 112 columns and a 1600-pixel target. Inputs 001–050 are reference images. Inputs 051–100 are generated sets of ten rotated line fields, concentric curves, lettering samples, stepped exposures and noisy backgrounds. The browser blocks external requests. The input image and rendered PNG remain available for each case.

The scorer checks input equality and matching dimensions. It averages pixels at widths of 32 and 96 pixels to approximate viewing the artwork at two distances. Tone is the correlation of luminance after subtracting the mean. Edge is cosine similarity of the horizontal and vertical gradient fields. Higher scores mean closer agreement on that measurement. Both can miss changes in overall brightness, colour and recognisability. Review the largest regressions individually.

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
