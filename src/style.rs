//! The named styles a still can take. Each is one algorithm with the mark,
//! palette and tone it reads best in, so choosing a style is one decision
//! instead of a preset, then a look, then a palette. Detail is not part of a
//! style: it is how finely the still is sampled, and stays where it was set.

use crate::ascii::{ColorKind, Look, Mark, Settings};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Colour,
    Spectrum,
    Terminal,
    AmberCrt,
    Newsprint,
    Hatch,
    Scan,
    Stipple,
}

impl Style {
    pub const ALL: [Style; 8] = [
        Style::Colour,
        Style::Spectrum,
        Style::Terminal,
        Style::AmberCrt,
        Style::Newsprint,
        Style::Hatch,
        Style::Scan,
        Style::Stipple,
    ];

    /// Every still opens in this one.
    pub const LEAD: Style = Style::Colour;

    pub fn name(self) -> &'static str {
        match self {
            Self::Colour => "Colour",
            Self::Spectrum => "Spectrum",
            Self::Terminal => "Terminal",
            Self::AmberCrt => "Amber CRT",
            Self::Newsprint => "Newsprint",
            Self::Hatch => "Hatch",
            Self::Scan => "Scan",
            Self::Stipple => "Stipple",
        }
    }

    /// A stable file and locator name.
    pub fn slug(self) -> &'static str {
        match self {
            Self::Colour => "colour",
            Self::Spectrum => "spectrum",
            Self::Terminal => "terminal",
            Self::AmberCrt => "amber-crt",
            Self::Newsprint => "newsprint",
            Self::Hatch => "hatch",
            Self::Scan => "scan",
            Self::Stipple => "stipple",
        }
    }

    /// One line on what the style does, shown under its name.
    pub fn note(self) -> &'static str {
        match self {
            Self::Colour => "Shaded blocks in the still's own colour",
            Self::Spectrum => "Tone mapped to a light spectrum",
            Self::Terminal => "Green characters on a dark screen",
            Self::AmberCrt => "Amber punctuation with phosphor glow",
            Self::Newsprint => "Ordered dither in paper tones",
            Self::Hatch => "Pen hatching in sage",
            Self::Scan if cfg!(target_arch = "wasm32") => "White dashes on black",
            Self::Scan => "Scanlines in teal",
            Self::Stipple => "Cream dots sized by tone",
        }
    }

    pub fn look(self) -> Look {
        match self {
            Self::Colour => Look::Blocks,
            Self::Spectrum => Look::Visor,
            Self::Terminal => Look::Ansi,
            Self::AmberCrt => Look::Crt,
            Self::Newsprint => Look::Dither,
            Self::Hatch => Look::Hatch,
            Self::Scan => Look::Scan,
            Self::Stipple => Look::Stipple,
        }
    }

    /// The style's own settings at `cols` columns. Everything else starts
    /// from the defaults, so nothing chosen earlier leaks in.
    pub fn settings(self, cols: u32) -> Settings {
        let mut s = Settings::default();
        self.look().apply(&mut s);
        // Auto levels stretch each still to its own range, so dark and flat
        // photos open as readable as well-exposed ones.
        s.auto_levels = true;
        match self {
            Self::Colour => s.shade_cells = true,
            Self::Terminal => {
                s.mark = Mark::Chars;
                s.color_kind = ColorKind::Duo;
                if cfg!(target_arch = "wasm32") {
                    s.duo_ink = [2, 12, 7];
                    s.duo_paper = [50, 255, 111];
                } else {
                    s.duo_ink = [0x0a, 0x3a, 0x1a];
                    s.duo_paper = [0x8c, 0xff, 0xa6];
                }
            }
            Self::Scan if cfg!(target_arch = "wasm32") => s.color_kind = ColorKind::Cream,
            Self::AmberCrt => s.mark = Mark::Chars,
            // Undrawn cells show the dark ground, which reads as the ink, so
            // drawn cells all take one paper tone and the Bayer screen sets
            // how much paper shows.
            Self::Newsprint => {
                s.color_kind = ColorKind::Duo;
                s.duo_ink = [0xd8, 0xd2, 0xc0];
                s.duo_paper = [0xee, 0xe9, 0xda];
            }
            _ => {}
        }
        s.cols = cols;
        s
    }

    /// The opening settings at the default detail.
    pub fn lead() -> Settings {
        Self::LEAD.settings(Settings::default().cols)
    }

    /// Whether `s` has been tuned away from this style.
    pub fn is_custom(self, s: &Settings) -> bool {
        self.settings(s.cols) != *s
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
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
            let (_, _, grid) = ascii::convert(img, &Style::lead());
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
    fn catalog_has_eight_styles_in_the_existing_order() {
        assert_eq!(Style::ALL.map(Style::slug), [
            "colour", "spectrum", "terminal", "amber-crt", "newsprint", "hatch", "scan", "stipple",
        ]);
        for look in Look::ALL {
            assert_eq!(Style::ALL.iter().filter(|s| s.look() == look).count(), 1, "{}", look.name());
        }
    }

    #[test]
    fn a_style_is_the_same_from_any_prior_state_and_keeps_only_detail() {
        for style in Style::ALL {
            let mut tuned = Style::Terminal.settings(222);
            tuned.invert = true;
            tuned.tone_gamma = 2.0;
            let s = style.settings(tuned.cols);
            assert_eq!(s.cols, 222, "{}", style.name());
            assert!(s == style.settings(222) && !style.is_custom(&s), "{}", style.name());
            assert!(!s.invert && s.tone_gamma == 1.0, "{} carries nothing from before", style.name());
        }
    }

    #[test]
    fn styles_render_visibly_different_stills() {
        let img = still(0.0, 1.0);
        // A common density, so only the treatment differs.
        let grids: Vec<_> = Style::ALL.iter().map(|s| ascii::convert(&img, &s.settings(48)).2).collect();
        for (i, a) in Style::ALL.iter().enumerate() {
            for (j, b) in Style::ALL.iter().enumerate().skip(i + 1) {
                let (sa, sb) = (&grids[i], &grids[j]);
                // Characters are taller than cells, so a grid of another
                // shape is a different mark outright.
                let differ = if sa.len() != sb.len() { 1.0 } else {
                    sa.iter().zip(sb).filter(|(x, y)| {
                        x.ch != y.ch || x.color.iter().zip(y.color).any(|(p, q)| p.abs_diff(q) > 24)
                    }).count() as f32 / sa.len() as f32
                };
                assert!(differ > 0.3, "{} vs {}: {differ:.2}", a.name(), b.name());
            }
        }
    }

    #[test]
    fn style_output_matches_its_name() {
        let ramp = RgbaImage::from_fn(320, 200, |x, _| {
            let v = (x * 255 / 319) as u8;
            Rgba([v, v, v, 255])
        });
        let cells = |style: Style, cols: u32| ascii::convert(&ramp, &style.settings(cols)).2;
        let inks = |cells: Vec<ascii::Cell>| cells.into_iter().filter(|c| c.ch != ' ').map(|c| c.color).collect::<Vec<_>>();

        let terminal = inks(cells(Style::Terminal, 100));
        assert!(!terminal.is_empty() && terminal.iter().all(|c| c[1] > c[0] && c[1] > c[2]));

        let amber = inks(cells(Style::AmberCrt, 100));
        assert!(!amber.is_empty() && amber.iter().all(|c| c[0] >= c[1] && c[1] >= c[2]));

        // Newsprint: drawn cells are paper, the ground between them the ink,
        // so a light tone shows more paper than a dark one.
        let cols = 160;
        let news = cells(Style::Newsprint, cols as u32);
        assert!(inks(news.clone()).iter().all(|c| c.iter().all(|&v| v >= 0xc0)));
        let paper_share = |band: std::ops::Range<usize>| {
            let band: Vec<_> = news.iter().enumerate().filter(|(i, _)| band.contains(&(i % cols))).collect();
            band.iter().filter(|(_, c)| c.ch != ' ').count() as f32 / band.len() as f32
        };
        assert!(paper_share(0..cols / 4) + 0.3 < paper_share(3 * cols / 4..cols));

        let stipple = cells(Style::Stipple, 160);
        assert!(stipple.iter().all(|c| c.ch == ' ' || (c.ch == ascii::STIPPLE_DOT && c.color == ascii::CREAM_RGB)));
    }

    #[test]
    fn slugs_are_unique_file_names() {
        for (i, a) in Style::ALL.iter().enumerate() {
            assert!(a.slug().chars().all(|c| c.is_ascii_lowercase() || c == '-'));
            assert!(Style::ALL[i + 1..].iter().all(|b| b.slug() != a.slug()));
        }
    }
}
