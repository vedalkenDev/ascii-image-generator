use image::RgbaImage;

mod adaptive;
mod composition;
mod direction;
mod rhythm;
mod landmarks;
mod person;
mod shape;
mod face;
mod photo;
mod subject;
mod typeset;
use typeset::Screen;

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
pub(crate) const CREAM_RGB: [u8; 3] = [0xf4, 0xf3, 0xe8];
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
pub const DOT_SPAN: f32 = 2.0 / 3.0;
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

/// Printable ASCII in user-specified order. Zero padding is outside the alphabet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GlyphRamp([u8; 95]);

impl GlyphRamp {
    pub fn parse(text: &str) -> Option<Self> {
        let mut bytes = [0; 95];
        if !(2..=bytes.len()).contains(&text.len())
            || !text.bytes().all(|c| (b' '..=b'~').contains(&c))
            || text.bytes().all(|c| c == text.as_bytes()[0]) {
            return None;
        }
        bytes[..text.len()].copy_from_slice(text.as_bytes());
        Some(Self(bytes))
    }

    pub fn text(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap().trim_end_matches('\0')
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dither {
    Default,
    Off,
    Bayer,
    FloydSteinberg,
    Atkinson,
}

impl Dither {
    pub const ALL: [Self; 5] = [Self::Default, Self::Off, Self::Bayer, Self::FloydSteinberg, Self::Atkinson];

    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "Medium default",
            Self::Off => "Off",
            Self::Bayer => "Ordered Bayer",
            Self::FloydSteinberg => "Floyd–Steinberg",
            Self::Atkinson => "Atkinson",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColorKind {
    Source,
    Visor,
    Amber,
    Cream,
    Teal,
    Coral,
    Sage,
    Duo,
    Gradient,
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
            Self::Gradient => "Gradient",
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Visor,
    Blocks,
    Crt,
    Ansi,
    Dither,
    Hatch,
    Scan,
    Stipple,
}

impl Look {
    pub const ALL: [Look; 8] = [
        Look::Visor,
        Look::Blocks,
        Look::Crt,
        Look::Ansi,
        Look::Dither,
        Look::Hatch,
        Look::Scan,
        Look::Stipple,
    ];

    pub fn medium(self) -> &'static str {
        match self {
            Self::Blocks => "Blocks",
            Self::Visor => "Mosaic",
            Self::Ansi => "Letters",
            Self::Crt => "Symbols",
            Self::Dither => "Dither",
            Self::Hatch => "Lines",
            Self::Scan => "Scan",
            Self::Stipple => "Dots",
        }
    }

    pub fn set_medium(self, s: &mut Settings) {
        if self == s.look { return; }
        let palette = s.color_kind;
        self.apply(s);
        s.color_kind = palette;
        s.mark = if matches!(self, Self::Ansi | Self::Crt) { Mark::Chars } else { Mark::Cells };
        s.shade_cells = self == Self::Blocks;
    }

    #[cfg(test)]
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
        }
    }

    pub fn knob(self) -> (&'static str, std::ops::RangeInclusive<f32>) {
        match self {
            Self::Visor | Self::Blocks | Self::Dither | Self::Hatch => ("weight", 0.4..=4.0),
            Self::Crt | Self::Scan => ("glow", -0.5..=0.5),
            Self::Ansi => ("chroma", 0.0..=2.0),
            Self::Stipple => ("shadow", 0.0..=0.6),
        }
    }

    pub fn apply(self, s: &mut Settings) {
        s.look = self;
        s.custom_ramp = None;
        s.directional = false;
        s.charset = match self {
            Self::Visor | Self::Blocks | Self::Dither | Self::Hatch | Self::Scan | Self::Stipple => {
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
        };
        s.color = !matches!(self, Self::Crt);
        s.contrast = 1.0;
        s.saturation = 1.0;
        s.brightness = 0.0;
        s.stipple_shadow = STIPPLE_SHADOW;
        if matches!(self, Self::Crt) {
            s.saturation = 0.0;
        }
    }
}

/// Row-major stroke centres on the cropped image, low bit first in each byte.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Brush(pub [u8; 512]);

impl Brush {
    // Minimise along each axis once per tone pass. The two spacings differ
    // because a square mask covers the entire rectangular artwork.
    fn distances(&self, width: f32, height: f32) -> Vec<f32> {
        let mut distances = vec![f32::INFINITY; 64 * 64];
        for (y, row) in self.0.chunks_exact(8).enumerate() {
            if row == [0; 8] { continue; }
            let mut horizontal = [f32::INFINITY; 64];
            for bit in 0..64 {
                if row[bit / 8] & (1 << (bit % 8)) == 0 { continue; }
                for (x, dx) in horizontal.iter_mut().enumerate() {
                    *dx = dx.min((x.abs_diff(bit) as f32 * width / 64.0).powi(2));
                }
            }
            for (i, line) in distances.chunks_exact_mut(64).enumerate() {
                let dy2 = (i.abs_diff(y) as f32 * height / 64.0).powi(2);
                for (d, dx2) in line.iter_mut().zip(&horizontal) {
                    *d = d.min(dx2 + dy2);
                }
            }
        }
        for d in &mut distances { *d = d.sqrt(); }
        distances
    }

