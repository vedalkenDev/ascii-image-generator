//! A backlit cirque above a lake. Coordinates are in image heights.
use image::{Rgba, RgbaImage};

fn ridge(x: f32) -> f32 {
    (29.0 * x).sin() * 0.021 + (87.0 * x).sin() * 0.011 + (207.0 * x).sin() * 0.005
}

fn landscape(x: f32, y: f32) -> f32 {
    let distance = (x - 1.04).hypot(y - 0.35);
    let mut light = if distance < 0.265 {
        1.0 - 0.22 * y
    } else {
        0.36 * y * y + (0.44 - distance).max(0.0) * 0.65
    };

    let far = 0.54 + 0.09 * (x * 8.0).sin() + ridge(x);
    if y > far {
        light = 0.26 + 1.1 * (y - far);
    }

    // The lit face breaks into long diagonal seams as the snow thins.
    for (summit, top, slope) in [(1.38, 0.38, 0.84), (0.23, 0.41, 0.87), (0.63, 0.21, 0.99)] {
        let dx = x - summit;
        let depth = y - top;
        let edge = depth - dx.abs() * slope - ridge(x);
        if edge < 0.0 {
            continue;
        }
        let seam = dx + depth * 0.24 + ridge(y);
        let fold = ridge(dx - depth * 0.64 + ridge(y) * 0.4);
        let snow = (0.86 - 2.1 * edge - depth * 0.65 + 13.0 * fold).clamp(0.0, 0.92);
        let shade = if seam > 0.0 { snow } else { snow * 0.22 };
        light = 0.05 + shade + 0.28 * depth;
    }

    // Overlapping foothills frame a narrow opening at the waterline.
    let shore = 0.80 - (x - 0.93).abs() * 0.32 + ridge(x * 0.65);
    if y > shore {
        light = 0.08 + 0.65 * (y - shore);
    }
    if y > 0.855 - (x - 0.81).abs() * 0.23 + ridge(x) * 0.5 {
        light = 0.016;
    }
    light
}

pub fn still() -> RgbaImage {
    RgbaImage::from_fn(960, 600, |i, j| {
        let x = i as f32 / 600.0;
        let y = j as f32 / 600.0;
        let light = if y < 0.79 {
            landscape(x, y)
        } else {
            let ripple = ridge(7.0 * y + x * 0.08);
            let reflected = landscape(x + ripple, 0.79 - (y - 0.79) * 2.5);
            0.05 + reflected * 0.56 + ripple * 2.0
        };
        let t = light.clamp(0.0, 1.0);
        Rgba([
            (255.0 * t) as u8,
            (235.0 * t) as u8,
            (205.0 * t.sqrt()) as u8,
            255,
        ])
    })
}

#[test]
fn small_terminal_render_keeps_open_sky_and_varied_glyphs() {
    let (_, _, cells) = crate::ascii::convert(&still(), &crate::Style::Terminal.settings(64));
    let glyphs: std::collections::HashSet<_> = cells.iter().map(|cell| cell.ch).collect();
    assert!(glyphs.contains(&' '));
    assert!(
        glyphs
            .iter()
            .filter(|ch| ch.is_ascii_alphanumeric())
            .count()
            >= 12
    );
}
