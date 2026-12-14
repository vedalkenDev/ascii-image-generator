//! Balance the light a viewer sees when the gaps between characters disappear.
mod masks;

use super::{
    automatic_style, luma, shape::coverage, Cell, Charset, ColorKind, Dither, Mark, Samples,
    Settings, GROUND_RGB,
};
use crate::style::Style;

// Compare the requested recipe before adaptive metering changes its exposure
// or enables directional strokes. Fine grids keep their existing fast path.
pub(super) fn uses_feedback(samples: &Samples, s: &Settings) -> bool {
    samples.web
        && samples.cols <= 160
        && samples.rgb.len() <= 32_768
        && samples.contours.is_some()
        && (*s == Style::Terminal.settings(s.cols)
            || (samples.map.is_some() && *s == automatic_style(s.cols).1))
}

fn mask(ch: char) -> [f32; 4] {
    masks::MASKS[ch as usize - 32].map(|a| f32::from(a) / 255.)
}

fn mean(values: [f32; 4]) -> f32 {
    values.iter().sum::<f32>() * 0.25
}

// Approximate the export at reading distance. The four quadrants retain
// signed horizontal, vertical and diagonal contrast, but lose fine strokes.
// Browser hinting and other export sizes can change coverage slightly.
pub(super) fn fit_edges(
    cells: &mut [Cell],
    cols: usize,
    patches: &[[u8; 16]],
    ramp: &[char],
    s: &Settings,
) {
    let ground = luma(GROUND_RGB.map(f32::from));
    let terminal = s.color_kind == ColorKind::Duo;
    let white = if terminal {
        luma(s.duo_paper.map(f32::from))
    } else {
        255.
    };
    let max_shift = if terminal { 0.03 } else { 0.018 };
    let span = (white - ground) * mean(mask('@'));
    for (i, patch) in patches.iter().enumerate() {
        let cell = cells[i];
        if !cell.ch.is_ascii_graphic() || matches!(cell.ch, '/' | '\\' | '|') {
            continue;
        }
        let x = i % cols;
        let left = if x > 0 { cells[i - 1].ch } else { ' ' };
        let right = if x + 1 < cols { cells[i + 1].ch } else { ' ' };
        // Leave paired stems and continuous rules from rhythm intact.
        let paired = |a, b| {
            matches!(
                (a, b),
                ('(', ')') | ('p', 'q') | ('b', 'd') | ('-', '-') | ('_', '_') | ('=', '=')
            )
        };
        if paired(left, cell.ch) || paired(cell.ch, right) {
            continue;
        }
        let source = [0, 2, 8, 10].map(|k| {
            [k, k + 1, k + 4, k + 5]
                .map(|j| f32::from(patch[j]))
                .iter()
                .sum::<f32>()
                / 1020.
        });
        let center = mean(source);
        if source.iter().all(|v| (v - center).abs() < 0.09) {
            continue;
        }
        let ink = luma(cell.color.map(f32::from)) - ground;
        let original = mean(mask(cell.ch));
        let loss = |alpha: [f32; 4]| {
            let printed = alpha.map(|a| ground + a * ink);
            let average = mean(printed);
            let tone_error = average - (ground + span * center);
            let edge_error = std::array::from_fn(|k| {
                (printed[k] - average - span * (source[k] - center)).powi(2)
            });
            tone_error * tone_error + mean(edge_error)
        };
        // Require a 15% drop and at least one squared luminance level.
        let mut best = loss(mask(cell.ch)) * 0.85 - 1.;
        for &ch in ramp {
            if ch == ' '
                || ch == left
                || ch == right
                || (x >= 2 && cells[i - 2].ch == ch)
                || (i >= cols && cells[i - cols].ch == ch)
                || (i >= 2 * cols && cells[i - 2 * cols].ch == ch)
                || cells.get(i + cols).is_some_and(|c| c.ch == ch)
                || (terminal && ch.is_ascii_alphanumeric() != cell.ch.is_ascii_alphanumeric())
            {
                continue;
            }
            let alpha = mask(ch);
            if (mean(alpha) - original).abs() > max_shift {
                continue;
            }
            let error = loss(alpha);
            if error < best {
                best = error;
                cells[i].ch = ch;
            }
        }
    }
    if !terminal {
        restore_tone(cells, patches, ground, span);
    }
}

