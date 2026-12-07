//! The fixed test still every look and preset card renders, so a card shows
//! what its treatment does to tone and colour instead of how a particular
//! upload survives being shrunk to a thumbnail.

use image::{Rgba, RgbaImage};

/// Twice as wide as tall, matching the cards it fills.
const W: u32 = 192;
const H: u32 = 96;

/// Left half: a lit sphere, warm in the light and cool in the shade, on a dark
/// ground, which shows how a treatment draws a rounded form. Right half: a
/// grey ramp over a hue sweep, which shows its tonal steps and its palette.
pub fn still() -> RgbaImage {
    RgbaImage::from_fn(W, H, |x, y| {
        let (u, v) = (x as f32 / W as f32, y as f32 / H as f32);
        let rgb = if u < 0.5 { sphere(u * 2.0, v) } else { ramp((u - 0.5) * 2.0, v) };
        Rgba([to_u8(rgb[0]), to_u8(rgb[1]), to_u8(rgb[2]), 255])
    })
}

fn sphere(u: f32, v: f32) -> [f32; 3] {
    let (dx, dy) = ((u - 0.5) / 0.42, (v - 0.5) / 0.42);
    let r2 = dx * dx + dy * dy;
    if r2 > 1.0 {
        // Ground darkens away from the light at the top left.
        let g = 0.10 + 0.08 * (1.0 - v);
        return [g, g, g * 1.15];
    }
    let dz = (1.0 - r2).sqrt();
    // Light from the upper left, a little in front.
    let (lx, ly, lz) = (-0.5, -0.6, 0.62);
    let lambert = (dx * lx + dy * ly + dz * lz).max(0.0);
    let t = 0.06 + 0.94 * lambert;
    let warm = [0.98, 0.72, 0.38];
    let cool = [0.16, 0.30, 0.52];
    [0, 1, 2].map(|c| cool[c] + (warm[c] - cool[c]) * t).map(|c| c * (0.25 + 0.75 * t))
}

fn ramp(u: f32, v: f32) -> [f32; 3] {
    if v < 0.55 {
        let g = u;
        return [g, g, g];
    }
    hue(u)
}

/// A mid-bright spectrum from red through green to blue.
fn hue(u: f32) -> [f32; 3] {
    // HSV with full saturation; hue runs 0..240 degrees.
    let h = u * 4.0;
    let ch = |n: f32| {
        let k = (n + h) % 6.0;
        1.0 - k.min(4.0 - k).clamp(0.0, 1.0)
    };
    [ch(5.0), ch(3.0), ch(1.0)].map(|c| 0.15 + 0.75 * c)
}

fn to_u8(c: f32) -> u8 {
    (c.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_still_spans_dark_to_light_and_carries_colour() {
        let img = still();
        let luma = |p: &Rgba<u8>| (p[0] as u32 * 2 + p[1] as u32 * 7 + p[2] as u32) / 10;
        let (lo, hi) = img.pixels().fold((255, 0), |(lo, hi), p| (lo.min(luma(p)), hi.max(luma(p))));
        assert!(lo < 20 && hi > 235, "tone range {lo}..{hi}");
        let chroma = img.pixels().map(|p| p.0[..3].iter().max().unwrap() - p.0[..3].iter().min().unwrap()).max().unwrap();
        assert!(chroma > 120, "chroma {chroma}");
    }
}
