#[path = "material.rs"]
mod material;

use super::super::{Cell, Tone};
use super::GLYPHS;

struct Shape {
    samples: [f32; 16],
    axis: [f32; 2],
    ink: u8,
}

// The structure tensor's double angle keeps opposite gradient polarities
// aligned. Crossings cancel and weakly oriented patches get little weight.
fn axis(samples: &[f32; 16]) -> [f32; 2] {
    let (mut a, mut b, mut energy) = (0., 0., 0.);
    for y in 0..3 {
        for x in 0..3 {
            let i = y * 4 + x;
            let d = samples[i + 5] - samples[i];
            let e = samples[i + 1] - samples[i + 4];
            let (gx, gy) = (d + e, d - e);
            a += gx * gx - gy * gy;
            b += 2. * gx * gy;
            energy += gx * gx + gy * gy;
        }
    }
    let scale = energy.max(f32::EPSILON);
    [a / scale, b / scale]
}

fn target(ch: char, patch: [u8; 16]) -> Option<Shape> {
    let mean = patch.iter().map(|&v| f32::from(v)).sum::<f32>() / 16.;
    let mut samples = patch.map(|v| f32::from(v) - mean);
    let norm = samples.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm < 4. * super::MIN_RMS as f32 {
        return None;
    }
    for v in &mut samples {
        *v /= norm;
    }
    Some(Shape {
        samples,
        axis: axis(&samples),
        ink: GLYPHS[ch as usize - 32].0,
    })
}

pub(super) fn run(
    cells: &mut [Cell],
    cols: usize,
    tones: &[Tone],
    patch: impl Fn(usize) -> [u8; 16],
) {
    let glyphs: Vec<_> = GLYPHS
        .iter()
        .map(|&(ink, weights)| {
            let samples = weights.map(|v| f32::from(v) / 128.);
            Shape {
                ink,
                samples,
                axis: axis(&samples),
            }
        })
        .collect();

    // Hold whole rows plus one neighbouring row on either side. Keep the
    // original coverage across both sweeps even when a glyph is replaced.
    let original: Vec<_> = cells.iter().map(|c| c.ch).collect();
    let band = (32_768 / cols).max(1) * cols;
    let bands = cells.len().div_ceil(band);
    for pass in 0..2 {
        let mut changed = false;
        for n in 0..bands {
            let start = if pass == 0 { n } else { bands - 1 - n } * band;
            let end = (start + band).min(cells.len());
            let lo = start.saturating_sub(cols);
            let hi = (end + cols).min(cells.len());
            let targets: Vec<_> = (lo..hi)
                .map(|i| {
                    let ch = original[i];
                    if ch.is_ascii_graphic() {
                        target(ch, patch(i))
                    } else {
                        None
                    }
                })
                .collect();
            for offset in 0..end - start {
                let i = if pass == 0 {
                    start + offset
                } else {
                    end - 1 - offset
                };
                let Some(t) = &targets[i - lo] else { continue };
                let ch = best_glyph(
                    i - lo,
                    t,
                    &cells[lo..hi],
                    cols,
                    &tones[lo..hi],
                    &targets,
                    &glyphs,
                );
                changed |= cells[i].ch != ch;
                cells[i].ch = ch;
            }
        }
        if !changed {
            break;
        }
    }
}

fn best_glyph(
    i: usize,
    t: &Shape,
    cells: &[Cell],
    cols: usize,
    tones: &[Tone],
    targets: &[Option<Shape>],
    glyphs: &[Shape],
) -> char {
    let mut flow = t.axis;
    let mut total = 1.;
    let mut axes = [0_f32; 2];
    let mut seams = [(0, 0., 0.); 16];
    let mut count = 0;
    let x = i % cols;
    for (j, start, opposite, stride) in [
        ((x > 0).then(|| i - 1), 0, 3, 4),
        ((x + 1 < cols).then_some(i + 1), 3, 0, 4),
        (i.checked_sub(cols), 0, 12, 1),
        ((i + cols < cells.len()).then_some(i + cols), 12, 0, 1),
    ] {
        let Some(j) = j else { continue };
        let Some(other) = &targets[j] else { continue };
        let weight = (1. - 3. * (tones[i].1 - tones[j].1).abs()).max(0.);
        if weight == 0. {
            continue;
        }
        total += weight;
        let axis = weight * other.axis[0];
        axes[0] = axes[0].min(axis);
        axes[1] = axes[1].max(axis);
        flow[0] += weight * other.axis[0];
        flow[1] += weight * other.axis[1];
        let neighbour = &glyphs[cells[j].ch as usize - 32].samples;
        for k in 0..4 {
            let p = opposite + stride * k;
            seams[count] = (start + stride * k, neighbour[p] - other.samples[p], weight);
            count += 1;
        }
    }
    let texture = material::texture(tones, i, cols, [flow[0] / total, flow[1] / total], axes);
    // The seam residual is the reconstructed jump minus the source
    // jump. Both cells see the same cost when either glyph changes.
    let original = cells[i].ch as usize - 32;
    let score = |index: usize| {
        let Shape {
            ink,
            samples,
            axis: direction,
        } = &glyphs[index];
        let delta = ink.abs_diff(t.ink);
        if delta > 8 {
            return f32::INFINITY;
        }
        let mut error = 0.;
        for (&v, &source) in samples.iter().zip(&t.samples) {
            error += (v - source).powi(2);
        }
        // Unit vectors with squared distance above 0.9 have less
        // than 0.55 correlation. Keep the original on noisy patches.
        if error > 0.9 && index != original {
            return f32::INFINITY;
        }
        let preference = texture.preference(b' ' + index as u8, error);
        for &(k, residual, weight) in &seams[..count] {
            error += 0.5 * weight * (samples[k] - t.samples[k] - residual).powi(2);
        }
        let alignment = (flow[0] * direction[0] + flow[1] * direction[1]) / total;
        error + 0.02 * f32::from(delta) - 0.2 * alignment - preference
    };
    let mut best = original;
    let mut loss = score(best);
    for index in 1..glyphs.len() {
        let candidate = score(index);
        if candidate < loss {
            loss = candidate;
            best = index;
        }
    }
    (b' ' + best as u8) as char
}

