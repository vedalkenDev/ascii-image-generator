//! Control mark density on the existing grid so text and image exports agree.
use super::{luma, neighbours, Dither, Look, Samples, Settings, Tone};

pub(super) struct Direction<'a> {
    subject: Option<&'a super::adaptive::Map>,
    profile: Profile,
    medium: Look,
    paper: Option<[f32; 3]>,
}

// Horizontal and vertical gains act on narrow features across each axis.
// Bias moves the midtones, leaving solid ink and bare paper fixed.
struct Profile {
    across: f32,
    down: f32,
    bias: f32,
    quiet: f32,
}

impl Profile {
    fn for_look(look: Look) -> Self {
        let (across, down, bias, quiet) = match look {
            Look::Blocks => (0.18, 0.18, 0.00, 0.08),
            Look::Visor => (0.12, 0.12, -0.12, 0.06),
            Look::Ansi => (0.24, 0.18, 0.12, 0.14),
            Look::Crt => (0.44, 0.52, -0.14, 0.12),
            Look::Dither => (0.38, 0.38, 0.00, 0.10),
            Look::Hatch => (0.42, 0.12, -0.16, 0.12),
            // Carry strokes on the skipped rows into the visible scanlines.
            Look::Scan => (0.28, -0.55, 0.24, 0.08),
            Look::Stipple => (0.30, 0.30, -0.22, 0.06),
        };
        Self {
            across,
            down,
            bias,
            quiet,
        }
    }
}

impl<'a> Direction<'a> {
    pub(super) fn new(grid: &'a Samples, s: &Settings) -> Option<Self> {
        if !grid.web
            || !s.auto_levels
            || s.custom_ramp.is_some()
            || s.dither != Dither::Default
            || s.invert
            || s.grain != 0.0
            || grid.cols < 4
            || grid.rows < 4
        {
            return None;
        }
        Some(Self {
            subject: grid.map.as_deref().filter(|_| s.adaptive),
            profile: Profile::for_look(s.look),
            medium: s.look,
            paper: backdrop(grid),
        })
    }

    pub(super) fn screen(&self, x: u32, y: u32, density: f32, values: &[Tone], cols: usize) -> Option<char> {
        // A cluster can swallow a narrow rib or stroke. Let the finer original
        // screen trace boundaries and reserve the larger pattern for flat ink.
        if matches!(self.medium, Look::Dither | Look::Hatch) {
            // Keep the original highlight and shadow cutoffs. In particular,
            // the five-step Hatch fills above 4/5 rather than speckling snow.
            if !(0.2..=0.8).contains(&density) {
                return None;
            }
            let i = y as usize * cols + x as usize;
            if neighbours(values, i, cols).iter().any(|v| (v - values[i].1).abs() >= 0.075) {
                return None;
            }
        }
        let threshold = match self.medium {
            // Grow one connected dot per tile. The manual Bayer option
            // keeps its dispersed screen.
            Look::Dither => {
                const RANK: [[u8; 4]; 4] =
                    [[12, 5, 6, 13], [4, 0, 1, 7], [11, 3, 2, 8], [15, 10, 9, 14]];
                (RANK[y as usize % 4][x as usize % 4] as f32 + 0.5) / 16.
            }
            // Cross the first hairline before thickening either stroke.
            // Rows and columns are phases along the two diagonals.
            Look::Hatch => {
                const RANK: [[u8; 5]; 5] = [
                    [0, 3, 1, 4, 2],
                    [5, 9, 11, 10, 12],
                    [8, 14, 22, 19, 17],
                    [6, 13, 20, 24, 21],
                    [7, 15, 16, 23, 18],
                ];
                let along = (x + y) % 5;
                let across = (x + 5 - y % 5) % 5;
                (RANK[along as usize][across as usize] as f32 + 0.5) / 25.
            }
            Look::Blocks if density == 0. => return Some(' '),
            _ => return None,
        };
        Some(if density > threshold { '█' } else { ' ' })
    }

