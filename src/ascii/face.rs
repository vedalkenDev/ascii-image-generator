//! Local frontal-face detection using OpenCV's 24 × 24 LBP cascade.
use image::{imageops, GrayImage, Luma, RgbaImage};

struct Stump {
    rect: [usize; 4],
    mask: [u32; 8],
    scores: [f32; 2],
}

#[allow(clippy::excessive_precision)]
static STAGES: &[(f32, &[Stump])] = include!("face/model.rs");

// The integral image starts at the window origin. Each feature compares
// eight equal-area blocks to the centre, clockwise from the high bit.
fn accepts(sum: &[i32], stride: usize) -> bool {
    for &(threshold, stage) in STAGES {
        let mut score = 0.0;
        for stump in stage {
            let [x, y, w, h] = stump.rect;
            let start = y * stride + x;
            let down = h * stride;
            let block = |offset: usize| {
                let i = start + offset;
                sum[i] + sum[i + down + w] - sum[i + w] - sum[i + down]
            };
            let centre = block(down + w);
            let row = |d| [d, d + w, d + 2 * w];
            let [a, b, c] = row(0);
            let [d, _, e] = row(down);
            let [f, g, h] = row(2 * down);
            let mut code = 0usize;
            for offset in [a, b, c, e, h, g, f, d] {
                code = (code << 1) | usize::from(block(offset) >= centre);
            }
            let bit = stump.mask[code / 32] & (1 << (code % 32));
            score += stump.scores[usize::from(bit == 0)];
        }
        if score < threshold {
            return false;
        }
    }
    true
}

#[derive(Clone, Copy)]
struct Hit {
    x: f32,
    y: f32,
    size: f32,
}

/// Centre relative to each axis, width relative to the shorter side.
pub(super) fn detect(img: &RgbaImage) -> Option<(f32, f32, f32)> {
    let (width, height) = img.dimensions();
    let scale = (320.0 / width.max(height) as f64).min(1.0);
    let mut w = (width as f64 * scale).round() as u32;
    let mut h = (height as f64 * scale).round() as u32;
    if w.min(h) < 24 {
        return None;
    }
    // Sample a bounded grid even when the input is a full-resolution photo.
    let base = GrayImage::from_fn(w, h, |x, y| {
        let sample = |i: u32| ((i as f64 + 0.5) / scale) as u32;
        let [r, g, b, a] = img
            .get_pixel(sample(x).min(width - 1), sample(y).min(height - 1))
            .0;
        let gray = (77 * r as u32 + 150 * g as u32 + 29 * b as u32) >> 8;
        Luma([(gray * a as u32 / 255) as u8])
    });
    let mut hits = Vec::new();
    while w.min(h) >= 24 {
        let level = imageops::resize(&base, w, h, imageops::FilterType::Triangle);
        let stride = w as usize + 1;
        let mut sum = vec![0; stride * (h as usize + 1)];
        for (y, row) in level.rows().enumerate() {
            let mut total = 0;
            for (x, p) in row.enumerate() {
                total += p[0] as i32;
                let i = y * stride + x + 1;
                sum[i + stride] = total + sum[i];
            }
        }
        let step = if w.min(h) > 80 { 2 } else { 1 };
        let ratio = base.width() as f32 / w as f32;
        let y_ratio = base.height() as f32 / h as f32;
        for y in (0..=h - 24).step_by(step) {
            for x in (0..=w - 24).step_by(step) {
                if accepts(&sum[y as usize * stride + x as usize..], stride) {
                    hits.push(Hit {
                        x: (x + 12) as f32 * ratio,
                        y: (y + 12) as f32 * y_ratio,
                        size: 24.0 * ratio.min(y_ratio),
                    });
                    if hits.len() > 256 {
                        return None;
                    }
                }
            }
        }
        w = (w as f32 / 1.08).round() as u32;
        h = (base.height() as f32 * w as f32 / base.width() as f32).round() as u32;
    }

    // Require support at more than one scale to reject isolated patterns.
    let mut best = None;
    let mut support = 4;
    for hit in &hits {
        let mut count = 0;
        let mut multi_scale = false;
        for other in &hits {
            if (other.x - hit.x).abs() <= hit.size * 0.18
                && (other.y - hit.y).abs() <= hit.size * 0.18
                && (other.size - hit.size).abs() <= hit.size * 0.3
            {
                count += 1;
                multi_scale |= other.size != hit.size;
            }
        }
        if multi_scale && count > support {
            support = count;
            best = Some((
                hit.x / base.width() as f32,
                hit.y / base.height() as f32,
                hit.size / base.width().min(base.height()) as f32,
            ));
        }
    }
    best
}
