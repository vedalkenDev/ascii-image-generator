//! Default website screens. Explicit character and dither controls use the regular renderer.
use super::{
    lerp_u8, spectrum_position, web_palette, Charset, ColorKind, Dither, Look, Mark,
    Settings,
};
use crate::style::Style;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Screen {
    Type,
    Newsprint,
    Scan,
}

impl Screen {
    pub(super) fn select(web: bool, s: &Settings) -> Option<Self> {
        if !web || s.custom_ramp.is_some() || s.directional || s.dither != Dither::Default {
            return None;
        }
        match (s.look, s.mark, s.charset) {
            (Look::Ansi, Mark::Chars, Charset::Alphanumeric) => Some(Self::Type),
            (Look::Dither, Mark::Cells, Charset::Blocks) => Some(Self::Newsprint),
            (Look::Scan, Mark::Cells, Charset::Blocks) => Some(Self::Scan),
            _ => None,
        }
    }

    pub(super) fn paper(self, s: &Settings) -> Option<[u8; 3]> {
        if self == Self::Type {
            return None;
        }
        let Some([dark, ink, _]) = web_palette(s.color_kind) else {
            return Some([0; 3]);
        };
        Some(match s.color_kind {
            ColorKind::Visor => {
                let cobalt = [32, 45, 208];
                let offset = spectrum_position(s, 0.25) - 0.25;
                if offset < 0.0 {
                    lerp_u8(cobalt, dark, -4.0 * offset)
                } else {
                    lerp_u8(cobalt, ink, offset / 0.75)
                }
            }
            ColorKind::Cream => [0; 3],
            _ => dark,
        })
    }

    pub(super) fn ink(self, s: &Settings) -> Option<[u8; 3]> {
        let default_duo = |style: Style| {
            let preset = style.settings(s.cols);
            s.duo_ink == preset.duo_ink && s.duo_paper == preset.duo_paper
        };
        match (self, s.color_kind) {
            (Self::Type, ColorKind::Source) if s.adaptive && s.color => Some([255; 3]),
            (Self::Type, ColorKind::Duo) if default_duo(Style::Terminal) => Some([50, 255, 111]),
            (Self::Newsprint, ColorKind::Duo) if default_duo(Style::Newsprint) => {
                Some([255, 248, 228])
            }
            (Self::Newsprint | Self::Scan, kind) => {
                let [_, ink, bright] = web_palette(kind)?;
                Some(match kind {
                    ColorKind::Visor => lerp_u8(bright, ink, 1.0 - spectrum_position(s, 1.0)),
                    ColorKind::Cream => lerp_u8([255; 3], bright, s.filter_strength.sqrt()),
                    _ => lerp_u8(ink, bright, 0.24 * (1.0 - s.filter_strength)),
                })
            }
            _ => None,
        }
    }

    const LETTERS: &[u8; 15] = b" .:~!?J7Y5PG#&B";

    fn position(tone: f32) -> f32 {
        ((tone - 0.045) / 0.955).clamp(0., 1.).powf(0.85) * (Self::LETTERS.len() - 1) as f32
    }

    // At high detail only the letter matters. A bin is safe to reuse if
    // its endpoints agree. Resolve the few straddling bins at full precision.
    pub(super) fn solid_letter(tone: f32) -> char {
        static BINS: std::sync::OnceLock<[u8; 1024]> = std::sync::OnceLock::new();
        let bins = BINS.get_or_init(|| std::array::from_fn(|i| {
            let lo = Self::position(i as f32 / 1024.).round() as usize;
            let hi = Self::position((i + 1) as f32 / 1024.).round() as usize;
            if lo == hi { Self::LETTERS[lo] } else { 0 }
        }));
        match bins[((tone * 1024.) as usize).min(1023)] {
            0 => Self::LETTERS[Self::position(tone).round() as usize] as char,
            ch => ch as char,
        }
    }

    // A large jump in ink area (notably Y to 5) can draw a false contour
    // across a smooth slope. Ease into the new weight at the glyph boundary.
    fn letter(tone: f32) -> (char, f32) {
        // Summed alpha in pixels at 160 px, Noto Sans Mono Regular.
        const AREA: [f32; 15] = [
            0., 358., 711., 922., 1578., 2089., 2104., 2471., 2496., 3256., 3404., 3760., 3927.,
            4209., 4370.,
        ];
        let position = Self::position(tone);
        let i = position.round() as usize;
        let lo = position.floor() as usize;
        let hi = position.ceil() as usize;
        let coverage = AREA[lo] + (AREA[hi] - AREA[lo]) * position.fract();
        (Self::LETTERS[i] as char, coverage / AREA[i].max(1.))
    }