    pub(super) fn density(&self, grid: &Samples, values: &[Tone], i: usize, step: f32) -> f32 {
        let cols = grid.cols as usize;
        let [left, right, up, down] = neighbours(values, i, cols);
        let centre = values[i].1;
        let horizontal = centre - (left + right) * 0.5;
        let vertical = centre - (up + down) * 0.5;
        let span = left.max(right).max(up).max(down).max(centre)
            - left.min(right).min(up).min(down).min(centre);
        let p = &self.profile;
        let vertical = if self.medium == Look::Scan {
            vertical
        } else {
            vertical.clamp(-0.16, 0.16)
        };
        let detail = p.across * horizontal.clamp(-0.16, 0.16) + p.down * vertical;
        let density = (step + detail + p.bias * step * (1. - step)).clamp(0., 1.);
        // Binary print screens can break a narrow stroke into isolated dots.
        // Increase separation only across a real boundary. Flat areas retain
        // the connected dot and crossed-line patterns of each medium.
        if matches!(self.medium, Look::Dither | Look::Hatch) && span > 0.10 {
            let contrast = ((span - 0.10) / 0.50).min(1.);
            return (density + contrast * (density - 0.5)).clamp(0., 1.);
        }
        // A weak average can hide an eye glint or a single backlit hair.
        // Preserve local structure before deciding how much paper to expose.
        if span >= 0.10 {
            return density;
        }
        let structured = || {
            grid.contours.as_ref().is_some_and(|patches| {
                let patch = &patches[i];
                patch.iter().max().unwrap() - patch.iter().min().unwrap() >= 32
            })
        };
        let raw = grid.rgb[i];
        let peak = raw.into_iter().fold(0., f32::max);
        let shadow = ((p.quiet - peak) / (p.quiet * 0.65)).clamp(0., 1.);
        let field = self.paper.map_or(0., |paper| {
            // Reserve empty paper for dark, near-identical border colours.
            let similar = ((0.075 - distance(raw, paper)) / 0.055).clamp(0., 1.);
            similar * ((0.5 - luma(paper)) / 0.25).clamp(0., 1.)
        });
        let quiet = field.max(shadow) * ((0.10 - span) / 0.075).clamp(0., 1.);
        if quiet <= 0. || structured() {
            return density;
        }
        let u = ((i % cols) as f32 + 0.5) / grid.cols as f32;
        let v = ((i / cols) as f32 + 0.5) / grid.rows as f32;
        let protected = self
            .subject
            .and_then(|m| m.weight(u, v))
            .unwrap_or(0.)
            .min(1.);
        density * (1. - quiet * (1. - protected))
    }
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0])
        .abs()
        .max((a[1] - b[1]).abs())
        .max((a[2] - b[2]).abs())
}

