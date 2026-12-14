use super::Tone;

pub(super) enum Texture {
    Neutral,
    Fibres,
    Weave,
    Shading,
    Ripples,
    Rectilinear,
}

// A period of two cells needs both a reversal and a return to the
// starting tone. Require it along parallel lines to exclude lone peaks.
fn repeats(a: f32, b: f32, c: f32) -> bool {
    let swing = (a - b).abs();
    swing >= 0.04 && (a - c).abs() < 0.5 * swing
}

pub(super) fn texture(
    tones: &[Tone],
    i: usize,
    cols: usize,
    flow: [f32; 2],
    axes: [f32; 2],
) -> Texture {
    let x = i % cols;
    if x == 0 || x + 1 == cols || i < cols || i + cols + 1 >= tones.len() {
        return Texture::Neutral;
    }
    let centre = tones[i].1;
    let mut rows = 0;
    let mut columns = 0;
    let mut spread = 0_f32;
    for k in 0..3 {
        let r = i - cols + k * cols;
        let c = i - 1 + k;
        let [left, middle, right] = [r - 1, r, r + 1].map(|j| tones[j].1);
        spread = spread
            .max((left - centre).abs())
            .max((middle - centre).abs())
            .max((right - centre).abs());
        rows += u8::from(repeats(left, middle, right));
        columns += u8::from(repeats(tones[c - cols].1, tones[c].1, tones[c + cols].1));
    }
    if spread > 0.25 {
        return Texture::Neutral;
    }
    if rows >= 2 && columns >= 2 {
        return Texture::Weave;
    }
    if columns >= 2 && flow[0] < -0.3 {
        return Texture::Ripples;
    }
    if axes[0] < -0.6 && axes[1] > 0.6 {
        return Texture::Rectilinear;
    }
    if flow[0] * flow[0] + flow[1] * flow[1] > 0.45 && flow[1].abs() > 0.25 {
        return Texture::Fibres;
    }
    // A smooth ramp has little second difference in either direction.
    let curvature = |step: usize| (tones[i - step].1 + tones[i + step].1 - 2. * centre).abs();
    if (0.015..0.12).contains(&spread)
        && curvature(1) + curvature(cols) + curvature(cols - 1) + curvature(cols + 1) < 0.04
    {
        return Texture::Shading;
    }
    Texture::Neutral
}

impl Texture {
    pub(super) fn preference(&self, ch: u8, error: f32) -> f32 {
        let preferred = match self {
            Self::Neutral => false,
            Self::Fibres => b"/\\(){}sS".contains(&ch),
            Self::Weave => b"xX#%*+mwMW".contains(&ch),
            Self::Shading => b".,:;coO0".contains(&ch),
            Self::Ripples => b"~=-_".contains(&ch),
            Self::Rectilinear => b"|[]+ILTFEH".contains(&ch),
        };
        // Taper near exact matches and cap the bonus at a small fraction
        // of the 0.9 shape error limit.
        if preferred {
            (0.7 * error).min(0.09)
        } else {
            0.
        }
    }
}
