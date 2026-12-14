//! Place type once per adaptive web grid so all output sizes use the same marks.
use super::{
    grain_random, lerp_u8, luma, neighbours, shape, Cell, Charset, ColorKind, Dither, Mark,
    Placement, Samples, Settings, Tone,
};

pub(super) fn enabled(grid: &Samples, s: &Settings) -> bool {
    grid.web
        && grid.map.is_some()
        && s.adaptive
        && s.mark == Mark::Chars
        && s.charset == Charset::Alphanumeric
        && s.custom_ramp.is_none()
        && s.color_kind == ColorKind::Source
        && s.color
        && !s.directional
        && s.dither == Dither::Default
}

// Each group has a comparable printed weight. Reject the previous mark on
// both axes, including the anchor of a larger neighbour.
fn letter(power: f32, edge: f32, i: usize, previous: [char; 4]) -> char {
    let family: &[u8] = if edge > 0.13 && (0.18..0.72).contains(&power) {
        if power < 0.42 {
            b"-~:;="
        } else {
            b"znsvrx"
        }
    } else {
        match (power * 7.) as usize {
            0 => b".,':",
            1 => b":;icr",
            2 => b"trcsjoa",
            3 => b"oeuvszcn",
            4 => b"uawqdbp",
            5 => b"MXAZ8KBR",
            _ => b"MW@#%&8",
        }
    };
    let start = (grain_random(i, 917) * family.len() as f32) as usize;
    for offset in 0..family.len() {
        let ch = family[(start + offset) % family.len()] as char;
        if !previous.contains(&ch) {
            return ch;
        }
    }
    family[start] as char
}

fn paper(grid: &Samples, face: bool) -> bool {
    if face {
        return false;
    }
    let cols = grid.cols as usize;
    let mut rim = [0usize; 32];
    let mut count = 0;
    for (i, &rgb) in grid.rgb.iter().enumerate() {
        let x = i % cols;
        let y = i / cols;
        if x < cols / 12 + 1
            || x + cols / 12 + 1 >= cols
            || y < grid.rows as usize / 12 + 1
            || y + grid.rows as usize / 12 + 1 >= grid.rows as usize
        {
            rim[(luma(rgb).clamp(0., 1.) * 31.) as usize] += 1;
            count += 1;
        }
    }
    rim[17..].iter().sum::<usize>() * 2 > count && rim[..9].iter().sum::<usize>() * 6 < count
}

