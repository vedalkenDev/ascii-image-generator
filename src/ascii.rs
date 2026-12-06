use image::RgbaImage;

pub const CHAR_ASPECT: f32 = 0.5;
/// Noto Sans Mono advance / em. Glyphs sized to cell height are wider than
/// a 1:2 cell, so high-col CHARS overlapped and moiré-hatched.
pub const MONO_ADVANCE: f32 = 0.6;
const VISOR_RAMP: [[u8; 3]; 6] = [
    [0x59, 0x2a, 0xa4],
    [0x42, 0x77, 0xa2],
    [0x3f, 0xb6, 0xaf],
    [0x93, 0x9e, 0x7a],
    [0xc1, 0x8d, 0x5d],
    [0xd9, 0x63, 0x50],
];
const CREAM_RGB: [u8; 3] = [0xf4, 0xf3, 0xe8];
const GROUND_RGB: [u8; 3] = [0x05, 0x05, 0x08];
const CHARCOAL_RGB: [u8; 3] = [0x24, 0x2a, 0x30];
const SAGE_RGB: [u8; 3] = [0x93, 0x9e, 0x7a];
const TEAL_RGB: [u8; 3] = [0x3f, 0xb6, 0xaf];
const CORAL_RGB: [u8; 3] = [0xd9, 0x63, 0x50];
const AMBER_RGB: [u8; 3] = [0xc1, 0x8d, 0x5d];
/// Stipple marks every inked cell with this glyph. Cell renderers draw it as
/// a square dot (see `inked_px`) instead of filling the cell.
pub const STIPPLE_DOT: char = '•';
/// Share of a cell's width and height a stipple dot covers. The gutter keeps
/// dense highlights reading as separate dots rather than a solid field.
const DOT_SPAN: f32 = 2.0 / 3.0;
const STIPPLE_SHADOW: f32 = 0.2;
/// Exponent on the tone above the shadow floor before diffusion. Below 1 it
/// lifts mid-tones, which a dot covering under half its cell otherwise leaves
/// too sparse to read as skin or sky.
const STIPPLE_LIFT: f32 = 0.7;
const AMBER_LO: [u8; 3] = [0x18, 0x0e, 0x06];
const TEAL_LO: [u8; 3] = [0x06, 0x14, 0x14];
const CORAL_LO: [u8; 3] = [0x16, 0x08, 0x08];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Charset {
    Alphanumeric,
    Blocks,
    Punctuation,
}

impl Charset {
    pub fn ramp(self) -> &'static [char] {
        match self {
            Self::Alphanumeric => &[
                ' ', '.', '\'', '`', '^', '"', ':', ';', 'I', 'l', '!', 'i', '~', '+', '_', '-',
                '?', '1', '|', '(', ')', 't', 'f', 'j', 'r', 'x', 'n', 'u', 'v', 'c', 'z', 'X',
                'Y', 'U', 'J', 'C', 'L', 'Q', '0', 'O', 'Z', 'm', 'w', 'q', 'p', 'd', 'b', 'k',
                'h', 'a', 'o', '*', '#', 'M', 'W', '&', '8', '%', 'B', '@', '$',
            ],
            Self::Blocks => &[' ', '░', '▒', '▓', '█'],
            Self::Punctuation => &[' ', '.', ',', ':', ';', '!', '?', '-', '+', '=', '*', '#'],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ColorKind {
    Source,
    Visor,
    Amber,
    Cream,
    Teal,
    Coral,
    Sage,
    Duo,
}

impl ColorKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Source => "Source",
            Self::Visor => "Spectrum",
            Self::Amber => "Amber",
            Self::Cream => "Cream",
            Self::Teal => "Teal",
            Self::Coral => "Coral",
            Self::Sage => "Sage",
            Self::Duo => "Duo",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Cells,
    Chars,
}

impl Mark {
    pub fn aspect(self) -> f32 {
        match self {
            Self::Cells => 1.0,
            Self::Chars => CHAR_ASPECT,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Visor,
    Blocks,
    Crt,
    Ansi,
    Dither,
    Hatch,
    Scan,
    Stipple,
    InkPaper,
}

impl Look {
    pub const ALL: [Look; 9] = [
        Look::Visor,
        Look::Blocks,
        Look::Crt,
        Look::Ansi,
        Look::Dither,
        Look::Hatch,
        Look::Scan,
        Look::Stipple,
        Look::InkPaper,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Visor => "Visor",
            Self::Blocks => "Blocks",
            Self::Crt => "Crt",
            Self::Ansi => "Ansi",
            Self::Dither => "Dither",
            Self::Hatch => "Hatch",
            Self::Scan => "Scan",
            Self::Stipple => "Stipple",
            Self::InkPaper => "Ink on paper",
        }
    }

    pub fn knob(self) -> (&'static str, std::ops::RangeInclusive<f32>) {
        match self {
            Self::Visor | Self::Blocks | Self::Dither | Self::Hatch => ("weight", 0.4..=4.0),
            Self::Crt | Self::Scan => ("glow", -0.5..=0.5),
            Self::Ansi => ("chroma", 0.0..=2.0),
            Self::Stipple => ("shadow", 0.0..=0.6),
            Self::InkPaper => ("ink density", 0.2..=2.0),
        }
    }

    pub fn apply(self, s: &mut Settings) {
        s.look = self;
        s.charset = match self {
            Self::Visor | Self::Blocks | Self::Dither | Self::Hatch | Self::Scan | Self::Stipple | Self::InkPaper => {
                Charset::Blocks
            }
            Self::Crt => Charset::Punctuation,
            Self::Ansi => Charset::Alphanumeric,
        };
        s.color_kind = match self {
            Self::Visor => ColorKind::Visor,
            Self::Crt => ColorKind::Amber,
            Self::Blocks | Self::Ansi | Self::Dither => ColorKind::Source,
            Self::Hatch => ColorKind::Sage,
            Self::Scan => ColorKind::Teal,
            Self::Stipple => ColorKind::Cream,
            Self::InkPaper => ColorKind::Duo,
        };
        s.color = !matches!(self, Self::Crt);
        s.contrast = 1.0;
        s.saturation = 1.0;
        s.brightness = 0.0;
        s.stipple_shadow = STIPPLE_SHADOW;
        s.ink_density = 1.0;
        if self == Self::InkPaper {
            s.mark = Mark::Cells;
            s.shade_cells = false;
            s.duo_ink = [0x29, 0x34, 0x2e];
            s.duo_paper = [0xf1, 0xee, 0xe5];
        }
        if matches!(self, Self::Crt) {
            s.saturation = 0.0;
        }
    }
}

/// A complete starting point for a photo: look, mark, palette, detail and
/// tuning in one step. Each starts from the defaults, so nothing chosen
/// before a preset leaks into it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Preset {
    StipplePortrait,
    InkPaper,
    Terminal,
    Newsprint,
    Blueprint,
    AmberCrt,
}

impl Preset {
    pub const ALL: [Preset; 6] = [
        Preset::StipplePortrait,
        Preset::InkPaper,
        Preset::Terminal,
        Preset::Newsprint,
        Preset::Blueprint,
        Preset::AmberCrt,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::StipplePortrait => "Stipple portrait",
            Self::InkPaper => "Ink on paper",
            Self::Terminal => "Terminal",
            Self::Newsprint => "Newsprint",
            Self::Blueprint => "Blueprint",
            Self::AmberCrt => "Amber CRT",
        }
    }

