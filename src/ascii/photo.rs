use super::{luma, neighbours, sample_tone, Charset, Mark, RgbaImage, Samples, Settings, Tone};

// In units of 1/cols by 1/rows, each output cell has exactly width*height
// area. Adjacent cells split boundary pixels without rounding either edge.
pub(super) fn area_samples(
    img: &RgbaImage, cols: u32, rows: u32, measure: bool,
) -> (Vec<[f32; 3]>, Option<Vec<[u8; 16]>>) {
    let (w, h) = (img.width() as u64, img.height() as u64);
    let (cols, rows) = (cols as u64, rows as u64);
    let len = (cols * rows) as usize;
    let mut rgb = Vec::with_capacity(len);
    let mut contours = measure.then(|| Vec::with_capacity(len));
    let scale = 1.0 / (w as f32 * h as f32 * 255.0 * 255.0);
    let area = |cx: u64, cy: u64, nx: u64, ny: u64| {
        let (top, bottom) = (cy * h, (cy + 1) * h);
        let (left, right) = (cx * w, (cx + 1) * w);
        let mut sum = [0u64; 3];
        for y in top / ny..bottom.div_ceil(ny) {
            let dy = bottom.min((y + 1) * ny) - top.max(y * ny);
            for x in left / nx..right.div_ceil(nx) {
                let dx = right.min((x + 1) * nx) - left.max(x * nx);
                let p = img.get_pixel(x as u32, y as u32);
                let weight = dx * dy * p[3] as u64;
                for c in 0..3 {
                    sum[c] += p[c] as u64 * weight;
                }
            }
        }
        sum
    };
    for cy in 0..rows {
        for cx in 0..cols {
            // Integrate the same footprints as the font templates. A point
            // sample can entirely miss a thin line or alias fabric into one.
            let sum = if let Some(patches) = &mut contours {
                let mut total = [0u64; 3];
                patches.push(std::array::from_fn(|i| {
                    let sub = area(4 * cx + i as u64 % 4, 4 * cy + i as u64 / 4, 4 * cols, 4 * rows);
                    for c in 0..3 {
                        total[c] += sub[c];
                    }
                    (luma(sub.map(|v| v as f32 * scale)) * 255.).round() as u8
                }));
                // The finer coordinate system multiplies both axes by four.
                total.map(|v| v / 16)
            } else {
                area(cx, cy, cols, rows)
            };
            rgb.push(sum.map(|v| v as f32 * scale));
        }
    }
    (rgb, contours)
}

// Approximate increasing ink area in the bundled Noto Sans Mono face.
// Keep punctuation sparse at the toe and reserve # for the brightest band.
pub(super) fn ink_ramp(charset: Charset) -> &'static [char] {
    match charset {
        Charset::Alphanumeric => &[
            ' ', ' ', '.', '`', '\'', '-', ':', '~', '"', ';', '_', '!', '+', '^', '*', '|', '(',
            ')', 'J', '?', 'c', 'L', 'v', 'Y', '1', 'z', 't', 'i', 'r', 'x', 'C', 'l', 'I', 'f',
            'j', 'Z', 'n', 'u', 'o', 'X', 'a', 'k', 'h', 'U', 'w', 'b', 'm', 'O', 'p', 'd', 'q',
            '$', '8', '#', '%', '&', 'Q', 'B', 'W', '0', 'M', '@',
        ],
        Charset::Punctuation => &[' ', '.', '-', ':', ',', ';', '!', '+', '*', '=', '?', '#'],
        Charset::Blocks => charset.ramp(),
    }
}

