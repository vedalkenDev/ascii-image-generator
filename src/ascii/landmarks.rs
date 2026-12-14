//! Localize dark facial features inside an existing frontal-face detection.

pub(super) struct Landmarks {
    regions: Vec<Region>,
}

struct Region {
    u: f32,
    v: f32,
    scale_u: f32,
    scale_v: f32,
    strength: f32,
}

#[derive(Clone, Copy)]
struct Peak {
    x: usize,
    y: usize,
    contrast: f32,
}

// Coordinates in the crop are hundredths of the detected face width.
struct Crop {
    sum: Vec<i32>,
    noise: f32,
}

impl Crop {
    fn new(gray: &[u8], width: usize, height: usize, [cx, cy, size]: [f32; 3]) -> Option<Self> {
        if gray.len() != width.checked_mul(height)?
            || !(32.0..=width.min(height) as f32).contains(&size)
            || !(0.0..=1.0).contains(&cx)
            || !(0.0..=1.0).contains(&cy)
        {
            return None;
        }
        let sample = |i: usize, centre: f32, extent: usize| {
            let p = centre * extent as f32 + (i as f32 - 49.5) * size / 100.0;
            (p as usize).min(extent - 1)
        };
        let mut sum = vec![0; 101 * 101];
        let mut variation = 0;
        for y in 0..100 {
            let row = sample(y, cy, height) * width;
            let mut total = 0;
            let mut previous = 0;
            for x in 0..100 {
                let value = i32::from(gray[row + sample(x, cx, width)]);
                if x > 0 {
                    variation += (value - previous).abs();
                }
                previous = value;
                total += value;
                sum[(y + 1) * 101 + x + 1] = sum[y * 101 + x + 1] + total;
            }
        }
        Some(Self {
            sum,
            noise: variation as f32 / 9900.0,
        })
    }

    fn mean(&self, x: usize, y: usize, radius: usize) -> f32 {
        let strip =
            |row: usize| self.sum[row * 101 + x + radius + 1] - self.sum[row * 101 + x - radius];
        (strip(y + 2) - strip(y - 1)) as f32 / (3 * (2 * radius + 1)) as f32
    }

    // Require lighter skin above and below, and a horizontal end to the
    // shadow. A stripe across the crop has no horizontal contrast.
    fn peak(
        &self,
        xs: std::ops::RangeInclusive<usize>,
        ys: std::ops::RangeInclusive<usize>,
        r: usize,
    ) -> Peak {
        let mut best = Peak {
            x: 0,
            y: 0,
            contrast: f32::NEG_INFINITY,
        };
        for y in ys {
            for x in xs.clone() {
                let dark = self.mean(x, y, r);
                let vertical = self.mean(x, y - 5, r).min(self.mean(x, y + 5, r)) - dark;
                let side = r + 6;
                let lateral = (self.mean(x - side, y, 2) + self.mean(x + side, y, 2)) * 0.5 - dark;
                let contrast = vertical.min(lateral * 1.5);
                if contrast > best.contrast {
                    best = Peak { x, y, contrast };
                }
            }
        }
        best
    }
}

impl Landmarks {
    pub(super) fn detect(gray: &[u8], width: usize, height: usize, face: [f32; 3]) -> Option<Self> {
        let crop = Crop::new(gray, width, height, face)?;
        // Variation is measured per pixel, while peaks are averaged across
        // several rows and columns. Texture should not veto a strong pair.
        let threshold = 10.0_f32.max(crop.noise * 0.65);
        let mut pair = None;
        let mut best = 0.0;
        for y in 30..=48 {
            let left = crop.peak(22..=40, y..=y, 4);
            let right = crop.peak(59..=77, y - 4..=y + 4, 4);
            let span = right.x - left.x;
            let weaker = left.contrast.min(right.contrast);
            if !(25..=40).contains(&span)
                || weaker < threshold
                || weaker < 0.45 * left.contrast.max(right.contrast)
            {
                continue;
            }
            let score = weaker + 0.25 * (left.contrast + right.contrast)
                - 2.0 * left.y.abs_diff(right.y) as f32;
            if score > best {
                best = score;
                pair = Some((left, right));
            }
        }
        let (left, right) = pair?;
        let x = (left.x + right.x) / 2;
        let y = (left.y + right.y) / 2;
        let nose = crop.peak(x - 5..=x + 5, y + 13..=y + 26, 3);
        let mouth = crop.peak(x - 8..=x + 8, y + 24..=(y + 42).min(88), 7);
        if mouth.contrast < threshold || x.abs_diff(mouth.x) > 8 {
            return None;
        }

        let [cx, cy, size] = face;
        let mut regions = Vec::with_capacity(6);
        let mut add = |p: Peak, rx: f32, ry: f32, strength: f32| {
            regions.push(Region {
                u: cx + (p.x as f32 - 49.5) * size / (100.0 * width as f32),
                v: cy + (p.y as f32 - 49.5) * size / (100.0 * height as f32),
                scale_u: 100.0 * width as f32 / (size * rx),
                scale_v: 100.0 * height as f32 / (size * ry),
                strength,
            });
        };
        for eye in [left, right] {
            add(eye, 14.0, 8.0, 1.0);
            let brow = crop.peak(eye.x - 4..=eye.x + 4, eye.y - 14..=eye.y - 6, 6);
            if brow.contrast >= threshold {
                add(brow, 15.0, 6.0, 0.7);
            }
        }
        // Front lighting can erase the shadow under the nose.
        if nose.contrast >= threshold * 0.6 && nose.y + 6 <= mouth.y {
            add(nose, 10.0, 9.0, 0.6);
        }
        add(mouth, 19.0, 8.0, 0.9);
        Some(Self { regions })
    }

