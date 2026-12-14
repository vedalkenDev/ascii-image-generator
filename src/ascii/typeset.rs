//! Default website screens. Explicit character and dither controls use the regular renderer.
use super::{Charset, ColorKind, Dither, Look, Mark, Samples, Settings};
use crate::style::Style;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Screen {
    Type,
    Newsprint,
    Scan,
}

impl Screen {
    pub(super) fn select(grid: &Samples, s: &Settings) -> Option<Self> {
        if !grid.web || s.custom_ramp.is_some() || s.directional || s.dither != Dither::Default {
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
        match (self, s.color_kind) {
            (Self::Newsprint, ColorKind::Visor) => Some([32, 45, 208]),
            (Self::Newsprint | Self::Scan, _) => Some([0; 3]),
            _ => None,
        }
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
            (Self::Newsprint, ColorKind::Visor) if s.spectrum_mix == 0.0
                && s.spectrum_shift == 0.0 && s.spectrum_range == 1.0 => Some([255; 3]),
            (Self::Scan, ColorKind::Cream) if s.filter_strength == 0.0 => Some([255; 3]),
            _ => None,
        }
    }

    pub(super) fn glyph(self, x: u32, y: u32, tone: f32) -> char {
        let ink = match self {
            Self::Type => {
                const RAMP: &[u8] = b" .:~!?7JY5PGB#&";
                let density = ((tone - 0.045) / 0.955).clamp(0., 1.).powf(0.85);
                return RAMP[(density * (RAMP.len() - 1) as f32).round() as usize] as char;
            }
            Self::Newsprint => {
                // Build the 8×8 Bayer rank from the low three bits of each coordinate.
                let mut rank = 0;
                for bit in [1, 2, 4] {
                    let horizontal = if x & bit != 0 { 2 } else { 0 };
                    let vertical = if y & bit != 0 { 3 } else { 0 };
                    rank = 4 * rank + (horizontal ^ vertical);
                }
                (tone - 0.18) / 0.68 > (rank as f32 + 0.5) / 64.
            }
            Self::Scan => {
                // Join dashes into continuous lines only at the brightest highlights.
                y % 2 == 0 && tone > [0.22, 0.34, 0.50, 0.72][x as usize % 4]
            }
        };
        if ink {
            '█'
        } else {
            ' '
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ascii::{automatic_style, convert_samples, recolour, sample_grid};
    use image::{Rgba, RgbaImage};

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
        assert!(row.windows(2).any(|w| w[0].ch == w[1].ch && w[0].ch != ' ' && w[0].color != w[1].color));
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
        assert_eq!(ramp.into_iter().collect::<String>(), " .:~!?7JY5PGB#&");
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
