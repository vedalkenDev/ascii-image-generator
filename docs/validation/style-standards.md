# Reviewing the eight web styles

Use the same source, column count and output size for both builds. Start at 60 columns and repeat at 112. View the whole piece at normal size before zooming in. A portrait should read as a person before the viewer notices individual marks.

After [rendering the benchmark](adaptive-quality.md), make a set of full-size PNG proofs for each build. Use the same source directory for both runs.

```sh
node scripts/style-proofs.cjs "$BASE_DIST" "$BASE_REPORT" "$ROUND/before" 60
node scripts/style-proofs.cjs "$NEW_DIST" "$BASE_REPORT" "$ROUND/after" 60
```

The proof set covers two portraits, a river, the station, a cat in snow, a dark photograph, signage, a line drawing and generated type. Inspect matching files in shuffled order. Record the visible reason for a choice before revealing the build. A tie counts as a tie.

| Style | Keep | Reject if |
| --- | --- | --- |
| Colour | Source hues and large areas of calm colour | Dark saturated objects disappear or flat backgrounds glitter |
| Spectrum | A smooth progression of colour with luminance | Colour bands invent edges across the sky or a face |
| Terminal | Distinct green letterforms that trace real contours | Repeated characters form stripes across the eyes or obscure lettering |
| Amber CRT | Sparse punctuation and a readable amber silhouette | Glow joins separate strokes or fills small gaps |
| Newsprint | Connected dots in midtones and clean paper around edges | Dots cut through the station ribs or fill the snow |
| Hatch | Long diagonal strokes with crossing ink in the midtones | Strokes fragment into random dots or run across an outline |
| Scan | Alternating teal lines that preserve the subject | Thin horizontal features disappear between rows |
| Stipple | Dots whose local density carries the form | A quiet field becomes a regular grid or shadow detail vanishes |

Compare the downloaded artwork with the settled editor at the same scale. Exercise drag, release, undo and redo. Reject any stale export or unexplained change after undo. Check the worst scoring cases individually. Numeric similarity alone cannot establish that an image looks better.