pub(super) fn prepare(
    samples: &Samples,
    s: &Settings,
    (low, high): (f32, f32),
    values: &mut Vec<Tone>,
) {
    let span = high - low;
    // Limit gain on narrow histograms so sensor noise cannot fill the ramp.
    let strength = ((span - 8.0 / 255.0) / 0.22).clamp(0.0, 1.0);
    // A narrow dark scene should keep its low key. Leave headroom beyond
    // the metered white point for light sources and specular reflections.
    let adaptive = s.adaptive && s.mark == Mark::Chars;
    let gain = if adaptive {
        span.recip().min(1.0 + 3.0 * high)
    } else {
        span.recip().min(4.0)
    };
    let black = low.min(1.0 - gain.recip());
    values.extend(samples.rgb.iter().map(|rgb| {
        let rgb = rgb.map(|v| {
            let mapped = ((v - black) * gain).clamp(0.0, 1.0);
            let blend = if adaptive { strength * 0.96 } else { strength };
            v + blend * (mapped - v)
        });
        (rgb, luma(rgb))
    }));

    // Leave luminance intact until every cell has read its neighbours.
    // Spectrum already maps midtones to bright hues. Lifting them again
    // collapses the colour difference between faces and highlights.
    let recovery = match (s.mark, s.look) {
        (Mark::Chars, _) => 0.8,
        (_, super::Look::Visor) => 0.0,
        _ => 0.32,
    };
    for i in 0..values.len() {
        let (rgb, y) = values[i];
        let around = neighbours(values, i, samples.cols as usize);
        let mut residual = 0.0;
        for n in around {
            let d = y - n;
            // Suppress both grain and cross-silhouette halos.
            residual += d * (1.0 - d.abs() * 2.5).max(0.0);
        }
        let detail = (residual.abs() * 0.25 - 0.012).clamp(0.0, 0.07) * residual.signum();
        // Glyph coverage compounds the palette's falloff in the shadows.
        let lift = recovery * (1.0 - y);
        let peak = rgb.into_iter().fold(0.0, f32::max);
        let toe = (peak / 0.06).min(1.0);
        let factor = 1.0 + strength * (toe * (1.0 + lift + detail / y.max(0.08)) - 1.0);
        values[i].0 = rgb.map(|v| {
            let light = v * factor;
            if adaptive && light > 0.84 {
                // Ease the top 16% into white. Retain a small contribution
                // from the original channel even above the metered ceiling.
                0.84 + 0.16 * ((light - 0.84) / 0.16).tanh() * (0.85 + 0.15 * v)
            } else {
                light.min(1.0)
            }
        });
    }
    for (i, tone) in values.iter_mut().enumerate() {
        *tone = sample_tone(tone.0, s, None, i);
    }
}

#[cfg(test)]
mod tests {
    use crate::ascii::{
        convert_samples, recolour, sample_grid, Cell, ColorKind, GlyphRamp, Settings,
    };
    use crate::style::Style;
    use image::{Rgba, RgbaImage};

    fn grey(v: u8) -> Rgba<u8> {
        Rgba([v, v, v, 255])
    }

    fn web(img: &RgbaImage, s: &Settings) -> Vec<Cell> {
        convert_samples(&sample_grid(img, s, true), s).2
    }

    #[test]
    fn terminal_uses_tone_and_amber_follows_equal_tone_diagonals() {
        let image = RgbaImage::from_fn(64, 64, |x, y| {
            let col = if x < 32 { 3 - x % 4 } else { x % 4 };
            grey(if col == (y / 2) % 4 { 255 } else { 0 })
        });
        for style in [Style::Terminal, Style::AmberCrt] {
            let mut s = style.settings(16);
            let grid = sample_grid(&image, &s, true);
            let cells = convert_samples(&grid, &s).2;
            assert_eq!(grid.rgb[3], grid.rgb[12]);
            if style == Style::Terminal {
                assert_eq!(cells[3].ch, cells[12].ch);
                assert_ne!(cells[3].ch, ' ');
            } else {
                assert_eq!((cells[3].ch, cells[12].ch), ('/', '\\'));
            }
            s.custom_ramp = GlyphRamp::parse("AB");
            assert!(convert_samples(&grid, &s).2.iter().all(|c| c.ch == 'A'));
            s.custom_ramp = None;
            s.dither = crate::ascii::Dither::Off;
            let fixed = convert_samples(&grid, &s).2;
            assert_eq!(fixed[3].ch, fixed[12].ch);
            let native = sample_grid(&image, &style.settings(16), false);
            assert!(native.contours.is_none());
            let fixed = convert_samples(&native, &style.settings(16)).2;
            assert_eq!(fixed[3].ch, fixed[12].ch);
        }
    }

