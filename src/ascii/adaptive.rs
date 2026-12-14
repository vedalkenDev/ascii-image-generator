//! Per-picture data, shared by detail levels and never written to a recipe.
use super::{
    luma, person, shape,
    subject::{self, Exposure, Subject},
    RgbaImage, Settings, Tone,
};

pub(super) struct Map {
    exposure: Exposure,
    width: usize,
    height: usize,
    gray: Vec<u8>,
    people: Option<Vec<u8>>,
}

pub(super) fn resolve(mut s: Settings, profile: &Exposure) -> Settings {
    let lift = profile.lift;
    let (lift, edge) = match profile.subject {
        Subject::Face(shadows, _) => (lift.max(0.35 * lift + 0.65 * shadows), 0.15),
        Subject::Foreground(shadows, _) => ((lift + shadows) * 0.5, 0.1),
        Subject::Structure => {
            if s.custom_ramp.is_none() && s.dither == super::Dither::Default {
                s.directional = true;
            }
            (lift, 0.25)
        }
        Subject::Scene => (lift, 0.0),
    };
    if s.auto_levels {
        s.tone_gamma = (s.tone_gamma * ((20.0 + (12.0 * lift).round()) / 20.0)).min(2.5);
        s.tone_brightness += (8.0 * lift).round() / 100.0;
    }
    if s.edge == 0.0 {
        s.edge = edge;
    }
    s
}

impl Map {
    pub(super) fn new(img: &RgbaImage) -> Self {
        let exposure = subject::analyse(img);
        let (width, height) = (img.width() as usize, img.height() as usize);
        let mut opaque = true;
        let mut low = 255;
        let mut high = 0;
        let gray = img
            .pixels()
            .map(|p| {
                opaque &= p[3] == 255;
                let v = ((p[0] as u32 * 54 + p[1] as u32 * 183 + p[2] as u32 * 19) * p[3] as u32
                    / (256 * 255)) as u8;
                low = low.min(v);
                high = high.max(v);
                v
            })
            .collect();
        // Tiny icons and transparent art already have an explicit silhouette.
        let people = if opaque && width.min(height) >= 64 && high.saturating_sub(low) >= 32 {
            let mask = person::segment(img);
            // A weak response on a landscape shouldn't dim the entire picture.
            let confident = mask.iter().filter(|&&v| v >= 204).count();
            (confident >= mask.len() / 50).then_some(mask)
        } else {
            None
        };
        Self {
            exposure,
            width,
            height,
            gray,
            people,
        }
    }

    pub(super) fn settings(&self, s: Settings) -> Settings {
        resolve(s, &self.exposure)
    }

