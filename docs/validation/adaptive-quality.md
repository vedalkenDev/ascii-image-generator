# Check adaptive ASCII quality

Use two release builds, the same installed Chromium, and the same 50 local reference files. The [source manifest](../../scripts/quality-sources.json) lists the relative paths, Wikimedia Commons pages and exact SHA-256 hashes. The images are separate from the repository. The runner needs Node with playwright-core and a CHROME executable. Scoring needs Python with Pillow and NumPy.

```sh
node scripts/quality-bench.cjs "$BASE_DIST" "$INPUTS" "$REPORT/before"
node scripts/quality-bench.cjs "$NEW_DIST" "$INPUTS" "$REPORT/after"
python3 scripts/quality-score.py "$REPORT/before" "$REPORT/after" > "$REPORT/scores.csv"
cp scripts/quality-review.html "$REPORT/"
```

The runner calls the web build's PNG renderer with one adaptive recipe at 112 columns and a 1600-pixel target. Inputs 001–050 are reference images. Inputs 051–100 are generated sets of ten rotated line fields, concentric curves, lettering samples, stepped exposures and noisy backgrounds. The browser blocks external requests. The input image and rendered PNG remain available for each case.

The scorer checks input equality and matching dimensions. It averages pixels at widths of 32 and 96 pixels to approximate viewing the artwork at two distances. Tone is the correlation of luminance after subtracting the mean. Edge is cosine similarity of the horizontal and vertical gradient fields. Higher scores mean closer agreement on that measurement. Both can miss changes in overall brightness, colour and recognisability. Review the largest regressions individually.

Open the report's quality-review.html locally for a blind comparison of the 50 reference pairs. Left and right are randomised per image. Select a preference or a tie and save the ratings file at the end. Record the build revisions separately and keep human preferences separate from automated measurements.