    pub fn settings(self) -> Settings {
        let mut s = Settings::default();
        let look = match self {
            Self::StipplePortrait => Look::Stipple,
            Self::InkPaper => Look::InkPaper,
            Self::Terminal => Look::Ansi,
            Self::Newsprint => Look::Dither,
            Self::Blueprint => Look::Blocks,
            Self::AmberCrt => Look::Crt,
        };
        look.apply(&mut s);
        s.auto_levels = true;
        match self {
            Self::StipplePortrait => s.cols = 160,
            Self::InkPaper => {
                s.cols = 320;
                s.auto_levels = false;
            }
            Self::Terminal => {
                s.mark = Mark::Chars;
                s.cols = 100;
                s.color_kind = ColorKind::Duo;
                s.duo_ink = [0x0a, 0x3a, 0x1a];
                s.duo_paper = [0x8c, 0xff, 0xa6];
            }
            // Undrawn cells show the dark ground, which reads as the ink, so
            // drawn cells all take one paper tone and the Bayer screen sets
            // how much paper shows.
            Self::Newsprint => {
                s.cols = 160;
                s.color_kind = ColorKind::Duo;
                s.duo_ink = [0xd8, 0xd2, 0xc0];
                s.duo_paper = [0xee, 0xe9, 0xda];
            }
            // Lifting the darkest tone past the first ramp step inks every
            // cell, so shadows show blue instead of the black ground.
            Self::Blueprint => {
                s.cols = 120;
                s.color_kind = ColorKind::Duo;
                s.duo_ink = [0x06, 0x22, 0x5a];
                s.duo_paper = [0xdc, 0xe9, 0xf7];
                s.tone_contrast = 0.78;
                s.tone_brightness = 0.12;
            }
            Self::AmberCrt => {
                s.mark = Mark::Chars;
                s.cols = 100;
            }
        }
        s
    }

    /// The preset whose settings match exactly, so any later tweak clears it.
    pub fn matching(s: &Settings) -> Option<Preset> {
        Self::ALL.into_iter().find(|preset| preset.settings() == *s)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Settings {
    pub cols: u32,
    pub charset: Charset,
    pub mark: Mark,
    pub shade_cells: bool,
    pub visor_texture: f32,
    /// Stipple tone floor: cells at or below it get no dot.
    pub stipple_shadow: f32,
    pub ink_density: f32,
    pub look: Look,
    pub contrast: f32,
    pub saturation: f32,
    pub brightness: f32,
    pub tone_brightness: f32,
    pub tone_contrast: f32,
    pub tone_gamma: f32,
    pub auto_levels: bool,
    pub invert: bool,
    pub color: bool,
    pub color_kind: ColorKind,
    pub filter_strength: f32,
    pub spectrum_shift: f32,
    pub spectrum_range: f32,
    pub spectrum_mix: f32,
    pub duo_ink: [u8; 3],
    pub duo_paper: [u8; 3],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cols: 80,
            charset: Charset::Blocks,
            mark: Mark::Cells,
            shade_cells: false,
            visor_texture: 0.65,
            stipple_shadow: STIPPLE_SHADOW,
            ink_density: 1.0,
            look: Look::Visor,
            contrast: 1.0,
            saturation: 1.0,
            brightness: 0.0,
            tone_brightness: 0.0,
            tone_contrast: 1.0,
            tone_gamma: 1.0,
            auto_levels: false,
            invert: false,
            color: true,
            color_kind: ColorKind::Visor,
            filter_strength: 0.0,
            spectrum_shift: 0.0,
            spectrum_range: 1.0,
            spectrum_mix: 0.0,
            duo_ink: CHARCOAL_RGB,
            duo_paper: CREAM_RGB,
        }
    }
}

/// Ink coverage and its unprinted paper. Geometry is generated in cell units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaperInk {
    pub coverage: f32,
    pub deposit: f32,
    pub paper: [u8; 3],
}

#[derive(Clone, Copy)]
pub struct Cell {
    pub ink: Option<PaperInk>,
    pub ch: char,
    pub color: [u8; 3],
}

/// Stable bounded jitter limits close pairs and breaks up regular rows.
pub fn paper_dot(index: usize, cols: u32, deposit: f32) -> Option<(f32, f32, f32)> {
    if deposit <= 0.0 { return None; }
    let x = (index as u32 % cols) as f32 + 0.5 + (paper_random(index, 31) - 0.5) * 0.60;
    let y = (index as u32 / cols) as f32 + 0.5 + (paper_random(index, 97) - 0.5) * 0.60;
    let radius = (0.40 + 0.36 * ((deposit - 0.5) * 2.0).max(0.0).powf(1.5))
        * (0.96 + 0.08 * paper_random(index, 137));
    Some((x, y, radius))
}

fn paper_random(index: usize, salt: u32) -> f32 {
    let mut n = (index as u32).wrapping_add(salt).wrapping_mul(0x9e3779b9);
    n ^= n >> 16;
    n = n.wrapping_mul(0x85ebca6b);
    n ^= n >> 13;
    (n & 0xffffff) as f32 / 16777216.0
}

/// Quantize ink with conserved serpentine error, rather than independently
/// accepting random candidates. Highlights get separated fine dots; only the
/// deepest shadows expand them to merge. Pure paper absorbs incoming error.
fn paper_deposits(cols: usize, coverage: &[f32]) -> Vec<f32> {
    let rows = coverage.len() / cols;
    let mut level: Vec<f32> = coverage.iter().map(|d| (d / 0.5).min(1.0)).collect();
    let mut deposits = vec![0.0; coverage.len()];
    for y in 0..rows {
        let step = if y % 2 == 0 { 1isize } else { -1 };
        for i in 0..cols {
            let x = if step > 0 { i } else { cols - 1 - i };
            let at = y * cols + x;
            if coverage[at] == 0.0 { continue; }
            let dot = level[at] >= 0.5 + (paper_random(at, 17) - 0.5) * 0.35;
            if dot { deposits[at] = coverage[at].max(0.5); }
            let error = level[at] - if dot { 1.0 } else { 0.0 };
            for (dx, dy, weight) in [(1, 0, 7.0), (-1, 1, 3.0), (0, 1, 5.0), (1, 1, 1.0)] {
                let nx = x as isize + dx * step;
                let ny = y + dy;
                if (0..cols as isize).contains(&nx) && ny < rows {
                    level[ny * cols + nx as usize] += error * weight / 16.0;
                }
            }
        }
    }
    deposits
}

/// Ink uses twice the detail grid on each axis, independently of glyph limits.
pub fn sampling_cols(s: &Settings) -> u32 {
    s.cols.clamp(8, 400) * if s.look == Look::InkPaper { 2 } else { 1 }
}

pub struct Samples {
    pub cols: u32,
    pub rows: u32,
    pub rgb: Vec<[f32; 3]>,
    pub transparent: Vec<f32>,
}

/// Longest edge kept for sampling. Ink tops out at 800 samples across, so a
/// larger still only costs memory bandwidth on every settings change.
pub const WORKING_EDGE: u32 = 2048;

/// Halve the still with alpha-weighted 2x2 boxes until it fits WORKING_EDGE.
/// Weighting by alpha keeps each cell's premultiplied average unchanged.
pub fn working_copy(mut img: RgbaImage) -> RgbaImage {
    while img.width().max(img.height()) > WORKING_EDGE && img.width() >= 2 && img.height() >= 2 {
        let (w, h) = (img.width() / 2, img.height() / 2);
        let src = img.as_raw();
        let stride = img.width() as usize * 4;
        let mut out = vec![0u8; (w * h * 4) as usize];
        for y in 0..h as usize {
            let r0 = &src[2 * y * stride..];
            let r1 = &src[(2 * y + 1) * stride..];
            for x in 0..w as usize {
                let px = [&r0[8 * x..], &r0[8 * x + 4..], &r1[8 * x..], &r1[8 * x + 4..]];
                let a: u32 = px.iter().map(|p| p[3] as u32).sum();
                let o = &mut out[(y * w as usize + x) * 4..][..4];
                for c in 0..3 {
                    let v: u32 = px.iter().map(|p| p[c] as u32 * p[3] as u32).sum();
                    o[c] = if a == 0 { 0 } else { ((v + a / 2) / a) as u8 };
                }
                o[3] = ((a + 2) / 4) as u8;
            }
        }
        img = RgbaImage::from_raw(w, h, out).expect("buffer sized to w*h*4");
    }
    img
}