    fn distance_at(map: &[f32], u: f32, v: f32) -> f32 {
        let x = (u * 64.0 - 0.5).clamp(0.0, 63.0);
        let y = (v * 64.0 - 0.5).clamp(0.0, 63.0);
        let line = |row: usize| {
            let a = map[row * 64 + x.floor() as usize];
            let b = map[row * 64 + x.ceil() as usize];
            a + (b - a) * x.fract()
        };
        let a = line(y.floor() as usize);
        a + (line(y.ceil() as usize) - a) * y.fract()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Focus {
    pub brush: Option<Brush>,
    pub strength: f32,
    pub x: f32,
    pub y: f32,
    /// Fraction of the shorter image side, measured at half falloff.
    pub radius: f32,
}

impl Default for Focus {
    fn default() -> Self {
        Self { brush: None, strength: 0.0, x: 0.5, y: 0.5, radius: 0.3 }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Settings {
    pub adaptive: bool,
    pub focus: Focus,
    pub cols: u32,
    pub charset: Charset,
    pub custom_ramp: Option<GlyphRamp>,
    pub edge: f32,
    pub directional: bool,
    pub dither: Dither,
    pub gradient: [[u8; 3]; 3],
    pub mark: Mark,
    pub shade_cells: bool,
    pub visor_texture: f32,
    /// Stipple tone floor: cells at or below it get no dot.
    pub stipple_shadow: f32,
    /// Fine deterministic tonal grain, clamped to 0..1 during conversion.
    pub grain: f32,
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
            adaptive: false,
            focus: Focus::default(),
            cols: 500,
            charset: Charset::Blocks,
            custom_ramp: None,
            edge: 0.0,
            directional: false,
            dither: Dither::Default,
            gradient: [CHARCOAL_RGB, TEAL_RGB, CREAM_RGB],
            mark: Mark::Cells,
            shade_cells: false,
            visor_texture: 0.65,
            stipple_shadow: STIPPLE_SHADOW,
            grain: 0.0,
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

#[derive(Clone, Copy)]
pub struct Cell {
    pub ch: char,
    pub color: [u8; 3],
    pub paper: Option<[u8; 3]>,
    pub compact: bool,
}

pub(crate) fn grain_random(index: usize, salt: u32) -> f32 {
    let mut n = (index as u32).wrapping_add(salt).wrapping_mul(0x9e3779b9);
    n ^= n >> 16;
    n = n.wrapping_mul(0x85ebca6b);
    n ^= n >> 13;
    (n & 0xffffff) as f32 / 16777216.0
}

/// Detail the controls offer and sampling honours, in columns.
pub const COLUMNS: std::ops::RangeInclusive<u32> = 16..=700;

pub fn sampling_cols(s: &Settings) -> u32 {
    s.cols.clamp(*COLUMNS.start(), *COLUMNS.end())
}

pub struct Samples {
    pub cols: u32,
    pub rows: u32,
    pub rgb: Vec<[f32; 3]>,
    web: bool,
    contours: Option<Vec<[u8; 16]>>,
    map: Option<std::sync::Arc<adaptive::Map>>,
    weights: std::cell::OnceCell<adaptive::Weights>,
    levels: std::cell::OnceCell<Option<(f32, f32)>>,
    prepared: std::cell::RefCell<Option<(ToneKey, Vec<Tone>)>>,
}

type Tone = ([f32; 3], f32);

#[derive(PartialEq)]
struct ToneKey {
    print_screen: bool,
    automatic_ink: bool,
    adaptive: bool,
    focus: Focus,
    spectrum: bool,
    mark: Mark,
    adjustments: [f32; 7],
    invert: bool,
    auto_levels: bool,
}

impl Samples {
    fn new(cols: u32, rows: u32, rgb: Vec<[f32; 3]>) -> Self {
        Self { cols, rows, rgb, web: false, contours: None, map: None, weights: Default::default(), levels: Default::default(), prepared: Default::default() }
    }

    // One scratch buffer per sampling grid. Palette edits and changes to
    // mark placement can reuse adjusted RGB and luminance without a new pass.
    fn tones(&self, s: &Settings) -> std::cell::Ref<'_, [Tone]> {
        let automatic_ink = s.auto_levels && !s.invert && s.grain == 0.0 && s.custom_ramp.is_none()
            && s.mark == Mark::Chars && s.dither == Dither::Default && s.charset == Charset::Alphanumeric;
        let key = ToneKey {
            print_screen: Screen::select(self.web, s).is_some(),
            automatic_ink,
            adaptive: s.adaptive,
            focus: s.focus,
            spectrum: s.look == Look::Visor,
            mark: s.mark,
            adjustments: [s.saturation, s.brightness, s.contrast, s.tone_gamma, s.tone_brightness, s.tone_contrast, s.grain],
            invert: s.invert, auto_levels: s.auto_levels,
        };
        if self.prepared.borrow().as_ref().is_none_or(|(saved, _)| *saved != key) {
            let levels = if s.auto_levels { *self.levels.get_or_init(|| sample_levels(self)) } else { None };
            let mut cache = self.prepared.borrow_mut();
            let mut values = cache.take().map(|(_, v)| v).unwrap_or_default();
            values.clear();
            let scene = self.map.as_ref().and_then(|map| map.scene)
                .filter(|_| key.print_screen && s.adaptive && s.auto_levels && s.mark == Mark::Chars);
            if let Some(scene) = scene {
                values.extend(self.rgb.iter().enumerate().map(|(i, &rgb)| {
                    let density = scene.density(rgb);
                    // Density controls the letters. Spectrum mix still needs the photograph.
                    let tone = sample_tone([density; 3], s, None, i).1;
                    (adjust_tone(enhance(rgb, s), s), tone)
                }));
            } else if key.print_screen {
                // A strong ink already brightens the print. Keep the darkest and
                // lightest stops anchored when metering a low-key photograph.
                let range = levels.map(|(lo, hi)| (lo.min(0.10), hi.max(0.86)));
                values.extend(self.rgb.iter().enumerate().map(|(i, &rgb)| sample_tone(rgb, s, range, i)));
            } else if let Some(range) = levels.filter(|_| self.web) {
                photo::prepare(self, s, range, &mut values);
            } else {
                values.extend(self.rgb.iter().enumerate().map(|(i, &rgb)| sample_tone(rgb, s, levels, i)));
            }
            if scene.is_none() && s.adaptive && s.focus.strength == 0.0 {
                if let Some(map) = &self.map {
                    let weights = self.weights.get_or_init(|| map.weights(&self.rgb, self.cols as usize));
                    weights.distribute(&mut values, self.cols, s.invert);
                    if automatic_ink {
                        weights.quiet_background(&mut values);
                    }
                }
            }
            if s.focus.strength > 0.0 {
                soften_background(&mut values, self.cols as usize, s);
            }
            *cache = Some((key, values));
        }
        std::cell::Ref::map(self.prepared.borrow(), |entry| entry.as_ref().unwrap().1.as_slice())
    }
}

// Filter before glyph placement so colours, contours and marks agree. Keep
// just three horizontally filtered rows for the vertical pass.
fn soften_background(tones: &mut [Tone], cols: usize, s: &Settings) {
    let focus = &s.focus;
    let rows = tones.len() / cols;
    let height = rows as f32 / s.mark.aspect();
    let brush = focus.brush.as_ref().map(|b| b.distances(cols as f32, height));
    let radius = focus.radius * height.min(cols as f32);
    let horizontal = |line: &mut [[f32; 3]], row: &[Tone]| {
        for (x, out) in line.iter_mut().enumerate() {
            let left = row[x.saturating_sub(1)].0;
            let right = row[(x + 1).min(cols - 1)].0;
            *out = std::array::from_fn(|c| (left[c] + 2.0 * row[x].0[c] + right[c]) * 0.25);
        }
    };
    let mut first = vec![[0.0; 3]; cols];
    horizontal(&mut first, &tones[..cols]);
    let mut lines = [first.clone(), first, vec![[0.0; 3]; cols]];
    for y in 0..rows {
        let next = (y + 1).min(rows - 1) * cols;
        horizontal(&mut lines[2], &tones[next..next + cols]);
        let dy = (y as f32 + 0.5) / s.mark.aspect() - focus.y * height;
        for x in 0..cols {
            let distance = if let Some(map) = &brush {
                Brush::distance_at(map, (x as f32 + 0.5) / cols as f32, (y as f32 + 0.5) / rows as f32)
            } else {
                let dx = x as f32 + 0.5 - focus.x * cols as f32;
                (dx * dx + dy * dy).sqrt()
            };
            let t = (distance / radius - 0.5).clamp(0.0, 1.0);
            if t == 0.0 { continue; }
            let amount = focus.strength * t * t * (3.0 - 2.0 * t);
            let (rgb, tone) = &mut tones[y * cols + x];
            for (c, value) in rgb.iter_mut().enumerate() {
                let smooth = (lines[0][x][c] + 2.0 * lines[1][x][c] + lines[2][x][c]) * 0.25;
                *value += amount * (smooth - *value);
            }
            let luminance = luma(*rgb);
            *tone = if s.invert { 1.0 - luminance } else { luminance };
        }
        lines.rotate_left(1);
    }
}

/// Longest edge kept for repeated sampling.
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

// A decoded image can be only one pixel wide. Limit the working set before
// allocating RGB samples, tones and cells. Keep the requested slider value
// for the next image. The status and export use the actual grid.
const MAX_CELLS: u32 = 2 * 1024 * 1024;

fn sample_size(img: &RgbaImage, s: &Settings) -> (u32, u32) {
    let aspect = img.width().max(1) as f32 / img.height().max(1) as f32;
    let mut cols = sampling_cols(s);
    loop {
        let rows = ((cols as f32 / aspect) * s.mark.aspect()).round().max(1.0) as u32;
        if cols == 1 || (rows <= MAX_CELLS / cols && rows <= (16383.0 * s.mark.aspect()) as u32) {
            return (cols, rows);
        }
        cols -= 1;
    }
}

/// Keep the last two web grids within one sample budget for style switches.
#[derive(Default)]
pub struct SampleCache {
    map: Option<std::sync::Arc<adaptive::Map>>,
    source_gen: u64,
    grids: [Option<Samples>; 2],
}

impl SampleCache {
    pub fn get(&mut self, source_gen: u64, img: &RgbaImage, s: &Settings, web: bool) -> &Samples {
        if self.source_gen != source_gen {
            self.grids = [None, None];
            self.map = None;
            self.source_gen = source_gen;
        }
        let (cols, rows) = sample_size(img, s);
        let contours = web && measure_contours(img, cols, rows, s);
        let matches = |g: &Samples| (g.cols, g.rows, g.web, g.contours.is_some()) == (cols, rows, web, contours);
        if !self.grids[0].as_ref().is_some_and(matches) {
            self.grids.swap(0, 1);
            if !self.grids[0].as_ref().is_some_and(matches) {
                self.grids[0] = None;
            }
            if !web || self.grids[1].as_ref().is_some_and(|g| g.cols * g.rows + cols * rows > MAX_CELLS) {
                self.grids[1] = None;
            }
        }
        let grid = self.grids[0].get_or_insert_with(|| sample_at(img, cols, rows, web, s));
        if web && s.adaptive && grid.map.is_none() {
            grid.map = Some(self.map.get_or_insert_with(|| adaptive::Map::new(img).into()).clone());
        }
        grid
    }
}

pub fn sample_image(img: &RgbaImage, s: &Settings) -> Samples {
    sample_grid(img, s, cfg!(target_arch = "wasm32"))
}

fn sample_grid(img: &RgbaImage, s: &Settings, web: bool) -> Samples {
    let (cols, rows) = sample_size(img, s);
    let mut grid = sample_at(img, cols, rows, web, s);
    if web && s.adaptive {
        grid.map = Some(adaptive::Map::new(img).into());
    }
    grid
}

fn measure_contours(img: &RgbaImage, cols: u32, rows: u32, s: &Settings) -> bool {
    // Fixed tonal letters never consult the sixteen subcell contour samples.
    s.mark == Mark::Chars && img.width() >= 2 * cols && img.height() >= 2 * rows
        && Screen::select(true, s) != Some(Screen::Type)
}

fn sample_at(img: &RgbaImage, cols: u32, rows: u32, web: bool, s: &Settings) -> Samples {
    if web {
        let measure = measure_contours(img, cols, rows, s);
        let (rgb, contours) = photo::area_samples(img, cols, rows, measure);
        let mut grid = Samples::new(cols, rows, rgb);
        grid.contours = contours;
        grid.web = true;
        return grid;
    }
    let cell_w = img.width() as f32 / cols as f32;
    let cell_h = img.height() as f32 / rows as f32;
    let mut rgb = Vec::with_capacity((cols as usize) * (rows as usize));
    for y in 0..rows {
        for x in 0..cols {
            let color = sample(img, x, y, cell_w, cell_h);
            rgb.push(color);
        }
    }
    Samples::new(cols, rows, rgb)
}

fn neighbours(tones: &[Tone], i: usize, cols: usize) -> [f32; 4] {
    let center = tones[i].1;
    let x = i % cols;
    let left = if x == 0 { center } else { tones[i - 1].1 };
    let right = if x + 1 == cols { center } else { tones[i + 1].1 };
    let up = if i < cols { center } else { tones[i - cols].1 };
    let down = tones.get(i + cols).map_or(center, |t| t.1);
    [left, right, up, down]
}

// Sharpen across the stronger local gradient. A flat region or a straight
// tone ramp has zero residual, so increasing the strength leaves it alone.
fn edge_detail(center: f32, [left, right, up, down]: [f32; 4]) -> f32 {
    let gx = (right - left).abs();
    let gy = (down - up).abs();
    let across = if gx + gy > 0.0 {
        ((left + right) * gx + (up + down) * gy) / (2.0 * (gx + gy))
    } else {
        (left + right + up + down) * 0.25
    };
    center - across
}

// The tangent is perpendicular to the luminance gradient. Bin it at
// half-angles of 22.5 degrees, independent of which side is brighter.
fn tangent([left, right, up, down]: [f32; 4]) -> Option<char> {
    let (gx, gy) = (right - left, down - up);
    if gx * gx + gy * gy < 0.2 * 0.2 {
        return None;
    }
    let axis = std::f32::consts::SQRT_2 - 1.0;
    Some(if gy.abs() <= axis * gx.abs() { '|' }
        else if gx.abs() <= axis * gy.abs() { '-' }
        else if gx * gy > 0.0 { '/' } else { '\\' })
}

pub fn convert_samples(samples: &Samples, s: &Settings) -> (u32, u32, Vec<Cell>) {
    let map = samples.map.as_deref().filter(|_| s.adaptive);
    let screen = Screen::select(samples.web, s);
    let ink = screen.and_then(|screen| screen.ink(s));
    let shade_type = screen == Some(Screen::Type) && s.adaptive && ink.is_some();
    let ink_balance = match map.and_then(|m| m.scene) {
        Some(adaptive::Scene::Landscape { .. } | adaptive::Scene::OpenSky { .. }) if s.auto_levels => 1.0,
        // Fade the correction out as portrait letters become small.
        _ => ((128.0 - samples.cols as f32) / 48.0).clamp(0.0, 1.0),
    };
    let paper = screen.and_then(|screen| screen.paper(s));
    let manual_direction = s.directional;
    let resolved = map.filter(|_| screen.is_none()).map(|m| m.settings(*s));
    let s = resolved.as_ref().unwrap_or(s);
    let custom = s.custom_ramp.as_ref().map(|r| r.text().chars().collect::<Vec<_>>());
    let ramp = custom.as_deref().unwrap_or_else(|| {
        if samples.web && s.auto_levels && s.mark == Mark::Chars && s.dither == Dither::Default {
            photo::ink_ramp(s.charset)
        } else {
            s.charset.ramp()
        }
    });
    let dots = s.look == Look::Stipple;
    let explicit = s.dither != Dither::Default;
    // A shaded cell already darkens its lowest glyph. Dropping the blank
    // keeps shadow detail. Binary media instead use empty/full occupancy.
    let glyph_ramp: &[char] = match ramp {
        _ if dots => &[' ', STIPPLE_DOT],
        _ if explicit && matches!(s.look, Look::Dither | Look::Hatch) => &[' ', '█'],
        [' ', rest @ ..] if s.mark == Mark::Cells && s.shade_cells && !rest.is_empty() => rest,
        _ => ramp,
    };
    let prepared = samples.tones(s);
    let cols = samples.cols as usize;
    if shade_type {
        // Automatic letters use only luminance. The same four neighbours
        // determine both the edge adjustment and the light within a band.
        let cells = prepared.iter().enumerate().map(|(i, &(_, y))| {
            let adjacent = neighbours(&prepared, i, cols);
            let detail = edge_detail(y, adjacent);
            let step = if s.edge == 0. { y } else {
                (y + s.edge * detail).clamp(0., 1.)
            };
            let (ch, coverage) = if ink_balance == 0. {
                (Screen::solid_letter(step), 1.)
            } else {
                Screen::Type.glyph(0, 0, step)
            };
            let detail = if s.edge == 0. { detail } else { edge_detail(step, adjacent) };
            let light = ((step + (0.65 * detail).clamp(-0.12, 0.12) - 0.08) / 0.71).clamp(0., 1.);
            let shade = light * (1.0 + light * (1.0 - light));
            let balanced = shade * (1.0 + ink_balance * (coverage - 1.0));
            Cell { compact: true, paper, ch, color: [(255.0 * balanced).round() as u8; 3] }
        }).collect();
        return (samples.cols, samples.rows, cells);
    }
    let source_steps = s.mark == Mark::Cells && s.shade_cells && s.color_kind == ColorKind::Source && s.color && !s.invert;
    let direction = match screen {
        Some(Screen::Type | Screen::Scan) => None,
        _ => direction::Direction::new(samples, s),
    };
    let match_shapes = direction.is_some() && !manual_direction && s.mark == Mark::Chars
        && s.charset != Charset::Blocks;
    let contours = samples.contours.as_deref().filter(|_| match_shapes);
    let tone = |i: usize| {
        let (rgb, yv) = prepared[i];
        // Saturated colours would nearly disappear under luma-only shading.
        let t = if source_steps && !dots { rgb.into_iter().fold(0.0, f32::max) } else { yv };
        let step = if s.edge == 0.0 { t } else {
            (t + s.edge * edge_detail(yv, neighbours(&prepared, i, cols))).clamp(0.0, 1.0)
        };
        direction.as_ref().map_or(step, |d| d.density(samples, &prepared, i, step))
    };
    let steps = (glyph_ramp.len() - 1) as f32;
    let mut levels = None;
    if dots || matches!(s.dither, Dither::FloydSteinberg | Dither::Atkinson) {
        let mut values: Vec<f32> = (0..prepared.len()).map(tone).collect();
        if dots {
            stipple_levels(&mut values, s.stipple_shadow);
        }
        let method = if explicit { s.dither } else { Dither::Atkinson };
        if matches!(method, Dither::FloydSteinberg | Dither::Atkinson) {
            diffuse(&mut values, cols, steps, method, s.look == Look::Scan);
        }
        levels = Some(values);
    }
    let mut out = Vec::with_capacity(samples.rgb.len());
    for (i, &(rgb, yv)) in prepared.iter().enumerate() {
        let x = i as u32 % samples.cols;
        let y = i as u32 / samples.cols;
        let step = levels.as_ref().map_or_else(|| tone(i), |v| v[i]);
        if let Some(screen) = screen {
            // Pair each visible scanline with its skipped row to retain fine highlights.
            let (step, source) = if screen == Screen::Scan && y % 2 == 0 && i + cols < prepared.len() {
                let below = tone(i + cols);
                if below > step { (below, i + cols) } else { (step, i) }
            } else { (step, i) };
            let (rgb, yv) = prepared[source];
            let step = match screen {
                Screen::Scan | Screen::Newsprint if s.auto_levels => {
                    // Sharpen the selected source row before screening, including skipped highlights.
                    let detail = edge_detail(yv, neighbours(&prepared, source, cols));
                    let gain = if screen == Screen::Scan { 0.75 } else { 0.35 };
                    step + (gain * detail).clamp(-0.14, 0.14)
                }
                _ => step,
            };
            let ch = screen.glyph(x, y, step).0;
            let color = match (screen, ink) {
                (Screen::Newsprint | Screen::Scan, Some(color)) if s.color_kind == ColorKind::Visor => {
                    lerp_u8(color, to_u8(rgb), s.spectrum_mix)
                }
                (_, Some(color)) => color,
                _ => render_color(true, s, rgb, yv),
            };
            out.push(Cell { compact: false, paper, ch, color });
            continue;
        }
        let ch = if s.look == Look::Scan && y % 2 == 1 {
            ' '
        } else if explicit || dots {
            let offset = if s.dither == Dither::Bayer { 7.5 / 16.0 - bayer4(x, y) } else { 0.0 };
            glyph_ramp[(step * steps + offset).round().clamp(0.0, steps) as usize]
        } else if let Some(mark) = direction.as_ref().and_then(|d| d.screen(x, y, step, &prepared, cols)) {
            mark
        } else {
            let step = if s.mark == Mark::Cells && s.shade_cells && s.look != Look::Visor {
                step + (bayer4(x, y) - 7.5 / 16.0) / glyph_ramp.len() as f32
            } else { step };
            glyph(s, glyph_ramp, x, y, step)
        };
        let ch = if s.directional {
            tangent(neighbours(&prepared, i, cols))
                .filter(|c| custom.is_none() || ramp.contains(c))
                .unwrap_or(ch)
        } else { ch };
        let ch = match contours {
            Some(patches) if s.charset == Charset::Punctuation => shape::punctuation(&patches[i], ch),
            Some(patches) => shape::matched(&patches[i], ch),
            None if match_shapes && !s.directional => shape::ridge(&prepared, i, cols, ch),
            None => ch,
        };
        out.push(Cell { compact: false, paper: None, ch, color: shaded_color(samples.web, s, rgb, yv, ch) });
    }
    if let Some(patches) = contours.filter(|_| s.charset == Charset::Alphanumeric) {
        shape::refine(&mut out, cols, &prepared, |i| patches[i]);
    }
    if direction.is_some() && s.mark == Mark::Chars && !s.directional
        && matches!(s.charset, Charset::Alphanumeric | Charset::Punctuation) {
        rhythm::compose(&mut out, cols, &prepared, glyph_ramp);
    }
    if screen.is_none() {
        composition::balance(samples, s, &mut out);
    }
    (samples.cols, samples.rows, out)
}

fn sample_tone(sampled: [f32; 3], s: &Settings, levels: Option<(f32, f32)>, index: usize) -> ([f32; 3], f32) {
    let sampled = if let Some((low, high)) = levels {
        sampled.map(|v| ((v - low) / (high - low)).clamp(0.0, 1.0))
    } else { sampled };
    let mut rgb = adjust_tone(enhance(sampled, s), s);
    if s.grain > 0.0 {
        let offset = (grain_random(index, 211) - 0.5) * 0.16 * s.grain.clamp(0.0, 1.0);
        rgb = rgb.map(|v| (v + offset).clamp(0.0, 1.0));
    }
    let y = luma(rgb);
    (rgb, if s.invert { 1.0 - y } else { y })
}

fn shaded_color(web: bool, s: &Settings, rgb: [f32; 3], yv: f32, ch: char) -> [u8; 3] {
    let mut color = render_color(web, s, rgb, yv);
    if s.mark == Mark::Cells && s.shade_cells && ch != ' ' {
        let ramp = s.charset.ramp();
        let coverage = ramp.iter().position(|&value| value == ch)
            .map(|index| index as f32 / ramp.len().saturating_sub(1).max(1) as f32)
            .unwrap_or(1.0);
        color = lerp_u8(GROUND_RGB, color, coverage.sqrt());
    }
    color
}

/// Reuse glyphs for palette-only edits. `cells` must be the conversion of
/// `samples` under `previous`. Return None when glyph reuse is uncertain.
pub fn recolour(samples: &Samples, previous: &Settings, next: &Settings, cells: &[Cell]) -> Option<Vec<Cell>> {
    if Screen::select(samples.web, previous).is_some() || Screen::select(samples.web, next).is_some() {
        return None;
    }
    let mut comparable = *next;
    comparable.color_kind = previous.color_kind;
    comparable.color = previous.color;
    comparable.filter_strength = previous.filter_strength;
    comparable.spectrum_shift = previous.spectrum_shift;
    comparable.spectrum_range = previous.spectrum_range;
    comparable.spectrum_mix = previous.spectrum_mix;
    comparable.duo_ink = previous.duo_ink;
    comparable.duo_paper = previous.duo_paper;
    comparable.gradient = previous.gradient;
    let source_steps = |s: &Settings| s.mark == Mark::Cells && s.shade_cells
        && s.color_kind == ColorKind::Source && s.color && !s.invert;
    if comparable != *previous
        || source_steps(previous) != source_steps(next)
        || samples.cols != sampling_cols(next) || samples.rows == 0
        || samples.cols as usize * samples.rows as usize != samples.rgb.len()
        || cells.len() != samples.rgb.len() {
        return None;
    }
    let resolved = samples.map.as_deref().filter(|_| next.adaptive).map(|m| m.settings(*next));
    let next = resolved.as_ref().unwrap_or(next);
    let mut out: Vec<_> = samples.tones(next).iter().zip(cells).map(|(&(rgb, yv), cell)| {
        Cell { compact: false, paper: None, ch: cell.ch, color: shaded_color(samples.web, next, rgb, yv, cell.ch) }
    }).collect();
    composition::balance(samples, next, &mut out);
    Some(out)
}

/// The recipe carries intent. Resolve exposure and structure against the current crop.
pub fn automatic_style(cols: u32) -> (crate::style::Style, Settings) {
    let style = crate::style::Style::Colour;
    let mut s = style.settings(cols);
    Look::Ansi.set_medium(&mut s);
    s.adaptive = true;
    (style, s)
}

#[cfg(test)]
fn automatic_photo(img: &RgbaImage, cols: u32) -> (crate::style::Style, Settings) {
    let (style, s) = automatic_style(cols);
    (style, adaptive::resolve(s, &subject::analyse(img)))
}

#[cfg(any(test, not(target_arch = "wasm32")))]
/// Choose a public style and tune its tone using a bounded image analysis.
/// Detail remains at the normal default until the user changes it.
pub fn suggest(img: &RgbaImage) -> Settings {
    use crate::style::Style;
    if img.width() == 0 || img.height() == 0 { return Style::lead(); }
    let width = img.width().min(128);
    let height = img.height().min(128);
    let mut tones: Vec<f32> = Vec::with_capacity((width * height) as usize);
    let (mut sum, mut squares, mut chroma, mut detail) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut visible = 0.0;
    for y in 0..height {
        for x in 0..width {
            let px = (x as u64 * (img.width() - 1) as u64 / (width - 1).max(1) as u64) as u32;
            let py = (y as u64 * (img.height() - 1) as u64 / (height - 1).max(1) as u64) as u32;
            let p = img.get_pixel(px, py);
            let alpha = p[3] as f32 / 255.0;
            let rgb = [p[0], p[1], p[2]].map(|v| v as f32 / 255.0 * alpha);
            let tone = luma(rgb);
            sum += tone;
            squares += tone * tone;
            visible += alpha;
            chroma += rgb.into_iter().fold(0.0, f32::max) - rgb.into_iter().fold(1.0, f32::min);
            let i = tones.len();
            if x > 0 { detail += (tone - tones[i - 1]).abs(); }
            if y > 0 { detail += (tone - tones[i - width as usize]).abs(); }
            tones.push(tone);
        }
    }
    if visible == 0.0 { return Style::lead(); }
    let count = tones.len() as f32;
    let mean = sum / count;
    let spread = (squares / count - mean * mean).max(0.0).sqrt();
    let edges = ((width - 1) * height + (height - 1) * width).max(1) as f32;
    let detail = detail / edges;
    let style = if chroma / visible > 0.12 {
        Style::Colour
    } else if detail > 0.16 {
        Style::Newsprint
    } else if spread < 0.10 {
        Style::Spectrum
    } else if mean < 0.3 {
        Style::AmberCrt
    } else if detail < 0.025 {
        Style::Stipple
    } else {
        Style::Hatch
    };
    let mut s = style.settings(Settings::default().cols);
    s.tone_gamma = if mean < 0.35 { 1.2 } else if mean > 0.7 { 0.85 } else { 1.0 };
    s.tone_contrast = if spread < 0.1 { 1.1 } else if spread > 0.32 { 0.9 } else { 1.0 };
    s
}

fn sample_levels(samples: &Samples) -> Option<(f32, f32)> {
    if samples.rgb.is_empty() {
        return None;
    }
    let mut histogram = [0usize; 256];
    for &rgb in &samples.rgb {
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
    let min_span = if samples.web { 8 } else { 2 };
    if high < low + min_span { return None; }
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

fn stipple_levels(values: &mut [f32], shadow: f32) {
    let shadow = shadow.clamp(0.0, 0.95);
    for t in values {
        // A negative sentinel keeps deep shadows empty even when adjacent
        // cells send positive error into them.
        *t = if *t <= shadow { f32::NEG_INFINITY }
            else { ((*t - shadow) / (1.0 - shadow)).powf(STIPPLE_LIFT) };
    }
}

/// Serpentine traversal mirrors the kernel on alternating rows. Atkinson
/// distributes six eighths of the residual, Floyd–Steinberg all of it.
fn diffuse(values: &mut [f32], cols: usize, steps: f32, method: Dither, scan: bool) {
    let kernel: &[(isize, usize, f32)] = match method {
        Dither::FloydSteinberg => &[(1, 0, 7./16.), (-1, 1, 3./16.), (0, 1, 5./16.), (1, 1, 1./16.)],
        Dither::Atkinson => &[(1, 0, 0.125), (2, 0, 0.125), (-1, 1, 0.125),
            (0, 1, 0.125), (1, 1, 0.125), (0, 2, 0.125)],
        _ => return,
    };
    let stride = if scan { 2 } else { 1 };
    for (row, y) in (0..values.len() / cols).step_by(stride).enumerate() {
        let dir = if row % 2 == 0 { 1 } else { -1 };
        for i in 0..cols {
            let x = if dir > 0 { i } else { cols - 1 - i };
            let at = y * cols + x;
            let tone = values[at];
            if tone == f32::NEG_INFINITY {
                values[at] = 0.0;
                continue;
            }
            let quantized = (tone * steps).round().clamp(0.0, steps) / steps;
            values[at] = quantized;
            for &(dx, dy, weight) in kernel {
                let nx = x as isize + dx * dir;
                if (0..cols as isize).contains(&nx) {
                    if let Some(next) = values.get_mut((y + dy * stride) * cols + nx as usize) {
                        *next += (tone - quantized) * weight;
                    }
                }
            }
        }
    }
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

fn sample(img: &RgbaImage, cx: u32, cy: u32, cw: f32, ch: f32) -> [f32; 3] {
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
    for y in (y0 as usize..y1 as usize).step_by(sy) {
        let row = &raw[y * stride..(y + 1) * stride];
        for x in (x0 as usize..x1 as usize).step_by(sx) {
            let p = &row[x * 4..x * 4 + 4];
            let a = p[3] as u32;
            acc[0] += p[0] as u32 * a;
            acc[1] += p[1] as u32 * a;
            acc[2] += p[2] as u32 * a;
            n += 1;
        }
    }
    if n == 0 {
        return [0.0; 3];
    }
    let scale = 1.0 / (n as f32 * 255.0 * 255.0);
    acc.map(|v| v as f32 * scale)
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

fn spectrum_position(s: &Settings, tone: f32) -> f32 {
    if s.spectrum_shift == 0.0 && s.spectrum_range == 1.0 {
        tone
    } else {
        ((tone - 0.5) * s.spectrum_range.clamp(0.0, 2.0) + 0.5 + s.spectrum_shift).clamp(0.0, 1.0)
    }
}

fn web_palette(kind: ColorKind) -> Option<[[u8; 3]; 3]> {
    Some(match kind {
        ColorKind::Visor => [[15, 7, 60], [30, 89, 255], [255, 255, 255]],
        ColorKind::Amber => [[39, 12, 2], [255, 115, 9], [255, 239, 193]],
        ColorKind::Teal => [[2, 27, 35], [4, 210, 179], [193, 255, 228]],
        ColorKind::Coral => [[45, 4, 15], [255, 62, 39], [255, 217, 191]],
        ColorKind::Sage => [[9, 28, 17], [126, 191, 94], [249, 248, 217]],
        ColorKind::Cream => [[24, 23, 25], [196, 184, 159], [255, 248, 228]],
        ColorKind::Source | ColorKind::Duo | ColorKind::Gradient => return None,
    })
}

fn render_color(web: bool, s: &Settings, rgb: [f32; 3], tone: f32) -> [u8; 3] {
    let dots = s.look == Look::Stipple;
    let full_ink_tone = if dots && s.color_kind != ColorKind::Gradient { 1.0 } else { tone };
    if web {
        // Dots carry tone through density. Use the ink stop instead of washing
        // every palette out to its highlight.
        let Some([dark, ink, bright]) = web_palette(s.color_kind) else {
            return cell_color(s, rgb, full_ink_tone);
        };
        const INK: f32 = 0.65;
        let mut y = if dots && s.color_kind != ColorKind::Cream { INK } else { full_ink_tone };
        if s.mark == Mark::Chars && !matches!(s.look, Look::Stipple | Look::Scan | Look::Dither) {
            // Letters already thin out in shadow. Reach the ink near halfway,
            // borrowing a little highlight for inks darker than mid-grey.
            let ink_light = luma(ink.map(f32::from)) / 255.0;
            let mid = INK + (1.0 - INK) * (0.5 - ink_light).max(0.0);
            let distance = 2.0 * y - 1.0;
            y = if y < 0.5 {
                mid * (1.0 - distance * distance)
            } else {
                mid + (1.0 - mid) * distance * distance
            };
        }
        let strength = s.filter_strength.clamp(0.0, 1.0);
        match s.color_kind {
            ColorKind::Visor => {
                // Sparse blue dots need a lighter ink against the dark canvas.
                y = spectrum_position(s, if dots { 0.79 } else { y });
            }
            ColorKind::Cream => y += (y.sqrt() - y) * strength,
            ColorKind::Teal | ColorKind::Coral => {
                if dots {
                    return lerp_u8(ink, bright, 0.18 * (1.0 - strength));
                }
                y *= 1.0 - strength * (1.0 - INK);
            }
            _ => {}
        }
        let color = if y <= INK {
            lerp_u8(dark, ink, y / INK)
        } else {
            lerp_u8(ink, bright, (y - INK) / (1.0 - INK))
        };
        return if s.color_kind == ColorKind::Visor && s.spectrum_mix != 0.0 {
            lerp_u8(color, to_u8(rgb), s.spectrum_mix)
        } else { color };
    }
    cell_color(s, rgb, full_ink_tone)
}

fn cell_color(s: &Settings, rgb: [f32; 3], yv: f32) -> [u8; 3] {
    let base = match s.color_kind {
        ColorKind::Visor => {
            let spectrum = visor_rgb(spectrum_position(s, yv));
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
        ColorKind::Gradient => {
            let [dark, mid, light] = s.gradient;
            if yv < 0.5 { lerp_u8(dark, mid, yv * 2.0) }
            else { lerp_u8(mid, light, yv * 2.0 - 1.0) }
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
pub fn palette_swatch(web: bool, s: &Settings, kind: ColorKind, t: f32) -> [u8; 3] {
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
    if web { render_color(true, &s, rgb, t) } else { cell_color(&s, rgb, t) }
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
    fn character_directions_follow_edge_tangents_and_respect_the_ramp() {
        let mut s = crate::style::Style::Terminal.settings(16);
        s.auto_levels = false;
        s.directional = true;
        for (dx, dy, want) in [(1, 0, '|'), (0, 1, '-'), (1, 1, '/'), (1, -1, '\\')] {
            for sign in [-1, 1] {
                let rgb = (0..25).map(|i| {
                    let distance = (i % 5 - 2) * dx + (i / 5 - 2) * dy;
                    [if distance * sign >= 0 { 0.8 } else { 0.2 }; 3]
                }).collect();
                let grid = Samples::new(5, 5, rgb);
                s.custom_ramp = GlyphRamp::parse(r" -|/\#");
                assert_eq!(convert_samples(&grid, &s).2[12].ch, want);
                s.custom_ramp = GlyphRamp::parse(".#");
                let cells = convert_samples(&grid, &s).2;
                assert_eq!(cells[12].ch, '#');
                assert!(cells.iter().all(|c| ".#".contains(c.ch)));
            }
        }
        s.custom_ramp = GlyphRamp::parse(r" -|/\#");
        let flat = Samples::new(5, 5, vec![[0.99; 3]; 25]);
        assert!(convert_samples(&flat, &s).2.iter().all(|c| c.ch == '#'));
    }

    #[test]
    fn focus_keeps_the_subject_and_gradually_smooths_distant_marks_and_colour() {
        let grid = Samples::new(41, 41, (0..41 * 41).map(|i| [(i % 2) as f32; 3]).collect());
        let mut s = crate::style::Style::Colour.settings(41);
        s.shade_cells = false;
        s.auto_levels = false;
        let original = convert_samples(&grid, &s).2;
        let centre = 20 * 41 + 20;
        s.focus.radius = 0.28;
        s.focus.strength = 1.0;
        let focused = convert_samples(&grid, &s).2;
        assert_same_cells(&original[centre - 4..=centre + 4], &focused[centre - 4..=centre + 4]);
        let red = |dx: usize| focused[centre + dx].color[0];
        assert!(red(4) < red(10) && red(10) < red(14) && red(14) < red(18));
        assert_eq!(focused[centre + 18].color, focused[centre + 19].color);
        assert_eq!(focused[centre + 18].ch, focused[centre + 19].ch);
        assert_ne!(original[centre + 18].ch, original[centre + 19].ch);

        s.focus.x = 0.95;
        let moved = convert_samples(&grid, &s).2;
        assert_same_cells(&original[centre + 18..=centre + 19], &moved[centre + 18..=centre + 19]);
        assert_eq!(moved[centre].color, moved[centre+1].color);
        s.focus.strength = 0.0;
        assert_same_cells(&original, &convert_samples(&grid, &s).2);
    }

    #[test]
    fn painted_focus_preserves_two_subjects_and_softens_the_gap() {
        let grid = Samples::new(64, 64, (0..4096).map(|i| [(i % 2) as f32; 3]).collect());
        let mut s = crate::style::Style::Colour.settings(64);
        s.auto_levels = false;
        s.shade_cells = false;
        let original = convert_samples(&grid, &s).2;
        let mut brush = Brush([0; 512]);
        for y in 16..48 {
            brush.0[y * 8 + 1] = 1;
            brush.0[y * 8 + 7] = 1;
        }
        s.focus.brush = Some(brush);
        s.focus.radius = 0.125;
        s.focus.strength = 1.0;
        let painted = convert_samples(&grid, &s).2;
        for x in [8, 56] {
            let i = 32 * 64 + x;
            assert_same_cells(&original[i..i + 2], &painted[i..i + 2]);
        }
        let red = |x: usize| painted[32 * 64 + x].color[0];
        assert!(red(8) < red(16) && red(16) < red(32));
        assert_eq!(red(32), red(33));
        s.focus.strength = 0.0;
        assert_same_cells(&original, &convert_samples(&grid, &s).2);
    }

    #[test]
    fn character_edge_emphasis_separates_similar_tones_only_near_a_boundary() {
        let mut s = crate::style::Style::Terminal.settings(16);
        s.auto_levels = false;
        s.custom_ramp = GlyphRamp::parse(".#");
        let grid = Samples::new(5, 1, [0.1, 0.43, 0.55, 0.55, 0.55].map(|v| [v; 3]).to_vec());
        let text = |s: &Settings| convert_samples(&grid, s).2.iter().map(|c| c.ch).collect::<String>();
        assert_eq!(text(&s), "..###");
        s.edge = 1.0;
        assert_eq!(text(&s), ".####");
    }

    #[test]
    fn character_dithers_have_distinct_repeatable_patterns() {
        let mut s = crate::style::Style::Terminal.settings(16);
        s.auto_levels = false;
        s.custom_ramp = GlyphRamp::parse(" $");
        let flat = Samples::new(16, 16, vec![[0.4; 3]; 256]);
        let mut patterns = Vec::new();
        for method in [Dither::Off, Dither::Bayer, Dither::FloydSteinberg, Dither::Atkinson] {
            s.dither = method;
            let cells = convert_samples(&flat, &s).2;
            assert_same_cells(&cells, &convert_samples(&flat, &s).2);
            let pattern: String = cells.iter().map(|c| c.ch).collect();
            assert!(pattern.chars().all(|c| " $".contains(c)));
            assert_eq!(pattern.contains('$'), method != Dither::Off);
            assert!(!patterns.contains(&pattern), "{method:?}");
            patterns.push(pattern);
        }
    }

    #[test]
    fn character_gradient_maps_shadows_midtones_and_highlights() {
        let mut s = crate::style::Style::Terminal.settings(16);
        s.auto_levels = false;
        s.color_kind = ColorKind::Gradient;
        s.gradient = [[0, 0, 20], [100, 80, 20], [200, 160, 80]];
        let grid = Samples::new(5, 1, [0., 0.25, 0.5, 0.75, 1.].map(|v| [v; 3]).to_vec());
        let colors: Vec<_> = convert_samples(&grid, &s).2.iter().map(|c| c.color).collect();
        assert_eq!(colors, [[0, 0, 20], [50, 40, 20], [100, 80, 20], [150, 120, 50], [200, 160, 80]]);
    }

    #[test]
    fn extreme_portraits_bound_sampling_before_allocation() {
        for mark in [Mark::Cells, Mark::Chars] {
            let s = Settings { cols: 700, mark, ..Settings::default() };
            for width in [1, 12, 240, 1024] {
                let img = RgbaImage::new(width, 2048);
                let (cols, rows) = sample_size(&img, &s);
                assert!(cols * rows <= 2 * 1024 * 1024);
                assert!(rows as f32 / mark.aspect() <= 16383.0);
                assert!((rows as f32 - cols as f32 * 2048.0 / width as f32 * mark.aspect()).abs() <= 0.51);
                if width == 1024 { assert_eq!(cols, 700); }
            }
        }
    }

    fn assert_same_cells(a: &[Cell], b: &[Cell]) {
        assert_eq!(a.len(), b.len());
        for (i, (a, b)) in a.iter().zip(b).enumerate() {
            assert_eq!((a.ch, a.color), (b.ch, b.color), "cell {i}");
        }
    }

    #[test]
    fn adaptive_ink_cache_follows_manual_character_and_dither_choices() {
        let img = RgbaImage::from_fn(96, 48, |x, y| {
            let v = ((x + y) * 7 % 256) as u8;
            image::Rgba([v, v, v, 255])
        });
        let (_, automatic) = automatic_style(32);
        let mut custom = automatic;
        custom.custom_ramp = GlyphRamp::parse(" .:+#");
        let mut dither = automatic;
        dither.dither = Dither::Bayer;
        let grid = sample_grid(&img, &automatic, true);
        for s in [automatic, custom, automatic, dither, automatic] {
            let fresh = sample_grid(&img, &s, true);
            assert_same_cells(&convert_samples(&grid, &s).2, &convert_samples(&fresh, &s).2);
        }
    }

    #[test]
    fn alternating_web_marks_reuse_samples_and_match_fresh_conversions() {
        use crate::style::Style;
        let img = RgbaImage::from_fn(48, 36, |x, y| image::Rgba([(5 * x) as u8, (7 * y) as u8, 99, 255]));
        let mut cache = SampleCache::default();
        let first = Style::Colour.settings(700);
        let rgb = cache.get(1, &img, &first, true).rgb.as_ptr();
        for style in [Style::Colour, Style::Terminal, Style::Stipple, Style::AmberCrt, Style::Colour] {
            let s = style.settings(700);
            let grid = cache.get(1, &img, &s, true);
            if s.mark == Mark::Cells {
                assert_eq!(rgb, grid.rgb.as_ptr());
            }
            assert_same_cells(&convert_samples(grid, &s).2, &convert_samples(&sample_grid(&img, &s, true), &s).2);
        }
        let resized = Style::Colour.settings(32);
        assert_eq!(cache.get(1, &img, &resized, true).cols, 32);
        let other = RgbaImage::new(48, 36);
        for s in [resized, Style::Terminal.settings(700)] {
            let grid = cache.get(2, &other, &s, true);
            assert!(grid.rgb.iter().all(|&rgb| rgb == [0.0; 3]));
        }
    }

    #[test]
    fn returning_from_a_draft_reuses_the_full_grid() {
        let img = RgbaImage::new(200, 160);
        let mut cache = SampleCache::default();
        let full = crate::style::Style::Terminal.settings(96);
        let draft = Settings { cols: 48, ..full };
        let original = cache.get(1, &img, &full, true).rgb.as_ptr();
        cache.get(1, &img, &draft, true);
        assert_eq!(cache.grids[1].as_ref().unwrap().rgb.as_ptr(), original);
        assert_eq!(cache.get(1, &img, &full, true).rgb.as_ptr(), original);
    }

    #[test]
    fn portrait_grids_share_one_sample_limit() {
        let img = RgbaImage::new(64, 256);
        let mut cache = SampleCache::default();
        for mark in [Mark::Chars, Mark::Cells] {
            let s = Settings { cols: 700, mark, ..Settings::default() };
            let grid = cache.get(1, &img, &s, true);
            assert_eq!((grid.cols, grid.rows), sample_size(&img, &s));
            let retained: usize = cache.grids.iter().flatten().map(|g| g.rgb.len()).sum();
            assert!(retained <= MAX_CELLS as usize);
        }
    }

    #[test]
    fn web_palettes_keep_tone_order_and_give_stipple_distinct_inks() {
        let img = RgbaImage::from_fn(32, 32, |x, _| {
            let v = (x * 8) as u8;
            image::Rgba([v, v, v, 255])
        });
        let mut s = crate::style::Style::Spectrum.settings(16);
        s.auto_levels = false;
        let samples = sample_grid(&img, &s, true);
        let mut inks = std::collections::HashSet::new();
        for kind in [ColorKind::Visor, ColorKind::Amber, ColorKind::Teal,
            ColorKind::Coral, ColorKind::Sage, ColorKind::Cream] {
            s.color_kind = kind;
            let swatch = |i| palette_swatch(true, &s, kind, i as f32 / 255.0);
            let tones: Vec<_> = (0..=255).map(|i| luma(swatch(i).map(f32::from))).collect();
            assert!(tones.windows(2).all(|pair| pair[0] <= pair[1]), "{kind:?}");
            assert!(tones[0] < 32.0 && tones[255] > 210.0);
            let cells = convert_samples(&samples, &s).2;
            for (cell, &(_, tone)) in cells.iter().zip(samples.tones(&s).iter()) {
                assert_eq!(cell.color, palette_swatch(true, &s, kind, tone));
            }

            let mut dots = crate::style::Style::Stipple.settings(16);
            dots.auto_levels = false;
            let original = convert_samples(&samples, &dots).2;
            let next = Settings { color_kind: kind, ..dots };
            let cached = recolour(&samples, &dots, &next, &original).unwrap();
            assert_same_cells(&cached, &convert_samples(&samples, &next).2);
            let ink = palette_swatch(true, &next, kind, 0.5);
            assert!(inks.insert(ink), "{kind:?} duplicates another ink");
            assert!(luma(ink.map(f32::from)) > 110.0, "{kind:?} ink too dark on black");
            assert!(cached.iter().any(|cell| cell.ch == STIPPLE_DOT));
            assert!(cached.iter().filter(|cell| cell.ch == STIPPLE_DOT).all(|cell| cell.color == ink));
        }
    }

    #[test]
    fn web_letters_keep_cobalt_visible_and_reserve_white_for_highlights() {
        let s = crate::style::Style::Terminal.settings(16);
        let cobalt = |tone| palette_swatch(true, &s, ColorKind::Visor, tone);
        let mid = cobalt(0.5);
        assert!(luma(mid.map(f32::from)) > 105.0);
        assert!(mid[1] < mid[2] / 2);
        assert!(cobalt(0.75)[0] < 128);
        assert_eq!(cobalt(1.0), [255; 3]);
    }

    #[test]
    fn web_stipple_responds_to_palette_controls_and_preserves_custom_colours() {
        let mut s = crate::style::Style::Stipple.settings(16);
        let ink = |s: &Settings, kind| palette_swatch(true, s, kind, 0.5);
        for kind in [ColorKind::Teal, ColorKind::Coral] {
            let strong = Settings { filter_strength: 1.0, ..s };
            assert_ne!(ink(&s, kind), ink(&strong, kind));
        }
        for changed in [Settings { spectrum_shift: 0.2, ..s },
            Settings { spectrum_range: 0.0, ..s }, Settings { spectrum_mix: 1.0, ..s }] {
            assert_ne!(ink(&s, ColorKind::Visor), ink(&changed, ColorKind::Visor));
        }
        s.duo_paper = [17, 110, 193];
        s.gradient = [[11; 3], [77; 3], [145; 3]];
        assert_eq!(ink(&s, ColorKind::Duo), s.duo_paper);
        assert_eq!(ink(&s, ColorKind::Gradient), s.gradient[1]);
        assert_eq!(ink(&s, ColorKind::Source), palette_swatch(false, &s, ColorKind::Source, 0.5));
    }

    #[test]
    fn recolour_matches_conversion_across_public_styles_and_palettes() {
        let img = RgbaImage::from_fn(24, 18, |x, y| image::Rgba([
            (x * 11) as u8, (y * 15) as u8, ((x * 17 + y * 31) % 256) as u8,
            ((x * 7 + y * 13) % 256) as u8,
        ]));
        let palettes = [ColorKind::Source, ColorKind::Visor, ColorKind::Amber, ColorKind::Cream,
            ColorKind::Teal, ColorKind::Coral, ColorKind::Sage, ColorKind::Duo, ColorKind::Gradient];
        let mut accepted = 0;
        let mut rejected = 0;
        for style in crate::style::Style::ALL {
            for charset in [Charset::Blocks, Charset::Alphanumeric, Charset::Punctuation] {
                for flags in 0..64 {
                    let mut previous = style.settings(16);
                    previous.charset = charset;
                    previous.mark = if flags & 1 == 0 { Mark::Cells } else { Mark::Chars };
                    previous.shade_cells = flags & 2 != 0;
                    previous.invert = flags & 4 != 0;
                    previous.grain = if flags & 8 == 0 { 0.0 } else { 0.7 };
                    previous.auto_levels = flags & 16 != 0;
                    previous.color = flags & 32 != 0;
                    previous.tone_gamma = 1.2;
                    previous.tone_contrast = 1.1;
                    previous.tone_brightness = -0.03;
                    let samples = sample_image(&img, &previous);
                    for from in palettes {
                        previous.color_kind = from;
                        let cells = convert_samples(&samples, &previous).2;
                        for (to, color) in palettes.into_iter().flat_map(|kind| [true, false].map(|color| (kind, color))) {
                            let mut next = previous;
                            next.color_kind = to;
                            next.color = color;
                            next.filter_strength = 0.8;
                            next.spectrum_shift = -0.2;
                            next.spectrum_range = 0.7;
                            next.spectrum_mix = 0.4;
                            next.duo_ink = [17, 29, 43];
                            next.duo_paper = [219, 207, 163];
                            let changes_density = previous.mark == Mark::Cells && previous.shade_cells && !previous.invert
                                && ((from == ColorKind::Source && previous.color) != (to == ColorKind::Source && color));
                            if let Some(recoloured) = recolour(&samples, &previous, &next, &cells) {
                                assert!(!changes_density);
                                assert_same_cells(&recoloured, &convert_samples(&samples, &next).2);
                                accepted += 1;
                            } else {
                                assert!(changes_density);
                                rejected += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(accepted > 0 && rejected > 0);
    }

    #[test]
    fn prepared_tones_match_fresh_samples_after_every_adjustment() {
        let img = RgbaImage::from_fn(64, 37, |x, y| image::Rgba([(x*4) as u8, (y*6) as u8, 123, 255]));
        let mut s = crate::style::Style::Colour.settings(60);
        let samples = sample_image(&img, &s);
        convert_samples(&samples, &s);
        let changes: &[fn(&mut Settings)] = &[|s| s.tone_contrast = 1.25, |s| s.brightness = 0.1,
            |s| s.saturation = 0.5, |s| s.invert = true, |s| s.grain = 0.35,
            |s| s.tone_gamma = 1.2, |s| s.contrast = 0.8, |s| s.tone_brightness = 0.1,
            |s| s.auto_levels = false];
        for change in changes {
            change(&mut s);
            let a = convert_samples(&samples, &s).2;
            let b = convert(&img, &s).2;
            assert!(a.iter().zip(b).all(|(a,b)| a.ch == b.ch && a.color == b.color));
        }
    }

    #[test]
    fn recolour_rejects_non_palette_edits_and_uncertain_inputs() {
        let img = RgbaImage::from_pixel(24, 18, image::Rgba([120, 80, 190, 255]));
        let previous = crate::style::Style::Spectrum.settings(16);
        let samples = sample_image(&img, &previous);
        let cells = convert_samples(&samples, &previous).2;
        let edits: &[fn(&mut Settings)] = &[
            |s| s.cols += 1, |s| s.charset = Charset::Punctuation,
            |s| s.mark = Mark::Chars, |s| s.shade_cells = !s.shade_cells,
            |s| s.look = Look::Stipple, |s| s.visor_texture += 0.1,
            |s| s.stipple_shadow += 0.1,
            |s| s.contrast += 0.1, |s| s.brightness += 0.1,
            |s| s.saturation += 0.1, |s| s.tone_gamma += 0.1,
            |s| s.tone_contrast += 0.1, |s| s.tone_brightness += 0.1,
            |s| s.invert = !s.invert, |s| s.auto_levels = !s.auto_levels,
            |s| s.grain = 0.1,
        ];
        for edit in edits {
            let mut next = previous;
            edit(&mut next);
            assert!(recolour(&samples, &previous, &next, &cells).is_none());
        }
        assert!(recolour(&samples, &previous, &previous, &cells[1..]).is_none());
        let bad = Samples::new(0, 0, vec![]);
        assert!(recolour(&bad, &previous, &previous, &[]).is_none());
    }

    #[test]
    fn grain_is_bounded_deterministic_and_changes_every_public_style() {
        let img = RgbaImage::from_fn(64, 48, |x, _| {
            let v = (32 + x * 3) as u8;
            image::Rgba([v, v, v, 255])
        });
        assert_eq!(Settings::default().grain, 0.0);
        for style in crate::style::Style::ALL {
            let mut s = style.settings(64);
            let plain = convert(&img, &s).2;
            s.grain = -1.0;
            assert_same_cells(&plain, &convert(&img, &s).2);
            s.grain = 1.0;
            let grained = convert(&img, &s).2;
            assert_same_cells(&grained, &convert(&img, &s).2);
            assert!(plain.iter().zip(&grained).any(|(a, b)| a.ch != b.ch || a.color != b.color), "{}", style.name());
            s.grain = 9.0;
            assert_same_cells(&grained, &convert(&img, &s).2);
        }
    }

    #[test]
    fn automatic_letters_lift_shadows_and_preserve_strong_edges() {
        let gray = |v| image::Rgba([v, v, v, 255]);
        let photo = |img: RgbaImage| automatic_photo(&img, 120).1;
        let dark = photo(RgbaImage::from_pixel(16, 16, gray(40)));
        let bright = photo(RgbaImage::from_pixel(16, 16, gray(220)));
        assert!(dark.tone_gamma > bright.tone_gamma);
        assert!(dark.tone_brightness > bright.tone_brightness);

        let split = photo(RgbaImage::from_fn(16, 16, |x, _| gray(if x < 8 { 40 } else { 220 })));
        let fine = photo(RgbaImage::from_fn(16, 16, |x, y| gray(if (x + y) % 2 == 0 { 40 } else { 220 })));
        assert!(fine.look == Look::Ansi && fine.mark == Mark::Chars);
        assert!(bright.tone_gamma < fine.tone_gamma && fine.tone_gamma < split.tone_gamma);

        let padded = photo(RgbaImage::from_fn(16, 16, |x, _| {
            if x == 0 { gray(40) } else { image::Rgba([255, 255, 255, 0]) }
        }));
        assert!(padded == dark);
        assert!(photo(RgbaImage::new(1, 1)) == bright);
    }

    #[test]
    fn suggestions_use_tone_chroma_and_detail_without_changing_default_detail() {
        use crate::style::Style;
        let colour = RgbaImage::from_fn(32, 32, |x, y| image::Rgba([(x * 8) as u8, (y * 8) as u8, 200, 255]));
        let dark = RgbaImage::from_pixel(32, 32, image::Rgba([20, 20, 20, 255]));
        let light = RgbaImage::from_pixel(32, 32, image::Rgba([220, 220, 220, 255]));
        let detailed = RgbaImage::from_fn(32, 32, |x, y| {
            let v = if (x + y) % 2 == 0 { 0 } else { 255 };
            image::Rgba([v, v, v, 255])
        });
        assert!(suggest(&colour).look == Style::Colour.look());
        assert!(suggest(&detailed).look == Style::Newsprint.look());
        assert!(suggest(&dark).tone_gamma > suggest(&light).tone_gamma);
        for img in [colour, dark, light, detailed, RgbaImage::new(0, 0), RgbaImage::new(1, 1)] {
            let s = suggest(&img);
            assert!(s == suggest(&img));
            assert_eq!(s.cols, 500);
            assert!(Style::ALL.iter().any(|style| style.look() == s.look));
            assert!(s.tone_gamma.is_finite() && s.tone_contrast.is_finite());
        }
        assert_eq!(Settings::default().cols, 500);
    }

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
        for look in Look::ALL {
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
                let mut dots = tones.clone();
                stipple_levels(&mut dots, s.stipple_shadow);
                diffuse(&mut dots, cols as usize, 1.0, Dither::Atkinson, false);
                for (i, (&rgb, &yv)) in rgbs.iter().zip(&tones).enumerate() {
                    let (x, y) = (i as u32 % cols, i as u32 / cols);
                    let want = match look {
                        Look::Stipple if dots[i] == 1.0 => STIPPLE_DOT,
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
        let samples = Samples::new(10, 10, rgb);
        let (low, high) = sample_levels(&samples).unwrap();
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
    fn sampling_respects_column_limits() {
        let img = RgbaImage::from_pixel(24, 18, image::Rgba([128; 4]));
        let mut s = Settings::default();
        for (detail, expected) in [(8, 16), (320, 320), (700, 700), (1000, 700)] {
            s.cols = detail;
            let samples = sample_image(&img, &s);
            assert_eq!(samples.cols, expected);
            assert_eq!(samples.rgb.len(), (samples.cols * samples.rows) as usize);
        }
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
}