    pub(super) fn weight(&self, u: f32, v: f32) -> f32 {
        let mut weight = 0.0_f32;
        for region in &self.regions {
            let dx = (u - region.u) * region.scale_u;
            let dy = (v - region.v) * region.scale_v;
            let falloff = (1.0 - dx * dx - dy * dy).max(0.0);
            weight = weight.max(region.strength * falloff * falloff);
        }
        weight
    }
}

#[cfg(test)]
mod tests {
    use super::Landmarks;

    const FACE: [f32; 3] = [0.5, 0.5, 100.0];

    fn portrait(eye_y: usize, mouth_x: usize) -> Vec<u8> {
        let mut gray = vec![180; 160 * 100];
        let mut mark = |x: usize, y: usize, radius: usize, tone: u8| {
            for row in y - 1..=y + 1 {
                gray[row * 160 + x - radius..=row * 160 + x + radius].fill(tone);
            }
        };
        for x in [63, 97] {
            mark(x, eye_y, 4, 35);
            mark(x, eye_y - 10, 6, 90);
        }
        mark(80, 58, 3, 115);
        mark(mouth_x, 73, 7, 50);
        gray
    }

    #[test]
    fn follows_displaced_features_in_a_wide_image() {
        let first = Landmarks::detect(&portrait(34, 73), 160, 100, FACE).unwrap();
        let second = Landmarks::detect(&portrait(45, 87), 160, 100, FACE).unwrap();
        let at = |map: &Landmarks, x: f32, y: f32| map.weight((x + 0.5) / 160.0, (y + 0.5) / 100.0);
        for x in [63.0, 97.0] {
            assert!(at(&first, x, 34.0) > 0.9);
            assert!(at(&first, x, 24.0) > 0.6);
            assert!(at(&second, x, 45.0) > 0.9);
            assert!(at(&first, x, 45.0) < 0.1);
        }
        assert!(at(&first, 80.0, 58.0) > 0.5);
        assert!(at(&first, 73.0, 73.0) > 0.8);
        assert!(at(&second, 73.0, 73.0) < 0.3);
        assert!(at(&second, 87.0, 73.0) > 0.8);
        assert_eq!(at(&second, 50.0, 60.0), 0.0);
        for pixel in 0..16000 {
            assert!((0.0..=1.0).contains(&at(&second, (pixel % 160) as f32, (pixel / 160) as f32)));
        }
    }

    #[test]
    fn rejects_unrelated_contrast_and_incomplete_faces() {
        let mut gray = vec![120; 160 * 100];
        assert!(Landmarks::detect(&gray, 160, 100, FACE).is_none());
        for (i, value) in gray.iter_mut().enumerate() {
            *value = if i / 160 % 10 < 3 { 20 } else { 230 };
        }
        assert!(Landmarks::detect(&gray, 160, 100, FACE).is_none());
        let mut seed = 1_u32;
        for value in &mut gray {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *value = (seed >> 24) as u8;
        }
        assert!(Landmarks::detect(&gray, 160, 100, FACE).is_none());
        let mut eyes_only = portrait(38, 80);
        eyes_only[50 * 160..].fill(180);
        assert!(Landmarks::detect(&eyes_only, 160, 100, FACE).is_none());
    }
}