#[cfg(test)]
mod tests {
    use super::super::refine;
    use super::{Cell, GLYPHS};

    const CELL: Cell = Cell {
        compact: false, paper: None,
        ch: '(',
        color: [20, 80, 160],
    };

    fn stroke(ch: char) -> [u8; 16] {
        GLYPHS[ch as usize - 32]
            .1
            .map(|w| (128 + i16::from(w)) as u8)
    }

    #[test]
    fn recovers_strokes_without_recolouring_or_filling_flat_regions() {
        let mut cells = [CELL; 5];
        cells[3].ch = ' ';
        cells[4].ch = '@';
        let patches = [
            stroke('/'),
            stroke('\\'),
            [128; 16],
            stroke('|'),
            stroke('|'),
        ];
        refine(&mut cells, 5, &[([0.; 3], 0.5); 5], |i| patches[i]);
        assert_eq!(cells.map(|c| c.ch), ['/', '\\', '(', ' ', '@']);
        assert!(cells.iter().all(|c| c.color == CELL.color));
    }

    #[test]
    fn high_detail_keeps_contours_across_bands() {
        let mut cells = vec![CELL; 65540];
        let tones = vec![([0.; 3], 0.5); cells.len()];
        refine(&mut cells, 4, &tones, |i| {
            if (32764..32772).contains(&i) {
                stroke('|')
            } else {
                [0; 16]
            }
        });
        assert!(cells[32764..32772].iter().all(|c| c.ch == '|'));
    }

    fn textured_centre(horizontal: u16, tones: [f32; 9]) -> char {
        let mut cells = [Cell { ch: 'c', ..CELL }; 9];
        let patch = std::array::from_fn(|i| {
            let bar = u16::from(stroke('=')[i]);
            let cross = u16::from(stroke('x')[i]);
            ((horizontal * bar + (10 - horizontal) * cross) / 10) as u8
        });
        refine(&mut cells, 3, &tones.map(|t| ([0.; 3], t)), |i| {
            if i == 4 {
                patch
            } else {
                [128; 16]
            }
        });
        cells[4].ch
    }

    #[test]
    fn repeating_rows_favour_horizontal_marks() {
        let rows = [0.4, 0.4, 0.4, 0.5, 0.5, 0.5, 0.4, 0.4, 0.4];
        assert_eq!(textured_centre(4, [0.5; 9]), 'x');
        assert_eq!(textured_centre(4, rows), '=');
        assert_eq!(textured_centre(0, rows), 'x');
    }

    #[test]
    fn repetition_on_both_axes_favours_crossings() {
        let weave = [0.5, 0.4, 0.5, 0.4, 0.5, 0.4, 0.5, 0.4, 0.5];
        assert_eq!(textured_centre(5, [0.5; 9]), '=');
        assert_eq!(textured_centre(5, weave), 'x');
        assert_eq!(textured_centre(10, weave), '=');
    }

    const CROSS: [u8; 16] = [
        0, 52, 52, 0, 48, 100, 100, 48, 48, 100, 100, 48, 0, 52, 52, 0,
    ];
    #[test]
    fn revisits_an_ambiguous_cell_after_its_neighbour_changes() {
        let mut cells = [CELL; 2];
        let patches = [CROSS, stroke('|')];
        refine(&mut cells, 1, &[([0.; 3], 0.5); 2], |i| patches[i]);
        assert_eq!(cells.map(|c| c.ch), ['|', '|']);
    }

    #[test]
    fn follows_neighbouring_strokes_until_a_tone_boundary() {
        let middle = |ch, cols, tone| {
            let mut cells = [Cell { ch, ..CELL }; 3];
            cells[1] = CELL;
            let mut tones = [([0.; 3], 0.5); 3];
            tones[1].1 = tone;
            refine(&mut cells, cols, &tones, |i| {
                if i == 1 {
                    CROSS
                } else {
                    stroke(ch)
                }
            });
            cells[1].ch
        };
        assert_eq!(middle('=', 3, 0.5), '=');
        assert_eq!(middle('|', 1, 0.5), '|');
        assert_eq!(middle('|', 1, 0.9), '=');
    }
}
