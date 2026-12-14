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
fn letter(power: f32, edge: f32, horizontal: bool, i: usize, previous: [char; 6]) -> char {
    let family: &[u8] = if edge > 0.23 && (0.18..0.80).contains(&power) {
        match (horizontal, power < 0.42) {
            (true, true) => b"~=zecs",
            (true, false) => b"EZSG25",
            (false, true) => b"!iltfj",
            (false, false) => b"HNkbhL",
        }
    } else {
        match (power * 7.) as usize {
            0 => b".,':`;",
            1 => b":;icr!l",
            2 => b"rTcsjoaLF",
            3 => b"oGUVSCRn",
            4 => b"OHNXPKD",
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

// Reserve a whole square only if all its samples agree, including the far corner.
fn claim(
    tones: &[Tone],
    occupied: &mut [bool],
    cols: usize,
    i: usize,
    largest: usize,
) -> Option<(u8, f32)> {
    let (x, y) = (i % cols, i / cols);
    let rows = tones.len() / cols;
    let tone = tones[i].1;
    'sizes: for size in (2..=largest).rev() {
        if x + size > cols || y + size > rows {
            continue;
        }
        let mut sum = 0.;
        for row in 0..size {
            for j in i + cols * row..i + cols * row + size {
                if occupied[j] || (tones[j].1 - tone).abs() > 0.033 / (size - 1) as f32 {
                    continue 'sizes;
                }
                sum += tones[j].1;
            }
        }
        for row in 0..size {
            occupied[i + cols * row..i + cols * row + size].fill(true);
        }
        return Some((size as u8, sum / (size * size) as f32));
    }
    None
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
    let cols = grid.cols as usize;
    let light = paper(grid, map.has_face()) ^ s.invert;
    let (paper, ink) = if light {
        ([246, 241, 229], [23, 21, 23])
    } else {
        ([16, 17, 18], [255, 240, 211])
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
            (y as f32 + 0.5) / grid.rows as f32,
        );
        let feature = map.feature(u, v);
        let [left, right, up, down] = neighbours(tones, i, cols);
        let dx = right - left;
        let dy = (down - up) * s.mark.aspect();
        let edge = dx.hypot(dy);
        let mean = (left + right + up + down) * 0.25;
        let weight = map.weight(u, v);
        let subject = if s.focus.strength > 0. {
            1.
        } else {
            weight.unwrap_or(1.).min(1.)
        };
        let large = if (0.09..0.82).contains(&tone)
            && cols >= 96
            && feature < 0.025
            && edge < 0.026
            && weight.unwrap_or_default() < 1.02
        {
            let largest = if cols >= 192 { 3 } else { 2 };
            claim(tones, &mut occupied, cols, i, largest)
        } else {
            None
        };
        let (span, value) = large.unwrap_or((1, tone));
        let signal = if light { 1. - value } else { value };
        // Preserve secondary edges on light paper but let the quiet sky breathe.
        let signal = if light && !s.invert {
            signal * (0.20 + 0.80 * ((signal - 0.29) * 2.55 + edge * 2.).clamp(0., 1.))
        } else {
            signal
        };
        let local = (tone - mean) * if light { -1. } else { 1. };
        // Only suppress the background strongly when we have a face to anchor it.
        let retain = if map.has_face() { 0.16 } else { 0.80 };
        let gain = retain + (1. - retain) * subject.max((edge * 1.5).min(1.));
        let power = (signal.max(0.).powf(0.91 - 0.10 * feature) * gain
            + local * (0.58 + feature * 0.55 + s.edge))
            .clamp(0., 1.);
        if power < 0.085 {
            continue;
        }
        // Include anchors up to three cells away when the adjacent mark is large.
        let previous = std::array::from_fn(|n| {
            let (available, stride) = if n % 2 == 0 { (x, 1) } else { (y, cols) };
            let distance = 1 + n / 2;
            if distance > available {
                return ' ';
            }
            let cell = out[i - distance * stride];
            if distance <= 2 || cell.placement.is_some_and(|p| p.span == 3) {
                cell.ch
            } else {
                ' '
            }
        });
        let ch = letter(power, edge, dy.abs() >= dx.abs(), i, previous);
        let alpha =
            (power.powf(1.15) * 1.05 / coverage[ch as usize].max(0.52)).min(0.08 + power * 0.92);
        // Follow the nearest axis of the glyph, keeping tall stems upright.
        let angle = (-dx).atan2(dy).to_degrees();
        let angle = (angle - (angle / 90.).round() * 90.) * (edge * 2.).min(0.72);
        let stagger = (1. - 0.41 * edge.min(1.).max(feature)) * (span as f32).sqrt();
        // Stagger adjacent baselines in pairs, with the same phase down each column.
        let phase = ((x % 2) as f32 - 0.5) * 0.52 + (grain_random(x / 2, 795) - 0.5) * 0.48;
        // Carry source chroma into the ink without recolouring the paper.
        let neutral = luma(rgb);
        let ink = std::array::from_fn(|k| {
            (ink[k] as f32 + (rgb[k] - neutral) * 88.)
                .round()
                .clamp(0., 255.) as u8
        });
        out[i] = Cell {
            ch,
            color: lerp_u8(paper, ink, alpha),
            placement: Some(Placement {
                span,
                angle: angle.round() as i8,
                dx: 0,
                dy: (phase * 86. * stagger) as i8,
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

    #[test]
    fn flat_shading_uses_multiple_scales_but_a_fine_stroke_keeps_its_width() {
        // At 256 columns, 65 rows leave two rows for smaller marks.
        let photo = RgbaImage::from_fn(512, 260, |x, _| {
            let v = if (254..258).contains(&x) { 235 } else { 105 };
            Rgba([v, v, v, 255])
        });
        let (_, s) = automatic_style(256);
        let grid = sample_grid(&photo, &s, true);
        let (cols, _, cells) = convert_samples(&grid, &s);
        let mut spans = [0; 4];
        let mut stripe = 0;
        for (i, c) in cells.iter().enumerate().filter(|(_, c)| c.ch != ' ') {
            let x = i % cols as usize;
            let p = c.placement.unwrap();
            if (127..=128).contains(&x) {
                assert_eq!(p.span, 1);
                stripe += 1;
            }
            spans[p.span as usize] += 1;
        }
        assert_eq!(stripe, 2 * (cells.len() / cols as usize));
        assert!(spans[2] > 0 && spans[3] > 0, "{spans:?}");
    }

    #[test]
    fn opposite_slopes_turn_the_print_in_opposite_directions() {
        let (_, s) = automatic_style(64);
        let slope = |flip: bool| {
            let img = RgbaImage::from_fn(256, 256, |x, y| {
                let x = if flip { 255 - x } else { x };
                let v = if x + y / 2 > 192 { 184 } else { 52 };
                Rgba([v, v, v, 255])
            });
            let grid = sample_grid(&img, &s, true);
            convert_samples(&grid, &s)
                .2
                .iter()
                .map(|c| i32::from(c.placement.unwrap().angle))
                .sum::<i32>()
        };
        assert!(slope(false) * slope(true) < 0);
    }

    #[test]
    fn neighbouring_columns_break_up_horizontal_bands_without_losing_the_baseline() {
        let photo = RgbaImage::from_pixel(128, 128, Rgba([150, 150, 150, 255]));
        let (_, s) = automatic_style(64);
        let grid = sample_grid(&photo, &s, true);
        let (cols, _, cells) = convert_samples(&grid, &s);
        let dy = |i: usize| i32::from(cells[i].placement.unwrap().dy);
        let range = (0..cols as usize).map(dy);
        assert!(range.clone().max().unwrap() - range.min().unwrap() > 50);
        for i in cols as usize..cells.len() {
            assert!((dy(i) - dy(i - cols as usize)).abs() < 15);
        }
    }
}