    #[test]
    fn subcell_integration_preserves_colour_and_rejects_aliased_stripes() {
        let image = RgbaImage::from_fn(137, 97, |x, y| {
            Rgba([x as u8, y as u8, 120, ((x + 5*y) % 256) as u8])
        });
        let coarse = super::area_samples(&image, 16, 8, false);
        let measured = super::area_samples(&image, 16, 8, true);
        assert_eq!(coarse.0, measured.0);
        let stripes = RgbaImage::from_fn(128, 64, |x, _| grey(if x % 2 == 0 { 255 } else { 0 }));
        let (_, patches) = super::area_samples(&stripes, 16, 8, true);
        assert!(patches.unwrap().iter().all(|p| p.iter().all(|&v| v == p[0])));
    }

    #[test]
    fn selected_terminal_preserves_an_isolated_glint_on_a_quiet_field() {
        let s = Style::Terminal.settings(16);
        let mut image = RgbaImage::from_pixel(64, 64, grey(11));
        // The bright region establishes a subject, away from the glint.
        for y in 16..48 {
            for x in 32..48 {
                image.put_pixel(x, y, grey(180));
            }
        }
        for y in 24..26 {
            image.put_pixel(12, y, grey(255));
        }
        let cells = web(&image, &s);
        assert_eq!(cells[0].ch, ' ');
        assert_ne!(cells[3 * 16 + 3].ch, ' ');
        assert_ne!(cells[3 * 16 + 8].ch, ' ');
    }

    #[test]
    fn adaptive_metering_separates_highlights_and_keeps_dark_scenes_dark() {
        let (_, mut s) = crate::ascii::automatic_style(64);
        // Read metering through a linear palette, independent of the default fixed ink.
        s.color_kind = ColorKind::Gradient;
        s.gradient = [[0; 3], [128; 3], [255; 3]];
        let image = |levels: [u8; 4]| RgbaImage::from_fn(256,128, |x,_| grey(levels[(x/64) as usize]));
        let bright = web(&image([20,110,218,250]), &s);
        assert!(bright[40].color[0] < bright[56].color[0]);
        let dim = web(&image([5,18,38,56]), &s);
        assert!(dim[56].color[0] < 180);
        assert!(dim[40].color[0] < dim[56].color[0]);
    }

    #[test]
    fn fine_stripes_keep_their_average_at_every_phase() {
        let mut s = Style::Colour.settings(16);
        s.auto_levels = false;
        s.shade_cells = false;
        for phase in 0..4 {
            let img =
                RgbaImage::from_fn(256, 32, |x, _| grey(if x % 4 == phase { 255 } else { 0 }));
            assert!(web(&img, &s).iter().all(|c| c.color == [64; 3]));
        }
    }

    #[test]
    fn shared_pixels_split_premultiplied_colour_across_cells() {
        let mut s = Style::Colour.settings(16);
        s.auto_levels = false;
        s.shade_cells = false;
        let img = RgbaImage::from_fn(24, 3, |x, _| match x % 3 {
            0 => Rgba([255, 0, 0, 255]),
            1 => Rgba([0, 255, 0, 128]),
            _ => Rgba([0, 0, 255, 0]),
        });
        for pair in web(&img, &s).chunks_exact(2) {
            assert_eq!(pair[0].color, [170, 43, 0]);
            assert_eq!(pair[1].color, [0, 43, 0]);
        }
    }

