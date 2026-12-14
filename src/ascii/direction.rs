//! Control mark density on the existing grid so text and image exports agree.
use super::{luma, neighbours, Dither, Look, Samples, Settings, Tone};

pub(super) struct Direction<'a> {
    subject: Option<&'a super::adaptive::Map>,
    medium: Look,
    paper: Option<[f32; 3]>,
}

impl<'a> Direction<'a> {
    pub(super) fn new(grid: &'a Samples, s: &Settings) -> Option<Self> {
        if !grid.web
            || !s.auto_levels
            || s.custom_ramp.is_some()
            || s.dither != Dither::Default
            || s.invert
            || s.focus.strength > 0.0
            || s.grain != 0.0
            || grid.cols < 4
            || grid.rows < 4
        {
            return None;
        }
        Some(Self {
            subject: grid.map.as_deref().filter(|_| s.adaptive),
            medium: s.look,
            paper: backdrop(grid),
        })
    }

    pub(super) fn density(&self, grid: &Samples, values: &[Tone], i: usize, step: f32) -> f32 {
        if step <= 0.0 || step >= 1.0 {
            return step;
        }
        let cols = grid.cols as usize;
        let [left, right, up, down] = neighbours(values, i, cols);
        let centre = values[i].1;
        let horizontal = centre - (left + right) * 0.5;
        let vertical = centre - (up + down) * 0.5;
        let feature = (horizontal + vertical) * 0.5;
        let span = left.max(right).max(up).max(down).max(centre)
            - left.min(right).min(up).min(down).min(centre);
        // Emphasise narrow light and dark forms. The broad side of a
        // silhouette needs less ink variation than a fine stroke.
        let accent = feature.clamp(-0.12, 0.12);
        let change = match self.medium {
            Look::Blocks => 0.32 * accent,
            Look::Visor => 0.19 * accent * (1.0 - (2.0 * step - 1.0).abs()),
            Look::Ansi => 0.26 * accent,
            Look::Crt => 0.24 * accent + 0.035 * step * (1.0 - step),
            Look::Dither => 0.55 * accent,
            Look::Hatch => 0.34 * (horizontal - vertical * 0.25).clamp(-0.15, 0.15),
            // The intervening rows are blank, so carry fine horizontal
            // strokes into the nearest visible scanline.
            Look::Scan => 0.25 * horizontal.clamp(-0.15, 0.15) - 0.24 * vertical,
            Look::Stipple => 0.38 * accent - 0.04 * (0.5 - step).max(0.0),
        };
        let mut density = (step + change).clamp(0.0, 1.0);
        if span < 0.09 {
            if let Some(paper) = self.paper {
                let distance = distance(grid.rgb[i], paper);
                if distance < 0.07 {
                    let quiet = (1.0 - distance / 0.07) * (1.0 - span / 0.09);
                    let u = ((i % cols) as f32 + 0.5) / grid.cols as f32;
                    let v = ((i / cols) as f32 + 0.5) / grid.rows as f32;
                    let protected = self
                        .subject
                        .and_then(|m| m.weight(u, v))
                        .unwrap_or(0.0)
                        .min(1.0);
                    // Keep a bright paper field bright. Deep neutral fields
                    // can fall all the way to a space between strokes.
                    let reserve = (1.0 - luma(paper) * 2.0).clamp(0.0, 1.0);
                    density *= 1.0 - quiet * (1.0 - protected) * reserve;
                }
            }
        }
        density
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