// Match the light left after the spaces inside each glyph have shown
// through. Preserve hue and limit the correction to avoid clipping colour.
fn restore_tone(cells: &mut [Cell], patches: &[[u8; 16]], ground: f32, span: f32) {
    for (cell, patch) in cells.iter_mut().zip(patches) {
        if !cell.ch.is_ascii_graphic() { continue; }
        let coverage = mean(mask(cell.ch));
        let rgb = cell.color.map(f32::from);
        let light = luma(rgb);
        let source = patch.iter().map(|&v| f32::from(v)).sum::<f32>() / (16. * 255.);
        // Pull excess ink out of shadows. Brightening thin strokes here
        // makes the gaps inside letters compete with the subject.
        let target = ((source - 0.16) / 0.84).max(0.) * span;
        let error = target - coverage * (light - ground);
        let gain = 1. + (0.55 * error / (coverage * light).max(6.)).clamp(-0.20, 0.);
        cell.color = rgb.map(|v| (v * gain).round() as u8);
    }
}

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

    #[test]
    fn a_left_lit_edge_moves_ink_left_in_the_export_at_both_widths() {
        for cols in [60, 112] {
            for s in [automatic_style(cols).1, Style::Terminal.settings(cols)] {
                let color = if s.adaptive { [255; 3] } else { s.duo_paper };
                let mut row = vec![Cell { placement: None, ch: ' ', color }; cols as usize];
                row[1].ch = 'J';
                let contrast = |cells: &[Cell]| {
                    let image = crate::io::mosaic_rgba(cols, 1, cells, Mark::Chars);
                    let width = image.width() / cols;
                    let mut difference = 0;
                    for y in 0..image.height() {
                        for x in 0..width / 2 {
                            difference += i32::from(image.get_pixel(width + x, y)[1])
                                - i32::from(image.get_pixel(2 * width - 1 - x, y)[1]);
                        }
                    }
                    difference
                };
                assert!(contrast(&row) < 0);
                let patch = std::array::from_fn(|i| if i % 4 < 2 { 255 } else { 0 });
                fit_edges(
                    &mut row,
                    cols as usize,
                    &vec![patch; cols as usize],
                    super::super::photo::ink_ramp(s.charset),
                    &s,
                );
                assert!(contrast(&row) > 0);
                if s.adaptive {
                    // Automatic colour can lower the lightness of the edge,
                    // but a neutral source must stay neutral.
                    let [r, g, b] = row[1].color;
                    assert!(r >= 204 && r == g && g == b);
                } else {
                    assert_eq!(row[1].color, color);
                }
                assert_eq!(row.iter().filter(|c| c.ch != ' ').count(), 1);
            }
        }
    }

    #[test]
    fn measured_light_keeps_paper_and_highlights_intact() {
        let bright = Cell { placement: None, ch: '@', color: [220, 180, 140] };
        let paper = Cell { placement: None, ch: ' ', color: [255; 3] };
        let mut cells = [bright, paper, bright];
        let before = crate::io::mosaic_rgba(3, 1, &cells, Mark::Chars);
        let ground = luma(GROUND_RGB.map(f32::from));
        restore_tone(&mut cells, &[[16; 16], [16; 16], [255; 16]], ground, (255. - ground) * mean(mask('@')));
        let after = crate::io::mosaic_rgba(3, 1, &cells, Mark::Chars);
        let mut changed = false;
        for (x, y, pixel) in before.enumerate_pixels() {
            let next = after.get_pixel(x, y);
            if x < before.width() / 3 {
                assert!(next[0] <= pixel[0]);
                changed |= next[0] < pixel[0];
            } else {
                assert_eq!(pixel, next);
            }
        }
        assert!(changed);
    }

    #[test]
    fn palette_edits_cannot_reuse_glyphs_fitted_for_another_ink() {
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
                placement: None,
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
                placement: None,
                ch: 'M',
                color: [175; 3]
            };
            src.len()
        ];
        cells[0] = Cell {
            placement: None,
            ch: ' ',
            color: [0; 3],
        };
        compose(&src, &mut cells, 64);
        assert_eq!(cells[0].color, [0; 3]);
        assert!(cells[12].color[0] < 175 && cells[48].color[0] > 175);
    }
}
