mod refine;
mod templates;

use templates::GLYPHS;

pub(super) fn coverage(ch: char) -> f32 {
    if !ch.is_ascii_graphic() { return 0.0; }
    // Relative to the densest printable template. Antialiasing thickens
    // sparse strokes slightly at typical output sizes.
    (f32::from(GLYPHS[ch as usize - 32].0) / 62.0).powf(0.85)
}

const MIN_RMS: i32 = 16;

pub(super) fn refine(
    cells: &mut [super::Cell],
    cols: usize,
    tones: &[super::Tone],
    patch: impl Fn(usize) -> [u8; 16],
) {
    refine::run(cells, cols, tones, patch);
}

// At high detail the cell can be smaller than two source pixels. Only
// continue a stroke if both neighbours along it agree and both sides fall
// away. A single edge or isolated highlight supplies no such evidence.
pub(super) fn ridge(tones: &[super::Tone], i: usize, cols: usize, tonal: char) -> char {
    if !tonal.is_ascii_graphic() || i < cols || i + cols >= tones.len()
        || i % cols == 0 || i % cols == cols - 1 {
        return tonal;
    }
    let centre = tones[i].1;
    let mut best = tonal;
    let mut strength = 0.12;
    for (along, across, mark) in [
        (cols, 1, '|'), (1, cols, '='), (cols - 1, cols + 1, '/'), (cols + 1, cols - 1, '\\'),
    ] {
        let side = tones[i - across].1.max(tones[i + across].1);
        let continuity = (centre - tones[i - along].1).abs().max((centre - tones[i + along].1).abs());
        let score = centre - side - 2. * continuity;
        if score > strength && GLYPHS[tonal as usize - 32].0.abs_diff(GLYPHS[mark as usize - 32].0) <= 12 {
            strength = score;
            best = mark;
        }
    }
    best
}

/// Bright samples correspond to ink. Compare shape independently of the
/// exposure chosen by the tone ramp, within a narrow band of ink coverage.
pub(super) fn matched(patch: &[u8; 16], tonal: char) -> char {
    choose(patch, tonal, |_| true)
}

// Amber uses punctuation throughout, including the fine strokes between
// ramp entries. Keep the same measured coverage test as the typewriter face.
pub(super) fn punctuation(patch: &[u8; 16], tonal: char) -> char {
    choose(patch, tonal, |c| c.is_ascii_punctuation())
}

fn choose(patch: &[u8; 16], tonal: char, allowed: impl Fn(char) -> bool) -> char {
    if !tonal.is_ascii_graphic() {
        return tonal;
    }
    let sum = patch.iter().map(|&v| i32::from(v)).sum::<i32>();
    let centered = patch.map(|v| 16 * i32::from(v) - sum);
    let energy = centered.iter().map(|v| v * v).sum::<i32>();
    // Skip patches with less than 16 luma levels of RMS contrast.
    if energy < 16 * (16 * MIN_RMS).pow(2) {
        return tonal;
    }

    let ink = GLYPHS[tonal as usize - 32].0;
    let scale = 1.0 / (128.0 * (energy as f32).sqrt());
    let mut best = tonal;
    let mut best_score = 0.72;
    for (index, (coverage, weights)) in GLYPHS.iter().enumerate() {
        let delta = ink.abs_diff(*coverage);
        if delta > 14 || !allowed((b' ' + index as u8) as char) {
            continue;
        }
        let dot = centered
            .iter()
            .zip(weights)
            .map(|(&v, &w)| v * i32::from(w))
            .sum::<i32>();
        // Penalize changes in coverage even for well-correlated contours.
        let score = dot as f32 * scale - 0.01 * f32::from(delta);
        if score > best_score {
            best_score = score;
            best = (b' ' + index as u8) as char;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::matched;

    fn patch(rows: &[u8; 16]) -> [u8; 16] {
        rows.map(|v| if v == b'1' { 255 } else { 0 })
    }

    #[test]
    fn high_detail_distinguishes_a_continuous_ridge_from_a_dot_or_step() {
        let centre = |samples: [u8; 9]| {
            super::ridge(&samples.map(|n| ([0.; 3], (n - b'0') as f32 * 0.35)), 4, 3, '(')
        };
        assert_eq!(centre(*b"010010010"), '|');
        assert_eq!(centre(*b"001010100"), '/');
        assert_eq!(centre(*b"000010000"), '(');
        assert_eq!(centre(*b"011011011"), '(');
    }

    #[test]
    fn follows_strokes_and_curves() {
        assert_eq!(matched(&patch(b"0001001001001000"), '('), '/');
        assert_eq!(matched(&patch(b"1000010000100001"), '('), '\\');
        assert_eq!(matched(&patch(b"0110011001100110"), '('), '|');
        assert_eq!(matched(&patch(b"0000111111110000"), '('), '=');
        assert_eq!(matched(&patch(b"0111100010000111"), 'I'), 'C');
        assert_eq!(matched(&patch(b"0110100110010110"), '#'), 'O');
    }

    #[test]
    fn preserves_tone_without_a_confident_match_at_similar_density() {
        assert_eq!(matched(&[180; 16], 'C'), 'C');
        let slash = patch(b"0001001001001000");
        assert_eq!(matched(&slash.map(|v| 100 + v / 16), '('), '(');
        assert_eq!(matched(&slash, '@'), '@');
        assert_eq!(matched(&slash, ' '), ' ');
        assert_eq!(matched(&patch(b"1010010110100101"), 'C'), 'C');
    }
}