    pub(super) fn glyph(self, x: u32, y: u32, tone: f32) -> (char, f32) {
        let ink = match self {
            Self::Type => return Self::letter(tone),
            Self::Newsprint => {
                // Build the 8×8 Bayer rank from the low three bits of each coordinate.
                let mut rank = 0;
                for bit in [1, 2, 4] {
                    let horizontal = if x & bit != 0 { 2 } else { 0 };
                    let vertical = if y & bit != 0 { 3 } else { 0 };
                    rank = 4 * rank + (horizontal ^ vertical);
                }
                (tone - 0.18) / 0.70 > (rank as f32 + 0.5) / 64.
            }
            Self::Scan => {
                // Join dashes into continuous lines only at the brightest highlights.
                const DASH: [f32; 8] = [0.26, 0.38, 0.54, 0.76, 0.32, 0.46, 0.64, 0.88];
                y % 2 == 0 && tone > DASH[((x + y) % 8) as usize]
            }
        };
        (if ink { '█' } else { ' ' }, 1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ascii::{automatic_style, convert_samples, recolour, sample_grid};
    use image::{Rgba, RgbaImage};

    #[test]
    fn high_detail_letters_agree_at_every_rounding_boundary() {
        for i in 1..1024 {
            let cut = i as f32 / 1024.;
            for tone in [cut.next_down(), cut, cut.next_up()] {
                assert_eq!(Screen::solid_letter(tone), Screen::letter(tone).0);
            }
        }
        for i in 0..=65535 {
            let tone = i as f32 / 65535.;
            assert_eq!(Screen::solid_letter(tone), Screen::letter(tone).0);
        }
    }

    #[test]
    fn print_palettes_keep_one_ink_and_one_ground_across_a_ramp() {
        let img = RgbaImage::from_fn(64, 16, |x, _| {
            let v = (x * 4) as u8;
            Rgba([v, v, v, 255])
        });
        for style in [Style::Newsprint, Style::Scan] {
            let mut s = style.settings(64);
            let grid = sample_grid(&img, &s, true);
            let original = convert_samples(&grid, &s).2;
            let mut pairs = std::collections::HashSet::new();
            for kind in [
                ColorKind::Amber,
                ColorKind::Coral,
                ColorKind::Teal,
                ColorKind::Sage,
                ColorKind::Visor,
                ColorKind::Cream,
            ] {
                s.color_kind = kind;
                let cells = convert_samples(&grid, &s).2;
                let ink = cells.iter().find(|c| c.ch == '█').unwrap().color;
                let paper = cells[0].paper.unwrap();
                assert!(pairs.insert((ink, paper)), "{kind:?}");
                assert_ne!(ink, paper);
                assert!(cells.iter().zip(&original).all(|(c, old)| c.ch == old.ch
                    && c.paper == Some(paper)
                    && (c.ch == ' ' || c.color == ink)));
            }
        }
    }

    #[test]
    fn first_palette_tick_keeps_the_print_colours_close() {
        let img = RgbaImage::from_pixel(16, 16, Rgba([160, 160, 160, 255]));
        for (style, kind, paper) in [
            (Style::Newsprint, ColorKind::Visor, [32, 45, 208]),
            (Style::Scan, ColorKind::Cream, [0; 3]),
        ] {
            let mut s = style.settings(16);
            s.color_kind = kind;
            let grid = sample_grid(&img, &s, true);
            let before = convert_samples(&grid, &s).2;
            if kind == ColorKind::Visor {
                s.spectrum_shift = -0.01;
            } else {
                s.filter_strength = 0.01;
            }
            let after = convert_samples(&grid, &s).2;
            let i = before.iter().position(|c| c.ch == '█').unwrap();
            assert_eq!(before[i].color, [255; 3]);
            assert_eq!(before[i].paper, Some(paper));
            assert_ne!(after[i].color, before[i].color);
            assert!(after[i].color.iter().all(|&v| v >= 250));
            assert!(after[i]
                .paper
                .unwrap()
                .iter()
                .zip(paper)
                .all(|(&a, b)| a.abs_diff(b) <= 6));
        }
    }

    #[test]
    fn bright_fields_leave_gaps_until_the_highlights_join() {
        for style in [Style::Newsprint, Style::Scan] {
            let mut s = style.settings(16);
            s.auto_levels = false;
            let coverage = |v| {
                let img = RgbaImage::from_pixel(16, 16, Rgba([v, v, v, 255]));
                let cells = convert_samples(&sample_grid(&img, &s, true), &s).2;
                cells.iter().filter(|c| c.ch == '█').count()
            };
            assert!(coverage(185) < coverage(210));
            assert!(coverage(210) < coverage(255));
        }
    }

    #[test]
    fn scan_mixes_the_colour_of_the_skipped_highlight() {
        let img = RgbaImage::from_fn(16, 16, |_, y| {
            if y == 5 {
                Rgba([224, 255, 128, 255])
            } else {
                Rgba([0, 0, 0, 255])
            }
        });
        let mut s = Style::Scan.settings(16);
        s.auto_levels = false;
        s.color_kind = ColorKind::Visor;
        s.spectrum_mix = 1.0;
        let cells = convert_samples(&sample_grid(&img, &s, true), &s).2;
        assert!(cells[64..80]
            .iter()
            .all(|c| c.ch == '█' && c.color == [224, 255, 128]));
        assert!(cells[80..96].iter().all(|c| c.ch == ' '));
    }

    #[test]
    fn automatic_metering_preserves_the_source_hue_for_spectrum_mix() {
        let img = RgbaImage::from_fn(128, 64, |x, _| Rgba([x as u8 * 2, 32, 8, 255]));
        let mut s = automatic_style(64).1;
        s.color_kind = ColorKind::Visor;
        s.spectrum_mix = 1.0;
        let grid = sample_grid(&img, &s, true);
        let cells = convert_samples(&grid, &s).2;
        let [red, green, blue] = cells[56].color;
        assert!(red > green && green > blue);
    }

    #[test]
    fn a_smooth_tone_crossing_from_y_to_five_has_no_ink_jump() {
        let mut previous: Option<(char, f32)> = None;
        for i in 0..=1000 {
            let (glyph, balance) = Screen::letter(i as f32 / 1000.);
            if let Some(('Y', weight)) = previous {
                if glyph == '5' {
                    let jump = (3256.0_f32 * balance - 2496.0_f32 * weight).abs();
                    assert!(jump < 20.0);
                    return;
                }
            }
            previous = Some((glyph, balance));
        }
        panic!("missing glyph transition");
    }

    #[test]
    fn flat_tones_repeat_aligned_letters_in_one_ink() {
        let img = RgbaImage::from_pixel(80, 48, Rgba([128, 128, 128, 255]));
        for s in [automatic_style(32).1, Style::Terminal.settings(32)] {
            let grid = sample_grid(&img, &s, true);
            let cells = convert_samples(&grid, &s).2;
            let ink = cells[0].color;
            if s.adaptive {
                assert!(ink[0] > 0 && ink[0] < 255 && ink == [ink[0]; 3]);
            } else {
                assert_eq!(ink, [50, 255, 111]);
            }
            assert_ne!(cells[0].ch, ' ');
            assert!(cells
                .iter()
                .all(|c| c.ch == cells[0].ch && c.color == ink && c.paper.is_none()));
        }
    }

    #[test]
    fn automatic_letters_keep_tone_within_a_character_band() {
        let img = RgbaImage::from_fn(256, 8, |x, _| Rgba([x as u8, x as u8, x as u8, 255]));
        let s = automatic_style(256).1;
        let grid = sample_grid(&img, &s, true);
        let cells = convert_samples(&grid, &s).2;
        let row = &cells[..256];
        assert!(row.windows(2).all(|w| w[0].color[0] <= w[1].color[0]));
        assert!(row
            .windows(2)
            .any(|w| w[0].ch == w[1].ch && w[0].ch != ' ' && w[0].color != w[1].color));
        assert!(row[60].color[0] < 70 && row[180].color[0] > 220);
    }

    #[test]
    fn terminal_ramp_is_monotone_and_keeps_the_shadow_blank() {
        let img = RgbaImage::from_fn(256, 8, |x, _| Rgba([x as u8, x as u8, x as u8, 255]));
        let s = Style::Terminal.settings(256);
        let grid = sample_grid(&img, &s, true);
        let cells = convert_samples(&grid, &s).2;
        let mut ramp: Vec<_> = cells[..256].iter().map(|c| c.ch).collect();
        assert!(ramp[..12].iter().all(|&ch| ch == ' '));
        ramp.dedup();
        assert_eq!(ramp.into_iter().collect::<String>(), " .:~!?J7Y5PG#&B");
    }

    #[test]
    fn palette_edits_change_the_ink_without_changing_the_screen() {
        let img = RgbaImage::from_fn(64, 32, |x, _| Rgba([(4 * x) as u8, 128, 128, 255]));
        for s in [
            automatic_style(32).1,
            Style::Terminal.settings(32),
            Style::Newsprint.settings(32),
            Style::Scan.settings(32),
        ] {
            let grid = sample_grid(&img, &s, true);
            let cells = convert_samples(&grid, &s).2;
            let mut edited = s;
            edited.color_kind = ColorKind::Gradient;
            edited.gradient = [[99, 25, 88]; 3];
            assert!(recolour(&grid, &s, &edited, &cells).is_none());
            let changed = convert_samples(&grid, &edited).2;
            assert!(cells
                .iter()
                .zip(&changed)
                .all(|(a, b)| a.ch == b.ch && b.color == [99, 25, 88]));
            assert!(recolour(&grid, &edited, &s, &changed).is_none());
        }
    }
}
