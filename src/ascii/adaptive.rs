//! Per-picture data, shared by detail levels and never written to a recipe.
use super::{
    landmarks::Landmarks,
    luma, person,
    subject::{self, Exposure, Subject},
    RgbaImage, Settings, Tone,
};

#[derive(Clone, Copy)]
pub(super) enum Scene {
    Silhouette,
    OpenSky { sky: f32, span: f32, lift: f32 },
    Landscape { black: f32, span: f32 },
}

impl Scene {
    // Meter the same source locations at every detail level. The upper strip
    // has to be both bright and quiet before it can become bare paper.
    fn measure(gray: &[u8], width: usize, height: usize) -> Option<Self> {
        let mut all = [0usize; 256];
        let mut sky = [0usize; 256];
        let mut n = 0;
        let mut top = 0;
        for y in (0..height).step_by(height.div_ceil(128)) {
            for x in (0..width).step_by(width.div_ceil(128)) {
                let value = gray[y * width + x] as usize;
                all[value] += 1;
                n += 1;
                if y < height / 8 {
                    sky[value] += 1;
                    top += 1;
                }
            }
        }
        let percentile = |bins: &[usize; 256], rank: usize| {
            let mut count = 0;
            bins.iter()
                .position(|v| {
                    count += v;
                    count > rank
                })
                .unwrap_or(255) as f32
                / 255.
        };
        let low = percentile(&all, n / 50);
        let high = percentile(&all, n * 49 / 50);
        if high - low < 0.15 {
            return None;
        }
        let sky_low = percentile(&sky, top / 10);
        let median = percentile(&all, n / 2);
        let black = low.min(0.42);
        if sky_low > 0.65
            && sky_low - median > 0.07
            && percentile(&sky, top * 9 / 10) - sky_low < 0.16
        {
            let span = (sky_low - black).max(0.26);
            // Dark forests need less ink than pale dunes under the same sky.
            let mid = (sky_low - median) / span;
            let lift = (2.4 * (0.5 - mid)).clamp(-0.72, 0.60);
            Some(Self::OpenSky {
                sky: sky_low,
                span,
                lift,
            })
        } else {
            Some(Self::Landscape {
                black,
                span: high.max(0.82) - black,
            })
        }
    }

    pub(super) fn density(self, rgb: [f32; 3]) -> f32 {
        let y = luma(rgb);
        match self {
            Self::Silhouette => (1.0 - y / 0.55).clamp(0.0, 1.0),
            Self::OpenSky { sky, span, lift } => {
                let t = ((sky - y) / span).clamp(0., 1.);
                t + lift * t * (1. - t)
            }
            Self::Landscape { black, span } => {
                // Open shadows without washing out cloud or rock highlights.
                let t = ((y - black) / span).clamp(0., 1.);
                t + 0.85 * t * (1. - t).powi(3)
            }
        }
    }
}

// Isolated stripes can contain just as much black as a small silhouette.
// Check for an interior about one percent of the picture away from the edge.
fn solid_silhouette(gray: &[u8], width: usize, height: usize) -> bool {
    let dark = gray.iter().filter(|&&v| v < 64).count();
    if dark * 100 < gray.len() || dark * 8 > gray.len() {
        return false;
    }
    let dx = (width / 96).max(1);
    let dy = (height / 96).max(1) * width;
    let mut core = 0;
    for i in dy..gray.len() - dy {
        if gray[i] < 64 && (dx..width - dx).contains(&(i % width))
            && gray[i - dx] < 64 && gray[i + dx] < 64
            && gray[i - dy] < 64 && gray[i + dy] < 64
        {
            core += 1;
            if core * 4 >= dark {
                return true;
            }
        }
    }
    false
}

