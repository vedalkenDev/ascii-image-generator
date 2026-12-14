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

/// Bright samples correspond to ink. Compare shape independently of the
/// exposure chosen by the tone ramp, within a narrow band of ink coverage.
pub(super) fn matched(patch: &[u8; 16], tonal: char) -> char {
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
        if delta > 14 {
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
