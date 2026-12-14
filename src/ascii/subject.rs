//! Per-source metering. Only user adjustments and adaptive intent travel with a look.
use super::{face, luma, RgbaImage};

#[derive(Clone, Copy)]
pub(super) enum Subject {
    Face(f32, [f32; 3]),
    Foreground(f32, f32),
    Structure,
    Scene,
}

pub(super) struct Exposure {
    pub lift: f32,
    pub subject: Subject,
}

const SIDE: usize = 128;
fn shadow(tone: f32) -> f32 {
    ((0.75 - tone) * 2.0).clamp(0.0, 1.0)
}

pub(super) fn analyse(img: &RgbaImage) -> Exposure {
    let w = (img.width() as usize).min(SIDE);
    let h = (img.height() as usize).min(SIDE);
    let centre = |i: usize, size: u32, count: usize| {
        ((2 * i + 1) as u64 * size as u64 / (2 * count) as u64) as u32
    };
    let mut tones = vec![-1.0; w * h];
    let (mut shadows, mut visible) = (0.0, 0usize);
    let (mut detail, mut edges) = (0.0f32, 0usize);
    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(centre(x, img.width(), w), centre(y, img.height(), h));
            if p[3] == 0 {
                continue;
            }
            let t = luma([p[0], p[1], p[2]].map(|v| v as f32 / 255.0));
            let i = y * w + x;
            shadows += shadow(t);
            visible += 1;
            for other in [
                if x > 0 { tones[i - 1] } else { -1.0 },
                if y > 0 { tones[i - w] } else { -1.0 },
            ] {
                if other >= 0.0 {
                    detail += (t - other).abs();
                    edges += 1;
                }
            }
            tones[i] = t;
        }
    }
    let lift = shadows / visible.max(1) as f32 * (1.0 - (detail / edges.max(1) as f32).min(0.5));
    // Avoid inferring subjects from tiny icons, blank fields and transparent cutouts.
    if w.min(h) < 32 || visible != w * h || detail < 1.0 {
        return Exposure {
            lift,
            subject: Subject::Scene,
        };
    }
    // Repeated windows and arches can fool the cascade. Prefer the measured line pattern.
    let subject = classify(&tones, w, h);
    if matches!(subject, Subject::Structure) {
        return Exposure { lift, subject };
    }
    if let Some((cx, cy, size)) = face::detect(img) {
        // Meter the inner oval, excluding the background at the corners of the detection.
        let diameter = size * img.width().min(img.height()) as f32;
        let mut sum = 0.0;
        let mut count = 0;
        for (i, t) in tones.iter().enumerate() {
            let dx = ((i % w) as f32 + 0.5) / w as f32 - cx;
            let dy = ((i / w) as f32 + 0.5) / h as f32 - cy;
            if (dx * img.width() as f32 / 0.38).powi(2) + (dy * img.height() as f32 / 0.45).powi(2)
                < diameter * diameter
            {
                sum += shadow(*t);
                count += 1;
            }
        }
        if count >= 12 {
            return Exposure {
                lift,
                subject: Subject::Face(sum / count as f32, [cx, cy, diameter]),
            };
        }
    }
    Exposure { lift, subject }
}

fn classify(tones: &[f32], w: usize, h: usize) -> Subject {
    // A consistent outer band gives us a background estimate without assuming a centred subject.
    let mut border = Vec::new();
    let mut strong = 0;
    let mut aligned = 0;
    for (i, &t) in tones.iter().enumerate() {
        let (x, y) = (i % w, i / w);
        if x < w / 20 || x >= w - w / 20 || y < h / 20 || y >= h - h / 20 {
            border.push(t);
            continue;
        }
        let dx = (tones[i + 1] - tones[i - 1]).abs();
        let dy = (tones[i + w] - tones[i - w]).abs();
        if dx * dx + dy * dy > 0.18 * 0.18 {
            strong += 1;
            // Within five degrees of a horizontal or vertical line.
            if dx.min(dy) < 0.0875 * dx.max(dy) {
                aligned += 1;
            }
        }
    }
    let mid = border.len() / 2;
    let bg = *border.select_nth_unstable_by(mid, f32::total_cmp).1;
    if border.iter().filter(|&&v| (v - bg).abs() < 0.10).count() * 5 >= border.len() * 4 {
        let mut sum = 0.0;
        let mut count = 0;
        for &t in tones {
            if (t - bg).abs() > 0.22 {
                sum += shadow(t);
                count += 1;
            }
        }
        if (tones.len() / 20..=tones.len() / 2).contains(&count) {
            return Subject::Foreground(sum / count as f32, bg);
        }
    }
    // A few borders or a lone horizon are insufficient evidence of repeated straight edges.
    if strong > tones.len() / 8 && aligned * 5 > strong {
        Subject::Structure
    } else {
        Subject::Scene
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ascii::automatic_photo;
    use image::Rgba;

    fn gray(value: u8) -> Rgba<u8> {
        Rgba([value, value, value, 255])
    }

    #[test]
    fn a_dark_subject_on_a_light_background_gets_more_lift_than_the_reverse() {
        let render = |offset, paper, ink| {
            let image = RgbaImage::from_fn(128, 96, |x, y| {
                gray(
                    if (offset..offset + 40).contains(&x) && (24..72).contains(&y) {
                        ink
                    } else {
                        paper
                    },
                )
            });
            assert!(matches!(analyse(&image).subject, Subject::Foreground(..)));
            automatic_photo(&image, 83).1
        };
        let dark = render(14, 230, 20);
        let light = render(14, 20, 230);
        assert!(dark.tone_gamma > light.tone_gamma);
        assert!(dark == render(74, 230, 20));
        assert!(dark.focus == Default::default());
    }

    #[test]
    fn structural_edges_get_directional_marks_but_a_horizon_does_not() {
        let lines = RgbaImage::from_fn(128, 128, |x, _| gray(if x % 8 < 4 { 235 } else { 25 }));
        let sky = RgbaImage::from_fn(128, 128, |_, y| gray(if y < 64 { 235 } else { 25 }));
        let setting = |img| automatic_photo(img, 96).1;
        assert!(setting(&lines).directional);
        assert!(!setting(&sky).directional);
        assert!(!setting(&RgbaImage::new(128, 128)).directional);
    }
}