pub(super) struct Map {
    pub(super) scene: Option<Scene>,
    exposure: Exposure,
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
        let mut bright = 0usize;
        let gray: Vec<u8> = img
            .pixels()
            .map(|p| {
                opaque &= p[3] == 255;
                let v = ((p[0] as u32 * 54 + p[1] as u32 * 183 + p[2] as u32 * 19) * p[3] as u32
                    / (256 * 255)) as u8;
                low = low.min(v);
                high = high.max(v);
                bright += usize::from(v >= 140);
                v
            })
            .collect();
        // On low-key landscapes the portrait model can mask the entire horizon.
        // Require a face or a distinct foreground before dimming scarce highlights.
        let subject = matches!(exposure.subject, Subject::Face(..) | Subject::Foreground(..));
        let people = if (subject || bright * 10 >= gray.len())
            && opaque && width.min(height) >= 64 && high.saturating_sub(low) >= 32
        {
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
            && bright * 5 >= gray.len() * 3
            && solid_silhouette(&gray, width, height);
        let scene = if silhouette {
            Some(Scene::Silhouette)
        } else if opaque
            && width.min(height) >= 32
            && people.is_none()
            && matches!(exposure.subject, Subject::Scene | Subject::Structure)
        {
            Scene::measure(&gray, width, height)
        } else {
            None
        };
        Self {
            scene,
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

    // Geometry and local contrast belong to the sampling grid. Neither
    // changes when a slider changes the light or the ink.
    pub(super) fn weights(&self, raw: &[[f32; 3]], cols: usize) -> Weights {
        let rows = raw.len() / cols;
        let mut cells = Vec::with_capacity(raw.len());
        for (i, rgb) in raw.iter().enumerate() {
            let x = i % cols;
            let y = i / cols;
            let u = (x as f32 + 0.5) / cols as f32;
            let v = (y as f32 + 0.5) / rows as f32;
            let subject = self.weight(u, v).unwrap_or(-1.);
            let feature = self.landmarks.as_ref().map_or(0., |f| f.weight(u, v));
            let peak = rgb.iter().copied().fold(0.0, f32::max);
            let mut fade = 1.;
            // A confident portrait mask lets us clear a wider range of flat
            // midtones. Without it, restrict cleanup to deep shadows.
            let limit = if self.people.is_some() { 0.55 } else { 0.24 };
            if subject < 0.5 && peak < limit {
                let mut contrast = 0.0_f32;
                for row in y.saturating_sub(1)..=(y + 1).min(rows - 1) {
                    for col in x.saturating_sub(1)..=(x + 1).min(cols - 1) {
                        let other = raw[row * cols + col];
                        for k in 0..3 {
                            contrast = contrast.max((rgb[k] - other[k]).abs());
                        }
                    }
                }
                // Fade flat, dark surroundings, retaining the one-cell border
                // around a bright stroke and the soft fringe of the subject.
                let quiet = ((0.045 - contrast) / 0.035).clamp(0., 1.);
                let dark = ((limit - peak) / (limit - 0.08)).clamp(0., 1.);
                fade -= quiet * dark * (1. - 2. * subject.max(0.));
            }
            cells.push(CellWeight { subject, feature, fade });
        }
        Weights { cells, portrait: self.people.is_some(), features: self.landmarks.is_some() }
    }
}

struct CellWeight {
    subject: f32,
    feature: f32,
    fade: f32,
}

pub(super) struct Weights {
    cells: Vec<CellWeight>,
    portrait: bool,
    features: bool,
}

impl Weights {
    pub(super) fn quiet_background(&self, values: &mut [Tone]) {
        for (w, (_, tone)) in self.cells.iter().zip(values) {
            if self.portrait && w.subject < 0.5 {
                // Leave bright accents visible. Suppress the middle values
                // that otherwise print a second picture behind the subject.
                let highlight = ((*tone - 0.5) * 2.).clamp(0., 1.);
                let background = 0.2 + 0.3 * highlight;
                *tone *= background + (1. - background) * (2. * w.subject);
            }
            if *tone <= 0.48 {
                *tone *= w.fade;
            }
        }
    }

    pub(super) fn distribute(&self, values: &mut [Tone], cols: u32, invert: bool) {
        // Read only tone here and write RGB. Neighbouring tones stay intact.
        if self.features {
            for i in 0..values.len() {
                let w = self.cells[i].feature;
                if w == 0.0 {
                    continue;
                }
                let mean = super::neighbours(values, i, cols as usize)
                    .iter()
                    .sum::<f32>()
                    * 0.25;
                let delta = (values[i].1 - mean).clamp(-0.16, 0.16) * w * 0.65;
                values[i].0 = values[i].0.map(|c| (c + if invert { -delta } else { delta }).clamp(0.0, 1.0));
            }
        }
        // Keep the grid aligned with the original. Shift ink coverage, not cell positions.
        for (cell, (rgb, tone)) in self.cells.iter().zip(values) {
            let weight = cell.subject;
            if weight < 0. { continue; }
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
    fn layered_ridges_leave_the_sky_empty_at_every_detail() {
        let img = RgbaImage::from_fn(320, 200, |x, y| {
            let value = match y + x / 20 {
                0..=65 => 230 + (x % 4) as u8,
                66..=110 => 165,
                111..=155 => 105,
                _ => 50,
            };
            Rgba([value, value, value, 255])
        });
        for cols in [60, 112, 320] {
            let mut s = automatic_style(cols).1;
            let grid = super::super::sample_grid(&img, &s, true);
            let (w, h, cells) = convert_samples(&grid, &s);
            let row = |pct: u32| ((h * pct / 100) * w + w / 2) as usize;
            assert!(cells[..row(15)].iter().all(|cell| cell.ch == ' '));
            assert!(cells[row(40)].color[0] < cells[row(62)].color[0]);
            assert_ne!(cells[row(62)].ch, cells[row(90)].ch);
            s.invert = true;
            let reversed = convert_samples(&grid, &s).2;
            assert!(reversed[row(15)].color[0] > reversed[row(90)].color[0]);
            s.invert = false;
            s.auto_levels = false;
            assert_ne!(convert_samples(&grid, &s).2[row(15)].ch, ' ');
        }
    }

    #[test]
    fn dark_midtones_open_without_turning_black_into_fog() {
        let img = RgbaImage::from_fn(128, 128, |x, _| {
            let v = if x < 40 { 0 } else { x as u8 };
            Rgba([v, v, v, 255])
        });
        let mut s = automatic_style(128).1;
        let grid = super::super::sample_grid(&img, &s, true);
        let auto = convert_samples(&grid, &s).2;
        s.auto_levels = false;
        let fixed = convert_samples(&grid, &s).2;
        assert_eq!(auto[0].ch, ' ');
        assert!(auto[70].color[0] > fixed[70].color[0]);
    }

    #[test]
    fn scattered_dark_stripes_keep_the_midtone_ground() {
        let img = RgbaImage::from_fn(128, 128, |x, y| {
            let v = match (x * 7 + y * 3) % 32 {
                0 => 32,
                1..=4 => 85,
                5..=9 => 128,
                _ => 172,
            };
            Rgba([v, v, v, 255])
        });
        let grid = super::super::sample_grid(&img, &automatic_style(128).1, true);
        let cells = convert_samples(&grid, &automatic_style(128).1).2;
        assert!(cells.iter().filter(|c| c.ch != ' ').count() > cells.len() / 2);
    }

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
        map.weights(&raw, 7).quiet_background(&mut values);
        assert_eq!(values.map(|v| v.1), [0., 0., 0.3, 0.3, 0.3, 0., 0.]);
    }

    #[test]
    fn soft_shadow_noise_fades_while_a_thin_edge_keeps_its_ink() {
        let map = Map::new(&RgbaImage::from_pixel(7, 1, Rgba([40, 40, 40, 255])));
        let mut raw = [[0.16; 3]; 7];
        raw[0] = [0.165; 3];
        raw[3] = [0.3; 3];
        let weights = map.weights(&raw, 7);
        for level in [0.18, 0.35] {
            let mut values = [([level; 3], level); 7];
            weights.quiet_background(&mut values);
            assert!(values[0].1 < level * 0.6);
            assert_eq!(values[2..=4].iter().map(|v| v.1).collect::<Vec<_>>(), [level; 3]);
        }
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
        map.weights(&[[0.5; 3]; 4], 2).quiet_background(&mut values);
        assert_eq!(values[0].1, 0.5);
        assert!(values[1].1 < values[0].1);
        let mut flat = [([0.32; 3], 0.32); 4];
        map.weights(&[[0.32; 3]; 4], 2).quiet_background(&mut flat);
        assert_eq!(flat[0].1, 0.32);
        assert!(flat[1].1 < 0.1);
        let mut detail = [([0.32; 3], 0.32); 4];
        let mut edge = [[0.32; 3]; 4];
        edge[3] = [0.8; 3];
        map.weights(&edge, 2).quiet_background(&mut detail);
        assert!(detail[1].1 > flat[1].1);
        assert!(detail[1].1 < 0.08);
        let mut highlights = [([1.; 3], 1.); 4];
        map.weights(&[[1.; 3]; 4], 2).quiet_background(&mut highlights);
        assert_eq!(highlights[1].1, 0.5);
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
        map.weights(&[[0.4; 3]; 4], 2).distribute(&mut values, 2, false);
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
