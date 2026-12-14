//! Per-picture data, shared by detail levels and never written to a recipe.
use super::{
    landmarks::Landmarks,
    luma, person,
    subject::{self, Exposure, Subject},
    RgbaImage, Settings, Tone,
};

pub(super) struct Map {
    exposure: Exposure,
    pub(super) silhouette: bool,
    landmarks: Option<Landmarks>,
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
            if s.mark == super::Mark::Chars
                && s.charset == super::Charset::Alphanumeric
                && s.custom_ramp.is_none()
                && s.dither == super::Dither::Default
            {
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
        let gray: Vec<u8> = img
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
            // Small detections on arches and shorelines can dim the whole scene.
            // Only accept a small mask when the face detector agrees.
            let confident = mask.iter().filter(|&&v| v >= 204).count();
            let minimum = if matches!(exposure.subject, Subject::Face(..)) {
                mask.len() / 50
            } else {
                mask.len() / 5
            };
            (confident >= minimum).then_some(mask)
        } else {
            None
        };
        let landmarks = match exposure.subject {
            Subject::Face(_, face) => Landmarks::detect(&gray, width, height, face),
            _ => None,
        };
        // A small dark subject against open sky needs the ink, not the sky.
        // Decide once on source pixels so zooming and changing detail cannot flip it.
        let silhouette = opaque
            && people.is_none()
            && !matches!(exposure.subject, Subject::Structure | Subject::Face(..))
            && width.min(height) >= 32
            && {
                let dark = gray.iter().filter(|&&v| v < 64).count();
                let bright = gray.iter().filter(|&&v| v >= 140).count();
                dark * 100 >= gray.len() && dark * 8 <= gray.len() && bright * 5 >= gray.len() * 3
            };
        Self {
            silhouette,
            landmarks,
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

    pub(super) fn weight(&self, u: f32, v: f32) -> Option<f32> {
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

    // Measure the unadjusted neighbourhood. Exposure recovery can otherwise
    // turn a few levels of sensor noise into a field of visible marks.
    pub(super) fn quiet_background(&self, raw: &[[f32; 3]], values: &mut [Tone], cols: usize) {
        let rows = raw.len() / cols;
        for (i, (_, tone)) in values.iter_mut().enumerate() {
            let peak = raw[i].into_iter().fold(0.0, f32::max);
            let x = i % cols;
            let y = i / cols;
            let u = (x as f32 + 0.5) / cols as f32;
            let v = (y as f32 + 0.5) / rows as f32;
            let weight = self.weight(u, v).unwrap_or(0.0);
            if weight > 0.5 {
                continue;
            }
            // Fade the low-confidence fringe outside a portrait without cutting a hard outline.
            if self.people.is_some() {
                *tone *= 0.5 + weight;
            }
            if peak >= 0.12 || *tone > 0.48 {
                continue;
            }
            let mut contrast = 0.0_f32;
            for row in y.saturating_sub(1)..=(y + 1).min(rows - 1) {
                for col in x.saturating_sub(1)..=(x + 1).min(cols - 1) {
                    let other = raw[row * cols + col];
                    for k in 0..3 {
                        contrast = contrast.max((raw[i][k] - other[k]).abs());
                    }
                }
            }
            let quiet = ((0.035 - contrast) / 0.025).clamp(0.0, 1.0);
            *tone *= 1.0 - quiet * ((0.12 - peak) / 0.08).min(1.0);
        }
    }

    pub(super) fn distribute(&self, values: &mut [Tone], cols: u32, rows: u32, invert: bool) {
        // Use the same unmodified neighbours for both sides of each feature.
        if let Some(features) = &self.landmarks {
            let original = values.to_vec();
            for (i, (rgb, tone)) in values.iter_mut().enumerate() {
                let u = ((i as u32 % cols) as f32 + 0.5) / cols as f32;
                let v = ((i as u32 / cols) as f32 + 0.5) / rows as f32;
                let w = features.weight(u, v);
                if w == 0.0 {
                    continue;
                }
                let mean = super::neighbours(&original, i, cols as usize)
                    .iter()
                    .sum::<f32>()
                    * 0.25;
                let delta = (*tone - mean).clamp(-0.16, 0.16) * w * 0.65;
                *rgb = rgb.map(|c| (c + if invert { -delta } else { delta }).clamp(0.0, 1.0));
            }
        }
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ascii::{automatic_style, convert_samples, SampleCache};
    use image::Rgba;

    #[test]
    fn dark_silhouette_prints_on_empty_paper_at_two_detail_levels() {
        let image = RgbaImage::from_fn(128, 128, |x, y| {
            let v = if (48..80).contains(&x) && (48..80).contains(&y) {
                20
            } else {
                200
            };
            Rgba([v, v, v, 255])
        });
        for cols in [32, 64] {
            let mut s = automatic_style(cols).1;
            let grid = super::super::sample_grid(&image, &s, true);
            let (w, h, cells) = convert_samples(&grid, &s);
            let centre = ((h / 2) * w + w / 2) as usize;
            assert_eq!(cells[0].ch, ' ');
            assert!(cells[centre].color[0] > 220 && cells[centre].ch != ' ');
            s.invert = true;
            let reversed = convert_samples(&grid, &s).2;
            assert!(reversed[0].color[0] > reversed[centre].color[0]);
        }
    }

    #[test]
    fn fixed_ink_density_ignores_a_previous_subject_mask() {
        let img = RgbaImage::from_fn(128, 64, |x, y| {
            let value = if x < 64 || y < 16 || y > 48 { 48 } else { 108 };
            Rgba([value, value, value, 255])
        });
        let fixed = crate::style::Style::Terminal.settings(32);
        let mut subject = Map::new(&img);
        subject.people = Some(vec![255; 256 * 144]);
        let mut warmed = super::super::sample_grid(&img, &fixed, true);
        let clean = convert_samples(&warmed, &fixed).2;
        warmed.map = Some(subject.into());
        let reused = convert_samples(&warmed, &fixed).2;
        assert!(clean
            .iter()
            .zip(&reused)
            .all(|(a, b)| a.ch == b.ch && a.color == b.color));
    }

    #[test]
    fn quiet_shadows_preserve_the_border_of_a_bright_stroke() {
        let map = Map::new(&RgbaImage::from_pixel(7, 1, Rgba([8, 8, 8, 255])));
        let mut raw = [[0.03; 3]; 7];
        raw[3] = [0.8; 3];
        let mut values = [([0.3; 3], 0.3); 7];
        map.quiet_background(&raw, &mut values, 7);
        assert_eq!(values.map(|v| v.1), [0., 0., 0.3, 0.3, 0.3, 0., 0.]);
    }

    #[test]
    fn portrait_background_fades_without_dimming_the_subject() {
        let mut map = Map::new(&RgbaImage::from_pixel(4, 4, Rgba([128, 128, 128, 255])));
        map.people = Some(
            (0..256 * 144)
                .map(|i| if i % 256 < 128 { 255 } else { 0 })
                .collect(),
        );
        let mut values = [([0.5; 3], 0.5); 4];
        map.quiet_background(&[[0.5; 3]; 4], &mut values, 2);
        assert_eq!(values[0].1, 0.5);
        assert!(values[1].1 < values[0].1);
    }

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
