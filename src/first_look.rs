//! What a freshly opened still shows before anyone touches a control, and the
//! few contrasting treatments offered right under it.

use crate::ascii::{Look, Preset, Settings};

/// The opening treatment: block glyphs in the still's own colour, shaded by
/// glyph density, at enough columns to keep faces and horizons legible. Auto
/// levels stretch each still to its own range, so dark and flat photos open
/// as readable as well-exposed ones without a tone pass of their own.
pub fn lead() -> Settings {
    let mut s = Settings::default();
    Look::Blocks.apply(&mut s);
    s.shade_cells = true;
    s.auto_levels = true;
    s.cols = 140;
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
/// halftone, blue duotone. All Cells, so one sampling serves every card.
pub fn alternatives() -> [(&'static str, Settings); 5] {
    [
        ("Colour", lead()),
        ("Spectrum", spectrum()),
        ("Stipple", Preset::StipplePortrait.settings()),
        ("Newsprint", Preset::Newsprint.settings()),
        ("Blueprint", Preset::Blueprint.settings()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ascii::{self, Mark};
    use crate::io;
    use image::{imageops, Rgba, RgbaImage};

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
        for (i, (name, s)) in alts.iter().enumerate() {
            assert!(s.mark == Mark::Cells, "{name} must share the strip's sampling");
            for j in i + 1..alts.len() {
                let (sa, sb) = (&grids[i], &grids[j]);
                let differ = sa.iter().zip(sb).filter(|(x, y)| {
                    x.ch != y.ch || x.color.iter().zip(y.color).any(|(p, q)| p.abs_diff(q) > 24)
                }).count() as f32 / sa.len() as f32;
                assert!(differ > 0.5, "{name} vs {}: {differ:.2}", alts[j].0);
            }
        }
    }

    /// Renders the shipped lead and alternatives, plus the old opening look,
    /// for every still in `FIRST_LOOK_SOURCES` into one contact sheet per
    /// still in `FIRST_LOOK_OUT`, through the PNG export path.
    #[test]
    #[ignore]
    fn render_contact_sheets() {
        let (Ok(src), Ok(out)) = (std::env::var("FIRST_LOOK_SOURCES"), std::env::var("FIRST_LOOK_OUT")) else {
            return;
        };
        let mut old = Settings::default();
        Look::Visor.apply(&mut old);
        let mut candidates: Vec<(&str, Settings)> = vec![("old default", old)];
        candidates.extend(alternatives());
        let mut entries: Vec<_> = std::fs::read_dir(&src).unwrap().flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            let img = ascii::working_copy(io::load_path(&path).unwrap());
            let tile_w = 420u32;
            let tiles: Vec<RgbaImage> = candidates
                .iter()
                .map(|(_, s)| {
                    let (c, r, g) = ascii::convert(&img, s);
                    let m = io::mosaic_rgba(c, r, &g, s.mark);
                    let h = (m.height() as f32 * tile_w as f32 / m.width() as f32) as u32;
                    imageops::resize(&m, tile_w, h, imageops::FilterType::Triangle)
                })
                .collect();
            let per_row = 3u32;
            let th = tiles.iter().map(|t| t.height()).max().unwrap();
            let rows = (tiles.len() as u32).div_ceil(per_row);
            let mut sheet = RgbaImage::from_pixel(per_row * (tile_w + 8), rows * (th + 8), Rgba([40, 40, 40, 255]));
            for (i, t) in tiles.iter().enumerate() {
                let (x, y) = ((i as u32 % per_row) * (tile_w + 8), (i as u32 / per_row) * (th + 8));
                imageops::overlay(&mut sheet, t, x as i64, y as i64);
            }
            let name = path.file_stem().unwrap().to_string_lossy();
            sheet.save(format!("{out}/{name}.png")).unwrap();
            // Full-size lead export too: what Save PNG writes without a touch.
            let (c, r, g) = ascii::convert(&img, &lead());
            std::fs::write(format!("{out}/{name}-lead.png"), io::to_png(c, r, &g, Mark::Cells).unwrap()).unwrap();
        }
        println!("{}", candidates.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(" | "));
    }
}
