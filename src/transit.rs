//! Original demonstration still. Orthographic rays through a tilted ring
//! plane and a banded planet, with a shadow cast across the far rings.
use image::{Rgba, RgbaImage};

pub fn still() -> RgbaImage {
    RgbaImage::from_fn(1000, 600, |x, y| {
        let u = (x as f32 - 500.0) / 186.0;
        let v = (y as f32 - 300.0) / 186.0;
        let a = u * 0.932 - v * 0.362;
        let b = u * 0.362 + v * 0.932;
        let r2 = u * u + v * v;
        let ring = a.hypot(b / 0.24);
        let seed = (y * 1000 + x).wrapping_mul(0x9e3779b9);
        let dust = (seed ^ (seed >> 16)).wrapping_mul(0x85ebca6b);
        let star = if dust % 1249 == 0 {
            0.16 + (dust % 100) as f32 * 0.005
        } else {
            0.0
        };
        let mut light = star + 0.08 * (1.0 - r2.sqrt() * 0.45).max(0.0);
        let mut tint = [0.47, 0.85, 0.92];
        if r2 < 1.0 {
            let z = (1.0 - r2).sqrt();
            let lat = b * 0.971 - z * 0.24;
            let wave = lat * 32.0 + (a * 4.0 + lat * 6.0).sin() * 0.5;
            let cloud = 0.79
                + 0.1 * wave.sin()
                + 0.045 * (wave * 4.1).cos()
                + 0.06 * (wave * 0.4).sin()
                + 0.025 * (wave * 11.7).sin();
            let sun = (-0.75 * u - 0.58 * v + 0.30 * z).max(0.0);
            light = cloud * (0.08 + sun.sqrt()) + 0.18 * (1.0 - z).powi(4);
            tint = [1.0, 0.65 + 0.2 * cloud, 0.38 + 0.24 * cloud];
            if lat > 0.0 {
                light *= 0.8;
            }
        }
        if (1.22..2.49).contains(&ring) && (b > 0.0 || r2 >= 1.0) {
            let band = match ring {
                r if r < 1.47 => 0.24,
                r if r < 1.96 => 0.93,
                r if r < 2.04 => 0.09,
                r if r < 2.37 => 0.64,
                _ => 0.16,
            };
            let z = b * 4.045;
            let projection = (0.75 * u + 0.58 * v - 0.30 * z).max(0.0);
            let shadow = if r2 + z * z - projection * projection < 1.0 {
                0.22
            } else {
                1.0
            };
            light =
                band * shadow * (0.87 + 0.11 * (ring * 235.0).sin() + 0.06 * (ring * 87.0).cos());
            tint = [0.89, 0.95, 1.0];
        }
        let [r, g, b] = tint.map(|v| (light * v * 255.0) as u8);
        Rgba([r, g, b, 255])
    })
}