pub fn sample_image(img: &RgbaImage, s: &Settings) -> Samples {
    let cols = sampling_cols(s);
    let img_aspect = img.width().max(1) as f32 / img.height().max(1) as f32;
    let rows = ((cols as f32 / img_aspect) * s.mark.aspect()).round().max(1.0) as u32;
    let cell_w = img.width() as f32 / cols as f32;
    let cell_h = img.height() as f32 / rows as f32;
    let mut rgb = Vec::with_capacity((cols as usize) * (rows as usize));
    let mut transparent = Vec::with_capacity(rgb.capacity());
    for y in 0..rows {
        for x in 0..cols {
            let (color, alpha) = sample_rgba(img, x, y, cell_w, cell_h);
            rgb.push(color);
            transparent.push(alpha);
        }
    }
    Samples { cols, rows, rgb, transparent }
}

pub fn convert_samples(samples: &Samples, s: &Settings) -> (u32, u32, Vec<Cell>) {
    let ramp = s.charset.ramp();
    // A blank cell paints only the ground, so in shaded cells it would turn
    // every shadow under a fifth of the range to flat black. Shading already
    // darkens the lowest glyph, so it takes the blank's place.
    let glyph_ramp = match ramp {
        [' ', rest @ ..] if s.mark == Mark::Cells && s.shade_cells && !rest.is_empty() => rest,
        _ => ramp,
    };
    let levels = if s.auto_levels { sample_levels(samples, s.look == Look::InkPaper) } else { None };
    let tone = |sampled: [f32; 3]| {
        let sampled = if let Some((low, high)) = levels {
            sampled.map(|v| ((v - low) / (high - low)).clamp(0.0, 1.0))
        } else {
            sampled
        };
        let rgb = adjust_tone(enhance(sampled, s), s);
        let yv = luma(rgb);
        (rgb, if s.invert { 1.0 - yv } else { yv })
    };
    // Error diffusion needs every tone before it can place the first dot.
    let dots = (s.look == Look::Stipple).then(|| {
        let tones: Vec<f32> = samples.rgb.iter().map(|&rgb| tone(rgb).1).collect();
        stipple(samples.cols as usize, &tones, s.stipple_shadow)
    });
    let coverage: Vec<f32> = if s.look == Look::InkPaper {
        samples.rgb.iter().enumerate().map(|(i, rgb)| {
            let y = tone(rgb.map(|v| v + samples.transparent[i])).1;
            ((1.0 - y).powf(1.25) * s.ink_density).clamp(0.0, 1.0)
        }).collect()
    } else { Vec::new() };
    let deposits = if coverage.is_empty() { Vec::new() } else { paper_deposits(samples.cols as usize, &coverage) };
    let mut out = Vec::with_capacity(samples.rgb.len());
    for (i, &sampled) in samples.rgb.iter().enumerate() {
        let x = i as u32 % samples.cols;
        let y = i as u32 / samples.cols;
        let sampled = if s.look == Look::InkPaper { sampled.map(|v| v + samples.transparent[i]) } else { sampled };
        let (rgb, yv) = tone(sampled);
        // Shaded source-colour cells step by the colour's own brightness, not
        // luma: pure red sits at a fifth of luma, so its cell would shrink and
        // darken to maroon and pure blue would vanish. Greys are unchanged.
        let step = if s.mark == Mark::Cells && s.shade_cells && s.color_kind == ColorKind::Source && s.color && !s.invert {
            rgb.into_iter().fold(0.0, f32::max)
        } else {
            yv
        };
        // Shading has only a few steps, so a smooth sky or soft background
        // crossing one shows a hard contour. An ordered dither one step wide
        // turns that edge into fine grain.
        let step = if s.mark == Mark::Cells && s.shade_cells && s.look != Look::Visor {
            step + (bayer4(x, y) - 7.5 / 16.0) / glyph_ramp.len() as f32
        } else {
            step
        };
        let ch = match &dots {
            Some(dots) if dots[i] => STIPPLE_DOT,
            Some(_) => ' ',
            None => glyph(s, glyph_ramp, x, y, step),
        };
        // A stipple dot is all or nothing, so it takes the palette's full ink
        // and leaves tone to dot density.
        let mut color = cell_color(s, rgb, if dots.is_some() { 1.0 } else { yv });
        // The cell's colour already carries its tone, so darkening it by full
        // glyph coverage would square every tone and sink midtones to black.
        // The square root keeps the steps visible and midtones readable.
        if s.mark == Mark::Cells && s.shade_cells && ch != ' ' {
            let coverage = ramp.iter().position(|&value| value == ch)
                .map(|index| index as f32 / (ramp.len().saturating_sub(1).max(1) as f32))
                .unwrap_or(1.0);
            color = lerp_u8(GROUND_RGB, color, coverage.sqrt());
        }
        let ink = (s.look == Look::InkPaper).then(|| PaperInk {
            coverage: coverage[i],
            deposit: deposits[i],
            paper: s.duo_paper,
        });
        let ch = match ink {
            Some(ink) if paper_dot(i, samples.cols, ink.deposit).is_some() => STIPPLE_DOT,
            Some(_) => ' ',
            None => ch,
        };
        out.push(Cell { ch,
            color: if ink.is_some() { s.duo_ink } else { color }, ink });
    }
    (samples.cols, samples.rows, out)
}

fn sample_levels(samples: &Samples, paper: bool) -> Option<(f32, f32)> {
    if samples.rgb.is_empty() {
        return None;
    }
    let mut histogram = [0usize; 256];
    for (i, &rgb) in samples.rgb.iter().enumerate() {
        let rgb = if paper { rgb.map(|v| v + samples.transparent[i]) } else { rgb };
        histogram[(luma(rgb).clamp(0.0, 1.0) * 255.0).round() as usize] += 1;
    }
    let n = samples.rgb.len() - 1;
    let percentile = |rank: usize| {
        let mut count = 0;
        for (level, frequency) in histogram.iter().enumerate() {
            count += frequency;
            if count > rank { return level; }
        }
        255
    };
    let low = percentile((n * 2 + 50) / 100);
    let high = percentile((n * 98 + 50) / 100);
    if high <= low + 1 { return None; }
    Some((low as f32 / 255.0, high as f32 / 255.0))
}

#[cfg(test)]
pub fn convert(img: &RgbaImage, s: &Settings) -> (u32, u32, Vec<Cell>) {
    convert_samples(&sample_image(img, s), s)
}

/// Pixels a Cells-mark glyph inks from its cell's top-left corner: a stipple
/// dot covers `DOT_SPAN` of each side, every other inked glyph the whole cell.
pub fn inked_px(ch: char, cell_w: u32, cell_h: u32) -> (u32, u32) {
    if ch != STIPPLE_DOT {
        return (cell_w, cell_h);
    }
    let span = |side: u32| ((side as f32 * DOT_SPAN).round() as u32).max(1);
    (span(cell_w), span(cell_h))
}

pub fn ramp_char(ramp: &[char], luma: f32) -> char {
    if ramp.is_empty() {
        return ' ';
    }
    let t = luma.clamp(0.0, 1.0);
    let i = ((t * ramp.len() as f32) as usize).min(ramp.len() - 1);
    ramp[i]
}

