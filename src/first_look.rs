//! What a freshly opened still shows before anyone touches a control, and the
//! few contrasting treatments offered right under it.

use crate::ascii::{Look, Preset, Settings};

/// The opening treatment: block glyphs in the still's own colour, shaded by
/// glyph density, at the full 400 columns so the mosaic reads as fine grain
/// rather than coarse tiles. Auto levels stretch each still to its own range,
/// so dark and flat photos open as readable as well-exposed ones without a
/// tone pass of their own.
pub fn lead() -> Settings {
    let mut s = Settings::default();
    Look::Blocks.apply(&mut s);
    s.shade_cells = true;
    s.auto_levels = true;
    s.cols = 400;
    s
}

/// Visor's spectrum at the lead's density: the same still as colour-coded light.
fn spectrum() -> Settings {
    let mut s = lead();
    Look::Visor.apply(&mut s);
    s.shade_cells = false;
    s
}

/// Lead first, then treatments that differ from it and from each other in
/// mark, palette and tone: colour mosaic, spectrum, cream dots, paper
/// halftone, green characters.
pub fn alternatives() -> [(&'static str, Settings); 5] {
    [
        ("Colour", lead()),
        ("Spectrum", spectrum()),
        ("Stipple", Preset::StipplePortrait.settings()),
        ("Newsprint", Preset::Newsprint.settings()),
        ("Terminal", Preset::Terminal.settings()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ascii;
    use image::{Rgba, RgbaImage};

    /// A soft grey subject on a gradient ground, scaled into `lo..hi` of the tone range.
    fn still(lo: f32, hi: f32) -> RgbaImage {
        RgbaImage::from_fn(240, 180, |x, y| {
            let (dx, dy) = (x as f32 - 120.0, y as f32 - 90.0);
            let subject = (1.0 - (dx * dx + dy * dy).sqrt() / 70.0).clamp(0.0, 1.0);
            let ground = x as f32 / 240.0 * 0.4;
            let t = lo + (hi - lo) * (ground + subject * 0.6);
            let v = (t * 255.0) as u8;
            Rgba([v, v, v, 255])
        })
    }

    fn luma_spread(cells: &[ascii::Cell]) -> u8 {
        let l = |c: &ascii::Cell| ((c.color[0] as u32 * 2 + c.color[1] as u32 * 7 + c.color[2] as u32) / 10) as u8;
        let mut v: Vec<u8> = cells.iter().filter(|c| c.ch != ' ').map(l).collect();
        v.sort_unstable();
        if v.is_empty() { 0 } else { v[v.len() * 95 / 100] - v[v.len() * 5 / 100] }
    }

    #[test]
    fn lead_keeps_dark_and_flat_stills_as_readable_as_well_exposed_ones() {
        let read = |img: &RgbaImage| {
            let (_, _, grid) = ascii::convert(img, &lead());
            let inked = grid.iter().filter(|c| c.ch != ' ').count() as f32 / grid.len() as f32;
            (inked, luma_spread(&grid))
        };
        let (inked, spread) = read(&still(0.0, 1.0));
        assert!(inked > 0.5 && spread > 120, "normal: {inked:.2} inked, spread {spread}");
        for (name, img) in [("dark", still(0.0, 0.22)), ("flat", still(0.4, 0.6))] {
            let (i, s) = read(&img);
            assert!((i - inked).abs() < 0.1, "{name}: {i:.2} inked vs {inked:.2}");
            assert!(s as f32 > spread as f32 * 0.8, "{name}: spread {s} vs {spread}");
        }
    }

    #[test]
    fn alternatives_lead_with_the_opening_look_and_render_visibly_different_stills() {
        let alts = alternatives();
        assert!(alts[0].1 == lead());
        let img = still(0.0, 1.0);
        // A common density, so only the treatment differs.
        let grids: Vec<_> = alts.iter().map(|(_, s)| { let mut s = *s; s.cols = 48; ascii::convert(&img, &s).2 }).collect();
        for (i, (name, _)) in alts.iter().enumerate() {
            for j in i + 1..alts.len() {
                let (sa, sb) = (&grids[i], &grids[j]);
                // Characters are taller than cells, so a grid of another
                // shape is a different mark outright.
                let differ = if sa.len() != sb.len() { 1.0 } else {
                    sa.iter().zip(sb).filter(|(x, y)| {
                        x.ch != y.ch || x.color.iter().zip(y.color).any(|(p, q)| p.abs_diff(q) > 24)
                    }).count() as f32 / sa.len() as f32
                };
                assert!(differ > 0.5, "{name} vs {}: {differ:.2}", alts[j].0);
            }
        }
    }
}