    fn weight(&self, u: f32, v: f32) -> Option<f32> {
        let face = if let Subject::Face(_, [cx, cy, size]) = self.exposure.subject {
            let x = (u - cx) * self.width as f32 / size;
            let y = (v - cy) * self.height as f32 / size;
            // Smooth oval, with extra ink reserved for fine facial features.
            (1.6 - 4.0 * (x * x + 0.75 * y * y)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let weight = if let Some(mask) = &self.people {
            let x = (u * 256.0 - 0.5).clamp(0., 255.);
            let y = (v * 144.0 - 0.5).clamp(0., 143.);
            let row = |r: usize| {
                let a = mask[r * 256 + x as usize] as f32;
                let b = mask[r * 256 + x.ceil() as usize] as f32;
                a + (b - a) * x.fract()
            };
            let a = row(y as usize);
            (a + (row(y.ceil() as usize) - a) * y.fract()) / 255.0
        } else {
            match self.exposure.subject {
                Subject::Foreground(_, bg) => {
                    let t = self.gray[(v * self.height as f32) as usize * self.width
                        + (u * self.width as f32) as usize] as f32
                        / 255.0;
                    ((t - bg).abs() - 0.08).clamp(0., 0.22) / 0.22
                }
                Subject::Face(..) => 0.48,
                _ => return None,
            }
        };
        Some(weight.max(face) + face * 0.35)
    }

    pub(super) fn distribute(&self, values: &mut [Tone], cols: u32, rows: u32, invert: bool) {
        // Keep the grid aligned with the original. Shift ink coverage, not cell positions.
        for (i, (rgb, tone)) in values.iter_mut().enumerate() {
            let u = ((i as u32 % cols) as f32 + 0.5) / cols as f32;
            let v = ((i as u32 / cols) as f32 + 0.5) / rows as f32;
            let Some(weight) = self.weight(u, v) else {
                continue;
            };
            let y = luma(*rgb);
            let gain = 1.0 + (weight - 0.62) * 0.48 * (1.0 - y);
            *rgb = rgb.map(|c| (c * gain).min(1.0));
            let shift = (weight - 0.62) * 0.68 * *tone * (1.0 - *tone);
            *tone = (if invert { 1.0 - luma(*rgb) } else { luma(*rgb) } + shift).clamp(0., 1.);
        }
    }

    pub(super) fn glyph(
        &self,
        x: u32,
        y: u32,
        cols: u32,
        rows: u32,
        tonal: char,
        invert: bool,
    ) -> char {
        // Subpixel cells have no internal contour to match.
        if !tonal.is_ascii_graphic()
            || self.width < cols as usize * 2
            || self.height < rows as usize * 2
        {
            return tonal;
        }
        let coord = |i: u32, n: u32, side: usize| {
            std::array::from_fn::<_, 4, _>(|j| {
                ((8 * i as u64 + 2 * j as u64 + 1) * side as u64 / (8 * n as u64)) as usize
            })
        };
        let xs = coord(x, cols, self.width);
        let ys = coord(y, rows, self.height);
        let patch = std::array::from_fn(|i| {
            let b = self.gray[ys[i / 4] * self.width + xs[i % 4]];
            if invert {
                255 - b
            } else {
                b
            }
        });
        shape::matched(&patch, tonal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ascii::{automatic_style, convert_samples, SampleCache};
    use image::Rgba;

    #[test]
    fn moves_ink_toward_the_person_without_moving_cells() {
        let image = RgbaImage::from_pixel(4, 4, Rgba([100, 100, 100, 255]));
        let mut map = Map::new(&image);
        let mask: Vec<_> = (0..256 * 144)
            .map(|i| if i % 256 < 128 { 255 } else { 0 })
            .collect();
        map.people = Some(mask);
        let mut values = [([0.4; 3], 0.4); 4];
        map.distribute(&mut values, 2, 2, false);
        assert!(values[0].1 > 0.4 && values[1].1 < 0.4);
        assert_eq!(values[0], values[2]);
        assert_eq!(values[1], values[3]);
    }

    #[test]
    fn a_new_source_gets_a_new_map_and_a_fixed_look_ignores_it() {
        let mut cache = SampleCache::default();
        let (_, mut s) = automatic_style(24);
        let img = RgbaImage::from_fn(48, 48, |x, _| Rgba([if x < 24 { 40 } else { 160 }; 4]));
        let first = cache.get(1, &img, &s, true).map.clone().unwrap();
        s.cols = 32;
        let grid = cache.get(1, &img, &s, true);
        assert!(std::sync::Arc::ptr_eq(&first, grid.map.as_ref().unwrap()));
        let _ = convert_samples(grid, &s);
        s.adaptive = false;
        let reused = convert_samples(grid, &s).2;
        let fixed = convert_samples(&super::super::sample_grid(&img, &s, true), &s).2;
        assert!(reused
            .iter()
            .zip(&fixed)
            .all(|(a, b)| a.color == b.color && a.ch == b.ch));
        s.adaptive = true;
        let next = cache.get(2, &img, &s, true);
        assert!(!std::sync::Arc::ptr_eq(&first, next.map.as_ref().unwrap()));
    }
}