fn glyph(s: &Settings, ramp: &[char], x: u32, y: u32, yv: f32) -> char {
    match s.look {
        Look::Visor if s.visor_texture > 0.0 => {
            let amount = s.visor_texture.clamp(0.0, 1.0);
            // The envelope keeps pure black and white stable while adding
            // ordered texture to the tones between them.
            let envelope = 4.0 * yv.clamp(0.0, 1.0) * (1.0 - yv.clamp(0.0, 1.0));
            let offset = (bayer4(x, y) - 7.5 / 16.0) * 0.9 * amount * envelope;
            ramp_char(ramp, yv + offset)
        }
        Look::Dither => {
            if yv > bayer4(x, y) {
                '█'
            } else {
                ' '
            }
        }
        Look::Hatch => {
            let period = 5u32;
            let slot = (x + y) % period;
            if yv * period as f32 > slot as f32 {
                '█'
            } else {
                ' '
            }
        }
        Look::Scan => {
            if y % 2 == 1 {
                ' '
            } else {
                ramp_char(ramp, yv)
            }
        }
        _ => ramp_char(ramp, yv),
    }
}

/// Atkinson error diffusion over a row-major tone grid, scanned serpentine so
/// error does not drift into one-sided worms. Atkinson passes on only 6/8 of
/// each error, which keeps highlights and shadows clean instead of salting
/// them. Tones at or below `shadow` are forced empty and swallow the error
/// that reaches them, so deep shadows stay black. Tone above the floor is
/// rescaled to 0..1 and lifted by `STIPPLE_LIFT`. Deterministic: no noise.
fn stipple(cols: usize, tones: &[f32], shadow: f32) -> Vec<bool> {
    const SPREAD: [(isize, usize); 6] = [(1, 0), (2, 0), (-1, 1), (0, 1), (1, 1), (0, 2)];
    let cols = cols.max(1);
    let rows = tones.len() / cols;
    let shadow = shadow.clamp(0.0, 0.95);
    let mut level: Vec<f32> = tones
        .iter()
        .map(|&t| ((t - shadow) / (1.0 - shadow)).max(0.0).powf(STIPPLE_LIFT))
        .collect();
    let mut dots = vec![false; tones.len()];
    for y in 0..rows {
        let step: isize = if y % 2 == 0 { 1 } else { -1 };
        for i in 0..cols {
            let x = if step > 0 { i } else { cols - 1 - i };
            let at = y * cols + x;
            if tones[at] <= shadow {
                continue;
            }
            let dot = level[at] >= 0.5;
            dots[at] = dot;
            let error = (level[at] - if dot { 1.0 } else { 0.0 }) / 8.0;
            for (dx, dy) in SPREAD {
                let nx = x as isize + dx * step;
                let ny = y + dy;
                if (0..cols as isize).contains(&nx) && ny < rows {
                    level[ny * cols + nx as usize] += error;
                }
            }
        }
    }
    dots
}

fn bayer4(x: u32, y: u32) -> f32 {
    const M: [[f32; 4]; 4] = [
        [0.0 / 16.0, 8.0 / 16.0, 2.0 / 16.0, 10.0 / 16.0],
        [12.0 / 16.0, 4.0 / 16.0, 14.0 / 16.0, 6.0 / 16.0],
        [3.0 / 16.0, 11.0 / 16.0, 1.0 / 16.0, 9.0 / 16.0],
        [15.0 / 16.0, 7.0 / 16.0, 13.0 / 16.0, 5.0 / 16.0],
    ];
    M[(y % 4) as usize][(x % 4) as usize]
}

fn sample_rgba(img: &RgbaImage, cx: u32, cy: u32, cw: f32, ch: f32) -> ([f32; 3], f32) {
    let x0 = (cx as f32 * cw) as u32;
    let y0 = (cy as f32 * ch) as u32;
    let x1 = (((cx + 1) as f32 * cw) as u32).min(img.width()).max(x0 + 1);
    let y1 = (((cy + 1) as f32 * ch) as u32).min(img.height()).max(y0 + 1);
    let sx = ((x1 - x0) / 4).max(1) as usize;
    let sy = ((y1 - y0) / 4).max(1) as usize;
    // Index the raw buffer directly: get_pixel bounds-checks every read.
    let raw: &[u8] = img.as_raw();
    let stride = img.width() as usize * 4;
    // Integer premultiplied sums: one divide per cell instead of four per pixel.
    let mut acc = [0u32; 3];
    let mut n = 0u32;
    let mut alpha = 0u32;
    for y in (y0 as usize..y1 as usize).step_by(sy) {
        let row = &raw[y * stride..(y + 1) * stride];
        for x in (x0 as usize..x1 as usize).step_by(sx) {
            let p = &row[x * 4..x * 4 + 4];
            let a = p[3] as u32;
            alpha += a;
            acc[0] += p[0] as u32 * a;
            acc[1] += p[1] as u32 * a;
            acc[2] += p[2] as u32 * a;
            n += 1;
        }
    }
    if n == 0 {
        return ([0.0; 3], 1.0);
    }
    let scale = 1.0 / (n as f32 * 255.0 * 255.0);
    (acc.map(|v| v as f32 * scale), 1.0 - alpha as f32 / (n as f32 * 255.0))
}

#[cfg(test)]
fn sample(img: &RgbaImage, x: u32, y: u32, cell_w: f32, cell_h: f32) -> [f32; 3] {
    sample_rgba(img, x, y, cell_w, cell_h).0
}

fn enhance(rgb: [f32; 3], s: &Settings) -> [f32; 3] {
    let y = luma(rgb);
    let sat = s.saturation;
    let mut c = [
        y + (rgb[0] - y) * sat,
        y + (rgb[1] - y) * sat,
        y + (rgb[2] - y) * sat,
    ];
    c = c.map(|v| (v - 0.5) * s.contrast + 0.5 + s.brightness);
    c.map(|v| v.clamp(0.0, 1.0))
}

fn adjust_tone(rgb: [f32; 3], s: &Settings) -> [f32; 3] {
    // Preserve the old pipeline exactly at the default settings.
    if s.tone_brightness == 0.0 && s.tone_contrast == 1.0 && s.tone_gamma == 1.0 {
        return rgb;
    }
    let gamma = s.tone_gamma.clamp(0.1, 4.0);
    rgb.map(|v| {
        let level = ((v - 0.5) * s.tone_contrast + 0.5 + s.tone_brightness)
            .clamp(0.0, 1.0);
        level.powf(1.0 / gamma)
    })
}