pub(super) fn compose(grid: &Samples, s: &Settings, tones: &[Tone]) -> Vec<Cell> {
    let map = grid.map.as_ref().unwrap();
    let (cols, rows) = (grid.cols as usize, grid.rows as usize);
    let light = paper(grid, map.has_face()) ^ s.invert;
    let (paper, ink) = if light {
        ([246, 241, 229], [23, 21, 23])
    } else {
        ([16, 17, 18], [255, 232, 195])
    };
    let base = Placement {
        span: 1,
        angle: 0,
        dx: 0,
        dy: 0,
        light_paper: light,
    };
    let mut out = vec![
        Cell {
            ch: ' ',
            color: paper,
            placement: Some(base)
        };
        tones.len()
    ];
    // Metering the photograph and then mapping brightness to ink can lift
    // shadows twice. Anchor the working levels to the unmetered exposure.
    let mut adjusted = Vec::new();
    let tones = if s.auto_levels && s.focus.strength == 0. {
        for (i, &(rgb, level)) in tones.iter().enumerate() {
            let base = super::sample_tone(grid.rgb[i], s, None, i).1;
            adjusted.push((rgb, 0.8 * base + 0.2 * level));
        }
        &adjusted[..]
    } else {
        tones
    };
    let mut occupied = vec![false; tones.len()];
    let mut coverage = [0.; 128];
    for (n, amount) in coverage.iter_mut().enumerate().take(127).skip(33) {
        *amount = shape::coverage(n as u8 as char);
    }
    for (i, &(rgb, tone)) in tones.iter().enumerate() {
        if occupied[i] {
            continue;
        }
        let (x, y) = (i % cols, i / cols);
        let (u, v) = (
            (x as f32 + 0.5) / cols as f32,
            (y as f32 + 0.5) / rows as f32,
        );
        let feature = map.feature(u, v);
        let [left, right, up, down] = neighbours(tones, i, cols);
        let dx = right - left;
        let dy = (down - up) * s.mark.aspect();
        let edge = dx.hypot(dy);
        let mean = (left + right + up + down) * 0.25;
        // Coarse marks are reserved for quiet patches. Check the entire
        // footprint before claiming it, especially the far diagonal corner.
        let mut value = tone;
        let mut span = 1;
        if cols >= 112
            && x + 1 < cols
            && y + 1 < rows
            && edge < 0.035
            && feature < 0.025
            && (!map.has_face() || map.weight(u, v).unwrap_or_default() < 1.02)
            && !occupied[i + 1]
            && !occupied[i + cols]
            && !occupied[i + cols + 1]
            && [i + 1, i + cols, i + cols + 1]
                .iter()
                .all(|&j| (tones[j].1 - tone).abs() < 0.04)
        {
            span = 2;
            value = (tone + right + down + tones[i + cols + 1].1) * 0.25;
            for j in [i + 1, i + cols, i + cols + 1] {
                occupied[j] = true;
            }
        }
        let signal = if light { 1. - value } else { value };
        // Preserve secondary edges on light paper but let the quiet sky breathe.
        let signal = if light && !s.invert {
            signal * (0.18 + 0.82 * ((signal - 0.30) * 2.1 + edge * 2.).clamp(0., 1.))
        } else {
            signal
        };
        let local = (value - mean) * if light { -1. } else { 1. };
        // A mask is a hint, never a clipping boundary. Retain local edges
        // and low-contrast planes even outside a detected subject.
        let subject = if s.focus.strength > 0. {
            1.
        } else {
            map.weight(u, v).unwrap_or(1.).min(1.)
        };
        let retain = if map.has_face() { 0.30 } else { 0.91 };
        let gain = retain + (1. - retain) * subject.max((edge * 3.).min(1.));
        let power = (signal.max(0.).powf(0.89 - 0.19 * feature) * gain
            + local * (0.43 + feature * 0.55 + s.edge))
            .clamp(0., 1.);
        if power < 0.085 {
            continue;
        }
        let prev = |n: usize| out[i - n].ch;
        let ch = letter(
            power,
            edge,
            i,
            [
                if x > 0 { prev(1) } else { ' ' },
                if y > 0 { prev(cols) } else { ' ' },
                if x > 1 { prev(2) } else { ' ' },
                if y > 1 { prev(2 * cols) } else { ' ' },
            ],
        );
        let alpha =
            (power.powf(1.32) * 1.12 / coverage[ch as usize].max(0.40)).min(0.10 + power * 0.90);
        let mut angle = (-dx).atan2(dy).to_degrees();
        if angle > 90. {
            angle -= 180.
        } else if angle < -90. {
            angle += 180.
        }
        let offset = |seed| ((grain_random(i, seed) - 0.5) * 33. * (1. - feature * 0.75)) as i8;
        // Carry source chroma into the ink without recolouring the paper.
        let neutral = luma(rgb);
        let ink = std::array::from_fn(|k| {
            (ink[k] as f32 + (rgb[k] - neutral) * 48.)
                .round()
                .clamp(0., 255.) as u8
        });
        out[i] = Cell {
            ch,
            color: lerp_u8(paper, ink, alpha),
            placement: Some(Placement {
                span,
                angle: (angle * (edge * 5.).min(1.) * 0.78).round() as i8,
                dx: offset(32),
                dy: offset(133),
                light_paper: light,
            }),
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::ascii::{automatic_style, convert_samples, sample_grid, GlyphRamp};
    use image::{Rgba, RgbaImage};

    #[test]
    fn breaks_repeated_letters_on_both_axes_and_keeps_the_grid_stable() {
        let photo = RgbaImage::from_pixel(256, 192, Rgba([135, 135, 135, 255]));
        let (_, s) = automatic_style(128);
        let grid = sample_grid(&photo, &s, true);
        let (cols, _, cells) = convert_samples(&grid, &s);
        assert!(cells
            .iter()
            .any(|c| c.placement.is_some_and(|p| p.span == 2)));
        let repeated = convert_samples(&grid, &s).2;
        for (i, c) in cells.iter().enumerate() {
            assert_eq!(
                (c.ch, c.color, c.placement),
                (repeated[i].ch, repeated[i].color, repeated[i].placement)
            );
            if c.ch == ' ' {
                continue;
            }
            for n in [1, 2, cols as usize, 2 * cols as usize] {
                if i >= n && (n >= cols as usize || i % cols as usize >= n) {
                    assert_ne!(c.ch, cells[i - n].ch);
                }
            }
        }
    }

    #[test]
    fn retains_secondary_shapes_and_respects_manual_ramps() {
        let photo = RgbaImage::from_fn(320, 160, |x, y| {
            let v = if (130..210).contains(&x) {
                20
            } else if (18..62).contains(&x) && (32..104).contains(&y) {
                166
            } else {
                230
            };
            Rgba([v, v, v, 255])
        });
        let (_, mut s) = automatic_style(80);
        let grid = sample_grid(&photo, &s, true);
        let (cols, _, cells) = convert_samples(&grid, &s);
        assert!(cells
            .iter()
            .enumerate()
            .any(|(i, c)| (5..15).contains(&(i % cols as usize))
                && c.ch != ' '
                && c.placement.is_some_and(|p| p.light_paper)));
        s.custom_ramp = GlyphRamp::parse("XY");
        assert!(convert_samples(&grid, &s)
            .2
            .iter()
            .all(|c| c.placement.is_none() && matches!(c.ch, 'X' | 'Y')));
        s.custom_ramp = None;
        assert!(convert_samples(&sample_grid(&photo, &s, false), &s)
            .2
            .iter()
            .all(|c| c.placement.is_none()));
    }
}