    #[test]
    fn shadow_features_gain_contrast_without_background_speckles_or_rings() {
        let s = Style::Terminal.settings(32);
        let img = RgbaImage::from_fn(32, 16, |x, _| {
            grey(match x {
                0..=7 => (x % 4) as u8,
                14 => 40,
                8..=23 => 68,
                _ => 255,
            })
        });
        let cells = web(&img, &s);
        for row in cells.chunks_exact(32) {
            assert!(row[..8].iter().all(|c| c.ch == ' '));
            assert_eq!(row[23].color, row[20].color);
            assert_eq!(row[24].color, row[31].color);
            assert_ne!(row[14].ch, ' ');
            assert_ne!(row[14].ch, row[20].ch);
            assert_eq!(row[20].color, row[14].color);
        }
    }

    #[test]
    fn flat_noise_does_not_stretch_and_a_smooth_ramp_stays_monotone() {
        let mut s = Style::Colour.settings(64);
        s.shade_cells = false;
        let noise = RgbaImage::from_fn(64, 8, |x, y| grey(80 + ((x + y) % 5) as u8));
        assert!(web(&noise, &s)
            .iter()
            .all(|c| (80..=84).contains(&c.color[0])));
        let ramp = RgbaImage::from_fn(64, 8, |x, _| grey((x * 4) as u8));
        let cells = web(&ramp, &s);
        assert!(cells[..64]
            .windows(2)
            .all(|pair| pair[0].color[0] <= pair[1].color[0]));
    }

    #[test]
    fn spectrum_keeps_the_midpoint_when_switching_from_colour() {
        let img = RgbaImage::from_fn(32, 8, |x, _| {
            grey(match x {
                0..=7 => 0,
                8..=23 => 128,
                _ => 255,
            })
        });
        let s = Style::Spectrum.settings(32);
        let grid = sample_grid(&img, &s, true);
        let _ = convert_samples(&grid, &Style::Colour.settings(32));
        let middle = grid.tones(&s)[14].1;
        assert!((middle - 128.0 / 255.0).abs() < 0.001);
    }

    #[test]
    fn amber_keeps_a_dark_subject_distinct_from_empty_space_and_highlights() {
        let s = Style::AmberCrt.settings(32);
        let img = RgbaImage::from_fn(32, 8, |x, _| {
            grey(match x {
                0..=7 => 0,
                8..=15 => 24,
                16..=23 => 48,
                _ => 192,
            })
        });
        let row = web(&img, &s);
        assert_eq!(row[3].ch, ' ');
        assert_ne!(row[12].ch, ' ');
        assert_ne!(row[12].ch, row[20].ch);
        assert_eq!(row[28].ch, '#');
        assert!(row[12].color[0] > 55);
        assert!(row[20].color[0] > row[12].color[0]);
    }

    #[test]
    fn manual_ramp_and_gradient_survive_cached_auto_level_changes() {
        let img = RgbaImage::from_fn(16, 8, |x, _| grey((x * 17) as u8));
        let mut s = Style::AmberCrt.settings(16);
        let grid = sample_grid(&img, &s, true);
        let _ = convert_samples(&grid, &s);
        s.auto_levels = false;
        s.custom_ramp = GlyphRamp::parse("ZX");
        s.color_kind = ColorKind::Gradient;
        s.gradient = [[0; 3], [100; 3], [200; 3]];
        let cells = convert_samples(&grid, &s).2;
        assert_eq!(
            cells[..16].iter().map(|c| c.ch).collect::<String>(),
            "ZZZZZZZZXXXXXXXX"
        );
        assert_eq!(cells[6].color, [80; 3]);
        s.auto_levels = true;
        s.tone_gamma = 1.25;
        let adjusted = convert_samples(&grid, &s).2;
        assert!(adjusted[6].color[0] > 80);
        let mut next = s;
        next.gradient[1] = [120, 20, 50];
        let cached = recolour(&grid, &s, &next, &adjusted).unwrap();
        for (a, b) in cached.iter().zip(web(&img, &next)) {
            assert_eq!((a.ch, a.color), (b.ch, b.color));
        }
    }
}