fn luma(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

fn to_u8(rgb: [f32; 3]) -> [u8; 3] {
    rgb.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn cell_color(s: &Settings, rgb: [f32; 3], yv: f32) -> [u8; 3] {
    let base = match s.color_kind {
        ColorKind::Visor => {
            let position = if s.spectrum_shift == 0.0 && s.spectrum_range == 1.0 {
                yv
            } else {
                ((yv - 0.5) * s.spectrum_range.clamp(0.0, 2.0) + 0.5 + s.spectrum_shift)
                    .clamp(0.0, 1.0)
            };
            let spectrum = visor_rgb(position);
            if s.spectrum_mix == 0.0 { spectrum } else {
                lerp_u8(spectrum, to_u8(rgb), s.spectrum_mix)
            }
        },
        ColorKind::Amber => phosphor(AMBER_LO, AMBER_RGB, CREAM_RGB, yv),
        ColorKind::Teal => phosphor(TEAL_LO, TEAL_RGB, CREAM_RGB, yv),
        ColorKind::Coral => phosphor(CORAL_LO, CORAL_RGB, CREAM_RGB, yv),
        ColorKind::Cream => lerp_u8(GROUND_RGB, CREAM_RGB, yv.clamp(0.0, 1.0)),
        ColorKind::Sage => {
            let y = yv.clamp(0.0, 1.0);
            if y < 0.5 {
                lerp_u8(GROUND_RGB, SAGE_RGB, y * 2.0)
            } else {
                lerp_u8(SAGE_RGB, CREAM_RGB, (y - 0.5) * 2.0)
            }
        }
        ColorKind::Duo => lerp_u8(s.duo_ink, s.duo_paper, yv.clamp(0.0, 1.0)),
        ColorKind::Source if s.color => to_u8(rgb),
        ColorKind::Source => {
            let g = (yv * 255.0).round() as u8;
            [g, g, g]
        }
    };
    let strength = s.filter_strength.clamp(0.0, 1.0);
    if strength == 0.0 { return base; }
    let y = yv.clamp(0.0, 1.0);
    let enhanced = match s.color_kind {
        ColorKind::Cream => lerp_u8(GROUND_RGB, CREAM_RGB, y.sqrt()),
        ColorKind::Teal => lerp_u8(TEAL_LO, TEAL_RGB, y),
        ColorKind::Coral => lerp_u8(CORAL_LO, CORAL_RGB, y),
        _ => return base,
    };
    lerp_u8(base, enhanced, strength)
}

/// Colour a palette gives tone `t` (0 dark, 1 light) under the current settings.
/// Source has no fixed ramp, so it previews as a hue sweep at that tone.
pub fn palette_swatch(s: &Settings, kind: ColorKind, t: f32) -> [u8; 3] {
    let mut s = *s;
    s.color_kind = kind;
    s.color = true;
    let t = t.clamp(0.0, 1.0);
    let h = t * 5.0;
    let x = 1.0 - (h % 2.0 - 1.0).abs();
    let hue = match h as u32 {
        0 => [1.0, x, 0.0],
        1 => [x, 1.0, 0.0],
        2 => [0.0, 1.0, x],
        3 => [0.0, x, 1.0],
        _ => [x, 0.0, 1.0],
    };
    let rgb = hue.map(|v| 0.25 + 0.6 * v);
    cell_color(&s, rgb, t)
}

fn visor_rgb(y: f32) -> [u8; 3] {
    let n = VISOR_RAMP.len();
    let t = y.clamp(0.0, 1.0) * (n as f32 - 1.0);
    let i = (t.floor() as usize).min(n - 1);
    let f = t - i as f32;
    let a = VISOR_RAMP[i];
    let b = VISOR_RAMP[(i + 1).min(n - 1)];
    let mixed = lerp_u8(a, b, f);
    lerp_u8(mixed, CREAM_RGB, y.clamp(0.0, 1.0) * 0.22)
}

fn phosphor(lo: [u8; 3], mid: [u8; 3], hi: [u8; 3], y: f32) -> [u8; 3] {
    let y = y.clamp(0.0, 1.0);
    if y > 0.85 {
        lerp_u8(mid, hi, (y - 0.85) / 0.15)
    } else {
        lerp_u8(lo, mid, y / 0.85)
    }
}

fn lerp_u8(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectrum_controls_change_colours_without_changing_glyphs() {
        let img = RgbaImage::from_pixel(32, 32, image::Rgba([180, 100, 40, 255]));
        let mut s = Settings::default();
        s.cols = 8;
        let (_, _, baseline) = convert(&img, &s);
        s.spectrum_shift = 0.3;
        let (_, _, shifted) = convert(&img, &s);
        assert_ne!(baseline[0].color, shifted[0].color);
        assert!(baseline.iter().zip(&shifted).all(|(a, b)| a.ch == b.ch));
        s.spectrum_shift = 0.0;
        s.spectrum_range = 0.0;
        let (_, _, narrowed) = convert(&img, &s);
        assert_ne!(baseline[0].color, narrowed[0].color);
        s.spectrum_range = 1.0;
        s.spectrum_mix = 1.0;
        let (_, _, mixed) = convert(&img, &s);
        assert_eq!(mixed[0].color, [180, 100, 40]);
        s.look = Look::Blocks;
        let (_, _, other_look) = convert(&img, &s);
        assert_eq!(other_look[0].color, mixed[0].color);
    }

    #[test]
    fn visor_default_is_visibly_distinct_from_blocks_with_the_same_colour() {
        let img = RgbaImage::from_pixel(32, 32, image::Rgba([100, 100, 100, 255]));
        let mut s = Settings::default();
        s.cols = 16;
        s.color_kind = ColorKind::Source;
        let (_, _, visor) = convert(&img, &s);
        s.look = Look::Blocks;
        let (_, _, blocks) = convert(&img, &s);
        assert!(visor.iter().zip(&blocks).any(|(a, b)| (a.ch == ' ') != (b.ch == ' ')));
    }

    #[test]
    fn visor_texture_changes_midtones_only_for_the_visor_look() {
        let img = RgbaImage::from_pixel(32, 32, image::Rgba([128, 128, 128, 255]));
        let mut s = Settings::default();
        s.cols = 16;
        s.color_kind = ColorKind::Source;
        s.visor_texture = 0.0;
        let (_, _, plain) = convert(&img, &s);
        s.visor_texture = 1.0;
        let (_, _, textured) = convert(&img, &s);
        assert!(textured.iter().zip(&plain).any(|(a, b)| a.ch != b.ch));
        assert!(textured.iter().zip(&plain).all(|(a, b)| a.color == b.color));
        s.look = Look::Blocks;
        let (_, _, blocks_with_texture) = convert(&img, &s);
        s.visor_texture = 0.0;
        let (_, _, blocks_plain) = convert(&img, &s);
        assert_eq!(blocks_with_texture.iter().map(|c| c.ch).collect::<Vec<_>>(), blocks_plain.iter().map(|c| c.ch).collect::<Vec<_>>());
        let white = RgbaImage::from_pixel(32, 32, image::Rgba([255, 255, 255, 255]));
        s.look = Look::Visor;
        s.visor_texture = 1.0;
        let (_, _, white_cells) = convert(&white, &s);
        assert!(white_cells.iter().all(|c| c.ch == '█'));
    }

    #[test]
    fn neutral_adjustments_match_legacy_output_across_looks() {
        let image = RgbaImage::from_fn(32, 24, |x, y| {
            image::Rgba([(x * 8) as u8, (y * 10) as u8, ((x + y) * 4) as u8, 255])
        });
        for look in Look::ALL.into_iter().filter(|look| *look != Look::InkPaper) {
            for mark in [Mark::Cells, Mark::Chars] {
                let mut s = Settings::default();
                look.apply(&mut s);
                s.cols = 16;
                s.mark = mark;
                s.visor_texture = 0.0;
                let (cols, rows, grid) = convert(&image, &s);
                let cw = image.width() as f32 / cols as f32;
                let ch = image.height() as f32 / rows as f32;
                let rgbs: Vec<_> = (0..rows)
                    .flat_map(|y| (0..cols).map(move |x| (x, y)))
                    .map(|(x, y)| enhance(sample(&image, x, y, cw, ch), &s))
                    .collect();
                let tones: Vec<f32> = rgbs.iter().map(|&rgb| luma(rgb)).collect();
                let dots = stipple(cols as usize, &tones, s.stipple_shadow);
                for (i, (&rgb, &yv)) in rgbs.iter().zip(&tones).enumerate() {
                    let (x, y) = (i as u32 % cols, i as u32 / cols);
                    let want = match look {
                        Look::Stipple if dots[i] => STIPPLE_DOT,
                        Look::Stipple => ' ',
                        _ => glyph(&s, s.charset.ramp(), x, y, yv),
                    };
                    assert_eq!(grid[i].ch, want);
                    let ink = if look == Look::Stipple { 1.0 } else { yv };
                    assert_eq!(grid[i].color, cell_color(&s, rgb, ink));
                }
            }
        }
    }

    #[test]
    fn auto_levels_ignores_isolated_extreme_samples() {
        let mut rgb = vec![[80.0 / 255.0; 3]; 49];
        rgb.extend(vec![[160.0 / 255.0; 3]; 49]);
        rgb.push([0.0; 3]);
        rgb.push([1.0; 3]);
        let samples = Samples { cols: 10, rows: 10, rgb, transparent: vec![0.0; 100] };
        let (low, high) = sample_levels(&samples, false).unwrap();
        assert!((low - 80.0 / 255.0).abs() < 0.001);
        assert!((high - 160.0 / 255.0).abs() < 0.001);
    }

    #[test]
    fn shaded_cells_add_glyph_density_without_changing_char_output() {
        let image = RgbaImage::from_pixel(20, 20, image::Rgba([100, 100, 100, 255]));
        let mut s = Settings::default();
        s.cols = 8;
        s.visor_texture = 0.0;
        s.color_kind = ColorKind::Source;
        let (_, _, solid) = convert(&image, &s);
        s.shade_cells = true;
        let (_, _, shaded) = convert(&image, &s);
        assert!(shaded[0].ch != ' ');
        assert!(shaded[0].color[0] < solid[0].color[0]);
        s.mark = Mark::Chars;
        let (_, _, chars_shaded) = convert(&image, &s);
        s.shade_cells = false;
        let (_, _, chars_solid) = convert(&image, &s);
        assert_eq!(chars_shaded.iter().map(|c| (c.ch, c.color)).collect::<Vec<_>>(), chars_solid.iter().map(|c| (c.ch, c.color)).collect::<Vec<_>>());
    }

    #[test]
    fn shaded_cells_keep_saturated_hues_as_bright_as_white() {
        let mut s = Settings::default();
        s.cols = 8;
        s.visor_texture = 0.0;
        s.color_kind = ColorKind::Source;
        s.shade_cells = true;
        let cell = |rgb: [u8; 3]| convert(&RgbaImage::from_pixel(20, 20, image::Rgba([rgb[0], rgb[1], rgb[2], 255])), &s).2[0];
        let white = cell([255, 255, 255]);
        for rgb in [[230, 20, 20], [30, 40, 230]] {
            let c = cell(rgb);
            assert_eq!(c.ch, white.ch, "{rgb:?} must fill its cell like white");
            assert!(c.color.iter().max() >= Some(&220), "{rgb:?} sank to {:?}", c.color);
        }
    }

    #[test]
    fn filter_strength_preserves_defaults_and_restores_highlight_tint() {
        let white = [1.0; 3];
        let mut s = Settings::default();
        s.color_kind = ColorKind::Teal;
        assert_eq!(cell_color(&s, white, 1.0), CREAM_RGB);
        s.filter_strength = 1.0;
        assert_eq!(cell_color(&s, white, 1.0), TEAL_RGB);
        s.color_kind = ColorKind::Coral;
        assert_eq!(cell_color(&s, white, 1.0), CORAL_RGB);
        s.color_kind = ColorKind::Cream;
        let stronger = cell_color(&s, [0.25; 3], 0.25);
        s.filter_strength = 0.0;
        let baseline = cell_color(&s, [0.25; 3], 0.25);
        assert!(stronger[0] > baseline[0]);
        s.color_kind = ColorKind::Source;
        s.filter_strength = 1.0;
        assert_eq!(cell_color(&s, white, 1.0), [255; 3]);
    }

    #[test]
    fn auto_levels_expands_low_contrast_but_leaves_flat_images_alone() {
        let mut img = RgbaImage::from_pixel(20, 20, image::Rgba([80, 80, 80, 255]));
        for y in 0..20 { for x in 10..20 { img.put_pixel(x, y, image::Rgba([160, 160, 160, 255])); } }
        let mut s = Settings::default();
        s.cols = 8;
        s.color_kind = ColorKind::Source;
        let (_, _, before) = convert(&img, &s);
        s.auto_levels = true;
        let (_, _, after) = convert(&img, &s);
        let span = |cells: &[Cell]| cells.iter().map(|c| c.color[0]).max().unwrap() - cells.iter().map(|c| c.color[0]).min().unwrap();
        assert!(span(&after) > span(&before));
        let flat = RgbaImage::from_pixel(20, 20, image::Rgba([100, 100, 100, 255]));
        let (_, _, on) = convert(&flat, &s);
        s.auto_levels = false;
        let (_, _, off) = convert(&flat, &s);
        assert_eq!(on.iter().map(|c| (c.ch, c.color)).collect::<Vec<_>>(), off.iter().map(|c| (c.ch, c.color)).collect::<Vec<_>>());
    }

    #[test]
    fn tone_controls_lift_and_separate_midtone_values() {
        let mut s = Settings::default();
        let original = [0.25, 0.25, 0.25];
        assert_eq!(adjust_tone(original, &s), original);
        s.tone_brightness = 0.1;
        assert!(adjust_tone(original, &s)[0] > original[0]);
        s.tone_brightness = 0.0;
        s.tone_gamma = 2.0;
        assert!(adjust_tone(original, &s)[0] > original[0]);
        s.tone_gamma = 1.0;
        s.tone_contrast = 1.5;
        assert!(adjust_tone(original, &s)[0] < original[0]);
        assert!(adjust_tone([0.75; 3], &s)[0] > 0.75);
    }

    #[test]
    fn working_copy_caps_size_and_keeps_tone() {
        let img = RgbaImage::from_fn(5000, 2600, |x, y| {
            image::Rgba([(x / 20) as u8, (y / 11) as u8, 90, if x < 2500 { 255 } else { 128 }])
        });
        let small = working_copy(img.clone());
        assert_eq!((small.width(), small.height()), (1250, 650));
        let mut s = Settings::default();
        s.cols = 120;
        let (a, b) = (sample_image(&img, &s), sample_image(&small, &s));
        assert_eq!((a.cols, a.rows), (b.cols, b.rows));
        let worst = a.rgb.iter().zip(&b.rgb)
            .flat_map(|(p, q)| (0..3).map(move |c| (p[c] - q[c]).abs()))
            .fold(0.0f32, f32::max);
        assert!(worst < 0.01, "worst channel drift {worst}");
        let tiny = RgbaImage::new(300, 200);
        assert_eq!(working_copy(tiny).dimensions(), (300, 200));
    }

    #[test]
    fn ramp_maps_ends() {
        let r = Charset::Blocks.ramp();
        assert_eq!(ramp_char(r, 0.0), ' ');
        assert_eq!(ramp_char(r, 1.0), '█');
    }

    #[test]
    fn convert_grid_size() {
        let img = RgbaImage::from_pixel(100, 50, image::Rgba([255, 255, 255, 255]));
        let mut s = Settings::default();
        s.cols = 20;
        s.charset = Charset::Blocks;
        s.mark = Mark::Chars;
        let (cols, rows, cells) = convert(&img, &s);
        assert_eq!(cols, 20);
        assert_eq!(rows, 5);
        assert_eq!(cells.len(), 100);
        assert!(cells.iter().all(|c| c.ch == '█'));
    }

    #[test]
    fn convert_cells_are_square() {
        let img = RgbaImage::from_pixel(100, 50, image::Rgba([255, 255, 255, 255]));
        let mut s = Settings::default();
        s.cols = 20;
        s.mark = Mark::Cells;
        let (cols, rows, cells) = convert(&img, &s);
        assert_eq!(cols, 20);
        assert_eq!(rows, 10);
        assert_eq!(cells.len(), 200);
    }

    #[test]
    fn convert_invert_maps_white_to_space() {
        let img = RgbaImage::from_pixel(40, 40, image::Rgba([255, 255, 255, 255]));
        let mut s = Settings::default();
        s.cols = 8;
        s.charset = Charset::Blocks;
        s.invert = true;
        s.color = false;
        let (_, _, cells) = convert(&img, &s);
        assert!(cells.iter().all(|c| c.ch == ' '));
    }

    #[test]
    fn visor_and_crt_use_named_palettes() {
        let img = RgbaImage::from_pixel(40, 40, image::Rgba([255, 255, 255, 255]));
        let mut visor = Settings::default();
        visor.cols = 8;
        Look::Visor.apply(&mut visor);
        let (_, _, cells) = convert(&img, &visor);
        assert!(cells.iter().all(|c| c.ch == '█'));
        assert!(cells.iter().any(|c| c.color != [255, 255, 255]));

        let mut crt = Settings::default();
        crt.cols = 8;
        Look::Crt.apply(&mut crt);
        let (_, _, cells) = convert(&img, &crt);
        assert!(cells.iter().all(|c| c.color[0] >= c.color[2]));
    }

    #[test]
    fn ansi_after_crt_restores_chroma() {
        let img = RgbaImage::from_pixel(40, 40, image::Rgba([255, 0, 0, 255]));
        let mut s = Settings::default();
        s.cols = 8;
        Look::Crt.apply(&mut s);
        Look::Ansi.apply(&mut s);
        assert!((s.saturation - 1.0).abs() < f32::EPSILON);
        let (_, _, cells) = convert(&img, &s);
        assert!(cells.iter().any(|c| c.color[0] > c.color[1] && c.color[0] > c.color[2]));
    }

    #[test]
    fn cream_maps_white_to_cream() {
        let img = RgbaImage::from_pixel(20, 20, image::Rgba([255, 255, 255, 255]));
        let mut s = Settings::default();
        s.cols = 8;
        s.color_kind = ColorKind::Cream;
        let (_, _, cells) = convert(&img, &s);
        assert!(cells.iter().all(|c| c.color == CREAM_RGB));
    }

    #[test]
    fn duotone_maps_black_to_ink_white_to_paper() {
        let black = RgbaImage::from_pixel(20, 20, image::Rgba([0, 0, 0, 255]));
        let white = RgbaImage::from_pixel(20, 20, image::Rgba([255, 255, 255, 255]));
        let mut s = Settings::default();
        s.cols = 8;
        s.color_kind = ColorKind::Duo;
        s.duo_ink = [0xd9, 0x63, 0x50];
        s.duo_paper = CREAM_RGB;
        let (_, _, dark) = convert(&black, &s);
        let (_, _, light) = convert(&white, &s);
        assert!(dark.iter().all(|c| c.color == s.duo_ink));
        assert!(light.iter().all(|c| c.color == s.duo_paper));
        Look::Blocks.apply(&mut s);
        s.color_kind = ColorKind::Duo;
        let (_, _, cells) = convert(&white, &s);
        let ramp = s.charset.ramp();
        assert!(cells.iter().all(|c| ramp.contains(&c.ch)));
        assert!(cells.iter().all(|c| c.color == s.duo_paper));
    }

    #[test]
    fn duotone_accepts_arbitrary_rgb() {
        let black = RgbaImage::from_pixel(20, 20, image::Rgba([0, 0, 0, 255]));
        let mut s = Settings::default();
        s.cols = 8;
        s.color_kind = ColorKind::Duo;
        s.duo_ink = [0x12, 0xc8, 0x28];
        s.duo_paper = [0xee, 0x11, 0x99];
        let (_, _, dark) = convert(&black, &s);
        assert!(dark.iter().all(|c| c.color == s.duo_ink));
    }

    #[test]
    fn source_keeps_still_colour() {
        let img = RgbaImage::from_pixel(20, 20, image::Rgba([220, 40, 30, 255]));
        let mut s = Settings::default();
        s.cols = 8;
        Look::Visor.apply(&mut s);
        s.color_kind = ColorKind::Source;
        let (_, _, cells) = convert(&img, &s);
        assert!(cells.iter().any(|c| c.color[0] > c.color[1] && c.color[0] > c.color[2]));
    }

    #[test]
    fn dither_is_binary_occupancy() {
        let img = RgbaImage::from_pixel(40, 40, image::Rgba([128, 128, 128, 255]));
        let mut s = Settings::default();
        s.cols = 16;
        Look::Dither.apply(&mut s);
        let (_, _, cells) = convert(&img, &s);
        assert!(cells.iter().any(|c| c.ch == ' '));
        assert!(cells.iter().any(|c| c.ch == '█'));
        assert!(cells.iter().all(|c| c.ch == ' ' || c.ch == '█'));
    }

    fn look_grid(look: Look, img: &RgbaImage, cols: u32) -> (u32, Vec<Cell>) {
        let mut s = Settings::default();
        look.apply(&mut s);
        s.cols = cols;
        let (cols, _, cells) = convert(img, &s);
        (cols, cells)
    }

    fn dot_share(cells: &[Cell]) -> f32 {
        cells.iter().filter(|c| c.ch != ' ').count() as f32 / cells.len() as f32
    }

    #[test]
    fn paper_distribution_preserves_local_tone_without_random_clumps() {
        let cols = 128;
        for tone in [0.04, 0.12, 0.25, 0.45] {
            let deposits = paper_deposits(cols, &vec![tone; cols * cols]);
            for y in (0..cols).step_by(16) {
                for x in (0..cols).step_by(16) {
                    let mut dots = 0;
                    for dy in 0..16 {
                        dots += deposits[(y + dy) * cols + x..(y + dy) * cols + x + 16]
                            .iter().filter(|&&d| d > 0.0).count();
                    }
                    // A local patch must represent the requested tone. Independent
                    // random acceptance can create bright holes and dark clumps.
                    let area = dots as f32 * 0.5 / 256.0;
                    assert!((area - tone).abs() < 0.025, "tone {tone}, area {area}");
                }
            }
        }
    }

    #[test]
    fn paper_detail_is_finer_and_bounded_without_changing_glyph_sampling() {
        let img = RgbaImage::from_pixel(24, 18, image::Rgba([128; 4]));
        let mut s = Preset::InkPaper.settings();
        for (detail, expected) in [(8, 16), (320, 640), (400, 800), (1000, 800)] {
            s.cols = detail;
            let samples = sample_image(&img, &s);
            assert_eq!(samples.cols, expected);
            assert_eq!(samples.rgb.len(), (samples.cols * samples.rows) as usize);
        }
        Look::Stipple.apply(&mut s);
        assert_eq!(sample_image(&img, &s).cols, 400);
    }

    #[test]
    fn stipple_is_deterministic_dots_in_full_ink() {
        let img = RgbaImage::from_fn(64, 48, |x, y| {
            image::Rgba([(x * 4) as u8, (y * 5) as u8, ((x + y) * 2) as u8, 255])
        });
        let (_, a) = look_grid(Look::Stipple, &img, 40);
        let (_, b) = look_grid(Look::Stipple, &img, 40);
        let key = |cells: &[Cell]| cells.iter().map(|c| (c.ch, c.color)).collect::<Vec<_>>();
        assert_eq!(key(&a), key(&b));
        assert!(a.iter().all(|c| c.ch == ' ' || c.ch == STIPPLE_DOT));
        // Tone lives in dot density, so every dot takes the same cream ink.
        assert!(a.iter().filter(|c| c.ch != ' ').all(|c| c.color == CREAM_RGB));
    }

    #[test]
    fn stipple_leaves_deep_shadow_empty_where_dither_does_not() {
        let dark = RgbaImage::from_pixel(48, 48, image::Rgba([40, 40, 40, 255]));
        let (_, stipple) = look_grid(Look::Stipple, &dark, 24);
        let (_, dither) = look_grid(Look::Dither, &dark, 24);
        assert_eq!(dot_share(&stipple), 0.0);
        assert!(dot_share(&dither) > 0.0);

        // Raising the floor above a mid tone clears it too.
        let mid = RgbaImage::from_pixel(48, 48, image::Rgba([110, 110, 110, 255]));
        let mut s = Settings::default();
        Look::Stipple.apply(&mut s);
        s.cols = 24;
        assert!(dot_share(&convert(&mid, &s).2) > 0.0);
        s.stipple_shadow = 0.5;
        assert_eq!(dot_share(&convert(&mid, &s).2), 0.0);
    }

    #[test]
    fn stipple_density_rises_with_tone_and_fills_white() {
        let shares: Vec<f32> = [70u8, 110, 150, 190, 230]
            .iter()
            .map(|&v| {
                let img = RgbaImage::from_pixel(64, 64, image::Rgba([v, v, v, 255]));
                dot_share(&look_grid(Look::Stipple, &img, 32).1)
            })
            .collect();
        assert!(shares.windows(2).all(|w| w[0] < w[1]), "{shares:?}");
        let white = RgbaImage::from_pixel(64, 64, image::Rgba([255, 255, 255, 255]));
        assert_eq!(dot_share(&look_grid(Look::Stipple, &white, 32).1), 1.0);
    }

    #[test]
    fn stipple_diffuses_where_dither_tiles() {
        // Dither thresholds each cell against a fixed 4x4 matrix, so a flat
        // tone repeats every four columns. Diffusion carries error along the
        // row, so the same flat tone does not settle into that tile.
        let flat = RgbaImage::from_pixel(96, 96, image::Rgba([120, 120, 120, 255]));
        let tiles = |cols: u32, cells: &[Cell]| {
            cells.chunks(cols as usize).all(|row| {
                row.iter().zip(row.iter().skip(4)).all(|(a, b)| a.ch == b.ch)
            })
        };
        let (cols, dither) = look_grid(Look::Dither, &flat, 48);
        let (cols_s, stipple) = look_grid(Look::Stipple, &flat, 48);
        assert!(tiles(cols, &dither));
        assert!(!tiles(cols_s, &stipple));
    }

    #[test]
    fn stipple_dot_covers_inset_square() {
        assert_eq!(inked_px('█', 9, 9), (9, 9));
        assert_eq!(inked_px(STIPPLE_DOT, 9, 9), (6, 6));
        assert_eq!(inked_px(STIPPLE_DOT, 4, 4), (3, 3));
        assert_eq!(inked_px(STIPPLE_DOT, 1, 1), (1, 1));
    }

    #[test]
    fn hatch_is_diagonal_occupancy() {
        let img = RgbaImage::from_pixel(40, 40, image::Rgba([200, 200, 200, 255]));
        let mut s = Settings::default();
        s.cols = 16;
        Look::Hatch.apply(&mut s);
        let (cols, _, cells) = convert(&img, &s);
        assert!(cells.iter().any(|c| c.ch == ' '));
        assert!(cells.iter().any(|c| c.ch == '█'));
        let mut diagonal = 0;
        for (i, cell) in cells.iter().enumerate() {
            if cell.ch == '█' {
                let x = i as u32 % cols;
                let y = i as u32 / cols;
                if (x + y) % 5 == 0 {
                    diagonal += 1;
                }
            }
        }
        assert!(diagonal > 0);
    }

    #[test]
    fn scan_blanks_odd_rows() {
        let img = RgbaImage::from_pixel(40, 40, image::Rgba([255, 255, 255, 255]));
        let mut s = Settings::default();
        s.cols = 8;
        Look::Scan.apply(&mut s);
        let (cols, rows, cells) = convert(&img, &s);
        for y in 0..rows {
            let row = &cells[(y * cols) as usize..((y + 1) * cols) as usize];
            if y % 2 == 1 {
                assert!(row.iter().all(|c| c.ch == ' '));
            } else {
                assert!(row.iter().any(|c| c.ch != ' '));
            }
        }
    }

    #[test]
    fn teal_and_coral_highlights_are_cream() {
        let img = RgbaImage::from_pixel(20, 20, image::Rgba([255, 255, 255, 255]));
        for kind in [ColorKind::Teal, ColorKind::Coral, ColorKind::Sage] {
            let mut s = Settings::default();
            s.cols = 8;
            s.color_kind = kind;
            let (_, _, cells) = convert(&img, &s);
            assert!(cells.iter().all(|c| c.color == CREAM_RGB), "{:?} {:?}", kind.name(), cells[0].color);
        }
    }

    #[test]
    fn presets_are_distinct_starting_points_cleared_by_any_tweak() {
        for (i, a) in Preset::ALL.iter().enumerate() {
            assert_eq!(Preset::matching(&a.settings()), Some(*a));
            for b in &Preset::ALL[i + 1..] {
                assert!(a.settings() != b.settings(), "{} = {}", a.name(), b.name());
                assert_ne!(a.name(), b.name());
            }
        }
        let mut s = Preset::Terminal.settings();
        s.cols += 1;
        assert_eq!(Preset::matching(&s), None);
    }

    #[test]
    fn preset_output_matches_its_name() {
        let solid = |v: u8| RgbaImage::from_pixel(40, 40, image::Rgba([v, v, v, 255]));
        let ramp = RgbaImage::from_fn(320, 200, |x, _| {
            let v = (x * 255 / 319) as u8;
            image::Rgba([v, v, v, 255])
        });
        let cells = |preset: Preset, img: &RgbaImage| convert(img, &preset.settings()).2;
        let inks = |cells: Vec<Cell>| {
            cells.into_iter().filter(|c| c.ch != ' ').map(|c| c.color).collect::<Vec<_>>()
        };

        // Blueprint: shadows are blue cells, not bare ground, and highlights pale.
        let shadow = cells(Preset::Blueprint, &solid(0));
        assert!(shadow.iter().all(|c| c.ch != ' '));
        assert!(shadow.iter().all(|c| c.color[2] > c.color[0] + 40 && c.color[2] > c.color[1] + 20));
        assert!(inks(cells(Preset::Blueprint, &solid(255))).iter().all(|c| c.iter().all(|&v| v > 0xd0)));

        let terminal = inks(cells(Preset::Terminal, &ramp));
        assert!(!terminal.is_empty() && terminal.iter().all(|c| c[1] > c[0] && c[1] > c[2]));

        let amber = inks(cells(Preset::AmberCrt, &ramp));
        assert!(!amber.is_empty() && amber.iter().all(|c| c[0] >= c[1] && c[1] >= c[2]));

        // Newsprint: drawn cells are paper, the ground between them the ink,
        // so a light tone shows more paper than a dark one.
        let news = cells(Preset::Newsprint, &ramp);
        assert!(inks(news.clone()).iter().all(|c| c.iter().all(|&v| v >= 0xc0)));
        let cols = Preset::Newsprint.settings().cols as usize;
        let paper_share = |band: std::ops::Range<usize>| {
            let band: Vec<_> = news.iter().enumerate().filter(|(i, _)| band.contains(&(i % cols))).collect();
            band.iter().filter(|(_, c)| c.ch != ' ').count() as f32 / band.len() as f32
        };
        assert!(paper_share(0..cols / 4) + 0.3 < paper_share(3 * cols / 4..cols));

        let portrait = cells(Preset::StipplePortrait, &ramp);
        assert!(portrait.iter().all(|c| c.ch == ' ' || (c.ch == STIPPLE_DOT && c.color == CREAM_RGB)));
    }
}
