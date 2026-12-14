//! Balance the light a viewer sees when the gaps between characters disappear.
use super::{luma, shape::coverage, Cell, Charset, ColorKind, Dither, Mark, Samples, Settings};

pub(super) fn balance(samples: &Samples, s: &Settings, cells: &mut [Cell]) {
    if samples.map.is_some()
        && s.adaptive
        && s.auto_levels
        && s.color
        && s.color_kind == ColorKind::Source
        && !s.invert
        && s.grain == 0.
        && s.focus.strength == 0.
        && s.mark == Mark::Chars
        && s.charset == Charset::Alphanumeric
        && s.custom_ramp.is_none()
        && s.dither == Dither::Default
    {
        compose(&samples.rgb, cells, samples.cols as usize);
    }
}

// A summed area table of source minus predicted print luminance. Only the
// difference is needed, so large grids need one extra value per cell.
struct Residual {
    sums: Vec<f64>,
    stride: usize,
    rows: usize,
}

impl Residual {
    fn new(source: &[[f32; 3]], cells: &[Cell], cols: usize) -> Self {
        let rows = source.len() / cols;
        let stride = cols + 1;
        let mut sums = vec![0.; stride * (rows + 1)];
        for y in 0..rows {
            let mut row = 0.;
            for x in 0..cols {
                let i = y * cols + x;
                let cell = &cells[i];
                let printed = luma(cell.color.map(|v| f32::from(v) / 255.0)) * coverage(cell.ch);
                row += f64::from(luma(source[i]) - printed);
                sums[(y + 1) * stride + x + 1] = sums[y * stride + x + 1] + row;
            }
        }
        Self { sums, stride, rows }
    }

    fn mean(&self, x: usize, y: usize, r: usize) -> f32 {
        let left = x.saturating_sub(r);
        let right = (x + r + 1).min(self.stride - 1);
        let top = y.saturating_sub(r / 2);
        let bottom = (y + r / 2 + 1).min(self.rows);
        let strip =
            |row: usize| self.sums[row * self.stride + right] - self.sums[row * self.stride + left];
        ((strip(bottom) - strip(top)) / ((bottom - top) * (right - left)) as f64) as f32
    }
}

fn compose(source: &[[f32; 3]], cells: &mut [Cell], cols: usize) {
    let field = Residual::new(source, cells, cols);
    // Character cells are twice as tall as they are wide.
    let radius = (cols / 32).max(2);
    let average = field.mean(0, 0, cols.max(2 * field.rows));
    for (i, cell) in cells.iter_mut().enumerate() {
        let ink = coverage(cell.ch);
        if ink == 0. {
            continue;
        }
        let x = i % cols;
        let y = i / cols;
        let fine = field.mean(x, y, 0);
        let mid = field.mean(x, y, (radius / 3).max(1));
        let broad = field.mean(x, y, radius);
        let tone = luma(source[i]);
        // Correct broad patches together. Retain scene lighting by keeping
        // part of the automatic exposure adjustment in the middle range.
        let lighting = (broad - average) * 0.15 + (mid - broad) * 0.31;
        let mut boundary = 0.0_f32;
        let mut detail = 0.0_f32;
        for j in [
            i.saturating_sub(1).max(i - x),
            (i + 1).min(i - x + cols - 1),
            i.checked_sub(cols).unwrap_or(i),
            (i + cols).min(source.len() - cols + x),
        ] {
            let delta = tone - luma(source[j]);
            detail += delta;
            if delta.abs() < 0.06 {
                continue;
            }
            let missing = fine - field.mean(j % cols, j / cols, 0);
            // Only reinforce lost contrast on the same side of the source
            // edge. A correctly separated silhouette needs no extra outline.
            if missing * delta > 0. && missing.abs() > boundary.abs() {
                boundary = missing.clamp(-delta.abs(), delta.abs());
            }
        }
        // Keep fine detail in phase with the source. A residual alone
        // can flatten the very strokes that distinguish adjacent letters.
        let error =
            lighting + 0.14 * (fine - mid) + 0.24 * boundary + 0.24 * detail.clamp(-0.6, 0.6);
        let rgb = cell.color.map(f32::from);
        let peak = rgb.iter().copied().fold(0., f32::max);
        let gain = 1.0 + (error / (ink * luma(rgb) / 255.).max(0.26)).clamp(-0.22, 0.22);
        cell.color = rgb.map(|v| (v * gain.min(255. / peak.max(1.))).round() as u8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::ascii::automatic_style;
    use crate::style::Style;

    #[test]
    fn palette_edits_recompute_default_screens() {
        use crate::ascii::{convert_samples, recolour, sample_grid, GlyphRamp};
        let image = image::RgbaImage::from_fn(240, 64, |x, _| {
            let v = if x % 4 < 2 { 255 } else { 0 };
            image::Rgba([v, v, v, 255])
        });
        for s in [automatic_style(60).1, Style::Terminal.settings(60)] {
            let grid = sample_grid(&image, &s, true);
            let cells = convert_samples(&grid, &s).2;
            let mut edited = s;
            edited.color_kind = ColorKind::Gradient;
            assert!(recolour(&grid, &s, &edited, &cells).is_none());
            let recolored = convert_samples(&grid, &edited).2;
            assert!(recolour(&grid, &edited, &s, &recolored).is_none());
            edited = s;
            edited.custom_ramp = GlyphRamp::parse("JX");
            assert!(convert_samples(&grid, &edited)
                .2
                .iter()
                .all(|c| matches!(c.ch, 'J' | 'X')));
        }
    }

    #[test]
    fn restores_a_thin_silhouette_against_a_flat_backdrop() {
        let mut src = vec![[0.6; 3]; 32 * 16];
        for y in 0..16 {
            src[y * 32 + 15] = [0.15; 3];
        }
        let mut cells = vec![
            Cell {
                compact: false, paper: None,
                ch: 'M',
                color: [190; 3]
            };
            src.len()
        ];
        compose(&src, &mut cells, 32);
        assert!(cells[15].color[0] + 20 < cells[14].color[0]);
        assert_eq!(cells[15].ch, cells[14].ch);
        assert_eq!(cells[0].color, cells[31].color);
    }

    #[test]
    fn recovers_broad_tones_without_filling_negative_space() {
        let src: Vec<_> = (0..64 * 32)
            .map(|i| [if i % 64 < 32 { 0.18 } else { 0.72 }; 3])
            .collect();
        let mut cells = vec![
            Cell {
                compact: false, paper: None,
                ch: 'M',
                color: [175; 3]
            };
            src.len()
        ];
        cells[0] = Cell {
            compact: false, paper: None,
            ch: ' ',
            color: [0; 3],
        };
        compose(&src, &mut cells, 64);
        assert_eq!(cells[0].color, [0; 3]);
        assert!(cells[12].color[0] < 175 && cells[48].color[0] > 175);
    }
}