// A background must recur around the border and contrast with something
// inside. Do not treat an unbroken sky or a flat swatch as empty paper.
fn backdrop(grid: &Samples) -> Option<[f32; 3]> {
    let cols = grid.cols as usize;
    let rows = grid.rows as usize;
    let mut border = Vec::with_capacity(2 * (cols + rows));
    for (i, &pixel) in grid.rgb.iter().enumerate() {
        if i < cols || i >= grid.rgb.len() - cols || i % cols == 0 || i % cols == cols - 1 {
            border.push(pixel);
        }
    }
    let mid = border.len() / 2;
    border.select_nth_unstable_by(mid, |a, b| luma(*a).total_cmp(&luma(*b)));
    let paper = border[mid];
    if luma(paper) >= 0.5
        || border
            .iter()
            .filter(|&&c| distance(c, paper) < 0.045)
            .count()
            * 3
            < border.len() * 2
    {
        return None;
    }
    let min_area = (grid.rgb.len() / 50).max(1);
    (grid
        .rgb
        .iter()
        .filter(|&&c| distance(c, paper) > 0.18)
        .take(min_area)
        .count()
        == min_area)
        .then_some(paper)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ascii::{convert_samples, sample_grid, GlyphRamp};
    use crate::style::Style;
    use image::{Rgba, RgbaImage};

    #[test]
    fn newsprint_uses_a_dispersed_eight_cell_screen_and_respects_manual_bayer() {
        let mut s = Style::Newsprint.settings(16);
        let swatch = |value| {
            let img = RgbaImage::from_pixel(16, 16, Rgba([value, value, value, 255]));
            sample_grid(&img, &s, true)
        };
        let dark = convert_samples(&swatch(40), &s).2;
        assert!(dark.iter().all(|cell| cell.ch == ' '));
        let bright = convert_samples(&swatch(225), &s).2;
        assert!(bright.iter().all(|cell| cell.ch == '█' && cell.color == [255, 248, 228]));
        let sparse = convert_samples(&swatch(49), &s).2;
        for (i, cell) in sparse.iter().enumerate() {
            assert_eq!(cell.ch == '█', i % 8 == 0 && (i / 16) % 8 == 0);
        }
        let grid = swatch(64);
        s.dither = Dither::Bayer;
        let manual = convert_samples(&grid, &s).2;
        assert_eq!(manual[0].ch, '█');
        assert_eq!(manual[17].ch, ' ');
    }

    #[test]
    fn hatch_crosses_the_first_diagonals_as_ink_builds() {
        let s = Style::Hatch.settings(20);
        let render = |v| {
            let img = RgbaImage::from_pixel(20, 20, Rgba([v, v, v, 255]));
            convert_samples(&sample_grid(&img, &s, true), &s).2
        };
        let light = render(64);
        let mid = render(104);
        let dense = render(160);
        for y in 0..5 {
            assert_eq!(light[y * 20 + (5 - y) % 5].ch, '█');
            assert_eq!(mid[y * 20 + y].ch, '█');
            assert_eq!(dense[y * 20 + y].ch, '█');
        }
        assert_eq!(light[21].ch, ' ');
        assert_eq!(mid[1].ch, ' ');
    }

    #[test]
    fn amber_gives_a_fine_stroke_more_ink_than_an_equally_bright_field() {
        let s = Style::AmberCrt.settings(32);
        let img = RgbaImage::from_fn(32, 32, |x, _| {
            let v = match x {
                4 | 12..=20 => 180,
                24..=31 => 255,
                _ => 0,
            };
            Rgba([v, v, v, 255])
        });
        let cells = convert_samples(&sample_grid(&img, &s, true), &s).2;
        assert_eq!(cells[4].ch, '#');
        assert_eq!(cells[16].ch, '?');
        assert_eq!(cells[5].ch, ' ');
    }

    #[test]
    fn binary_prints_keep_thin_strokes_continuous() {
        // The dark and bright corners anchor auto levels. The centre line
        // would otherwise lose some of its cells to the print screen.
        let img = RgbaImage::from_fn(40, 40, |x, y| {
            let v = match (x,y) {
                (0, _) => 0,
                (39, _) => 255,
                (20, _) => 190,
                _ => 40,
            };
            Rgba([v, v, v, 255])
        });
        for style in [Style::Hatch, Style::Newsprint] {
            let settings = style.settings(40);
            let (cols, _, cells) = convert_samples(&sample_grid(&img, &settings, true), &settings);
            assert!(cells.chunks_exact(cols as usize).all(|row| row[20].ch == '█'));
        }
    }

    #[test]
    fn scan_joins_bright_dashes_and_leaves_shadows_blank() {
        let mut s = Style::Scan.settings(16);
        s.color_kind = super::super::ColorKind::Cream;
        let img = RgbaImage::from_fn(16, 16, |x, _| {
            let v = if x < 8 { 12 } else { 255 };
            Rgba([v, v, v, 255])
        });
        let cells = convert_samples(&sample_grid(&img, &s, true), &s).2;
        for (y, row) in cells.chunks_exact(16).enumerate() {
            let expected = if y % 2 == 0 { "        ████████" } else { "                " };
            assert_eq!(row.iter().map(|c| c.ch).collect::<String>(), expected);
            assert!(row.iter().filter(|c| c.ch != ' ').all(|c| c.color == [255; 3]));
        }
    }

    #[test]
    fn scan_retains_an_isolated_line_on_a_skipped_row() {
        let img = RgbaImage::from_fn(16, 16, |_, y| {
            let v = if y == 5 { 255 } else { 0 };
            Rgba([v, v, v, 255])
        });
        let s = Style::Scan.settings(16);
        let cells = convert_samples(&sample_grid(&img, &s, true), &s).2;
        assert_eq!(cells[2 * 16].ch, ' ');
        assert_ne!(cells[4 * 16].ch, ' ');
        assert_eq!(cells[5 * 16].ch, ' ');
    }

    #[test]
    fn leaves_a_swatch_alone_but_opens_space_around_a_silhouette() {
        let s = Style::Terminal.settings(48);
        let img = RgbaImage::from_pixel(192, 96, Rgba([42, 42, 42, 255]));
        let swatch = sample_grid(&img, &s, true);
        assert!(backdrop(&swatch).is_none());
        let mut art = img;
        for y in 20..76 {
            for x in 64..128 {
                art.put_pixel(x, y, Rgba([210, 210, 210, 255]));
            }
        }
        let grid = sample_grid(&art, &s, true);
        let direction = Direction::new(&grid, &s).unwrap();
        let mut tones = vec![([0.3; 3], 0.3); grid.rgb.len()];
        for (tone, rgb) in tones.iter_mut().zip(&grid.rgb) {
            if rgb[0] > 0.5 {
                tone.1 = 0.85;
            }
        }
        let edge = 6 * 48 + 15;
        assert!(direction.density(&grid, &tones, 0, 0.3) < 0.12);
        assert!(direction.density(&grid, &tones, edge, 0.3) > 0.2);
        assert!(direction.density(&grid, &tones, edge + 1, 0.85) > 0.85);
    }

    #[test]
    fn respects_manual_ramps_and_keeps_grid_dimensions() {
        let img = RgbaImage::from_fn(130, 72, |x, y| {
            let v = ((x * 2 + y * 3) % 256) as u8;
            Rgba([v, v, v, 255])
        });
        for style in Style::ALL {
            let mut s = style.settings(48);
            let grid = sample_grid(&img, &s, true);
            let (w, h, cells) = convert_samples(&grid, &s);
            assert_eq!((w, h), (grid.cols, grid.rows));
            assert_eq!(cells.len(), (w * h) as usize);
            s.custom_ramp = GlyphRamp::parse(" +#");
            assert!(Direction::new(&grid, &s).is_none());
            s.custom_ramp = None;
            s.dither = Dither::Bayer;
            assert!(Direction::new(&grid, &s).is_none());
        }
    }
}
