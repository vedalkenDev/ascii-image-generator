//! The controls, as one registry both surfaces draw. On the web they are
//! real form controls over the artwork, so keyboards, screen readers and
//! browser agents use the same
//! interface as everyone else; natively egui paints them. Both send
//! `Command`s to the one `App` and read it back through `View`; nothing
//! here keeps state of its own.

use std::ops::RangeInclusive;

pub mod recipe;

use crate::ascii::{Brush, ColorKind, Dither, GlyphRamp, Look, Mark, Settings, COLUMNS};
use crate::io::{self, ExportKind};
use crate::style::Style;
use crate::{App, COLOURS};

fn web_colours() -> impl Iterator<Item = ColorKind> {
    COLOURS.into_iter().chain([ColorKind::Gradient])
}

const RAMPS: [(&str, &str); 4] = [
    ("Classic", " .:-=+*#%@"),
    ("Lines", " .-=/|\\+#"),
    ("Letters", " iltvxwMW"),
    ("Binary", " 01"),
];
const GRADIENTS: [(&str, [[u8; 3]; 3]); 3] = [
    ("Ember", [[32, 13, 36], [211, 69, 43], [255, 231, 154]]),
    ("Lagoon", [[7, 25, 56], [12, 153, 156], [227, 255, 213]]),
    ("Dusk", [[29, 18, 69], [143, 91, 204], [255, 198, 166]]),
];
const STOPS: [&str; 3] = ["shadows", "midtones", "highlights"];
const FOCUS: [Dial; 4] = [Dial::Focus, Dial::FocusRadius, Dial::FocusX, Dial::FocusY];
const EDGE: Tune = Tune::Dial(Dial::Edge);

#[cfg(target_arch = "wasm32")]
pub mod web;

pub const SIDES: [u32; 3] = [1600, 3200, 4800];

/// Export formats in the order the format list offers them.
pub const FORMATS: [ExportKind; 7] = [
    ExportKind::Png,
    ExportKind::Jpeg,
    ExportKind::Webp,
    ExportKind::Svg,
    ExportKind::Txt,
    ExportKind::Ansi,
    ExportKind::Html,
];

/// What each format is, as the format list names it.
pub fn format_name(kind: ExportKind) -> &'static str {
    match kind {
        ExportKind::Png => "PNG image",
        ExportKind::Jpeg => "JPEG image",
        ExportKind::Webp => "WebP image",
        ExportKind::Svg => "SVG vector",
        ExportKind::Txt => "Plain text",
        ExportKind::Ansi => "ANSI colour text",
        ExportKind::Html => "HTML",
    }
}

/// What a file of this format holds, under the format list. Mosaics are
/// opaque, so no format claims transparency.
pub fn format_note(kind: ExportKind) -> &'static str {
    match kind {
        ExportKind::Png => "Lossless image of the preview.",
        ExportKind::Jpeg => "Smaller lossy image, quality 92.",
        ExportKind::Webp => "Lossless WebP image.",
        ExportKind::Svg => "Vector drawing that scales to any size.",
        ExportKind::Txt => "The characters only, no colour.",
        ExportKind::Ansi => "Characters with 24-bit terminal colour codes.",
        ExportKind::Html => "Characters in a web page.",
    }
}

/// The short name on the Export button.
pub fn format_short(kind: ExportKind) -> &'static str {
    match kind {
        ExportKind::Png => "PNG",
        ExportKind::Jpeg => "JPEG",
        ExportKind::Webp => "WebP",
        ExportKind::Svg => "SVG",
        ExportKind::Txt => "text",
        ExportKind::Ansi => "ANSI",
        ExportKind::Html => "HTML",
    }
}

/// Mark plus the Cells shading switch, as three choices.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MarkChoice {
    Cells,
    Shaded,
    Chars,
}

impl MarkChoice {
    pub const ALL: [MarkChoice; 3] = [MarkChoice::Cells, MarkChoice::Shaded, MarkChoice::Chars];

    pub fn name(self) -> &'static str {
        match self {
            Self::Cells => "Cells",
            Self::Shaded => "Shaded",
            Self::Chars => "Chars",
        }
    }

    pub fn of(s: &Settings) -> Self {
        match (s.mark, s.shade_cells) {
            (Mark::Chars, _) => Self::Chars,
            (Mark::Cells, true) => Self::Shaded,
            (Mark::Cells, false) => Self::Cells,
        }
    }

    fn apply(self, s: &mut Settings) {
        match self {
            Self::Chars => s.mark = Mark::Chars,
            Self::Cells | Self::Shaded => {
                s.mark = Mark::Cells;
                s.custom_ramp = None;
                s.directional = false;
                s.shade_cells = self == Self::Shaded;
            }
        }
    }
}

/// A numeric adjustment. Which settings field the knob moves depends on the look.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dial {
    Focus,
    FocusRadius,
    FocusX,
    FocusY,
    Edge,
    Grain,
    Brightness,
    Contrast,
    Knob,
    Strength,
    Gamma,
    Texture,
    Shift,
    Range,
    Mix,
}

impl Dial {
    pub const ALL: [Dial; 15] = [
        Dial::Focus,
        Dial::FocusRadius,
        Dial::FocusX,
        Dial::FocusY,
        Dial::Edge,
        Dial::Grain,
        Dial::Brightness,
        Dial::Contrast,
        Dial::Knob,
        Dial::Strength,
        Dial::Gamma,
        Dial::Texture,
        Dial::Shift,
        Dial::Range,
        Dial::Mix,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Focus => "focus",
            Self::FocusRadius => "focus-radius",
            Self::FocusX => "focus-x",
            Self::FocusY => "focus-y",
            Self::Edge => "edge",
            Self::Grain => "grain",
            Self::Brightness => "brightness",
            Self::Contrast => "contrast",
            Self::Knob => "knob",
            Self::Strength => "strength",
            Self::Gamma => "gamma",
            Self::Texture => "texture",
            Self::Shift => "shift",
            Self::Range => "range",
            Self::Mix => "mix",
        }
    }

    pub fn label(self, look: Look) -> &'static str {
        match self {
            Self::Focus => "Focus strength",
            Self::FocusRadius => "Radius",
            Self::FocusX => "Left to right",
            Self::FocusY => "Top to bottom",
            Self::Edge => "Edge emphasis",
            Self::Grain => "Grain",
            Self::Brightness => "Brightness",
            Self::Contrast => "Contrast",
            Self::Knob => match look {
                Look::Visor | Look::Blocks | Look::Dither | Look::Hatch => "Weight",
                Look::Crt | Look::Scan => "Glow",
                Look::Ansi => "Chroma",
                Look::Stipple => "Shadow",
            },
            Self::Strength => "Palette strength",
            Self::Gamma => "Gamma",
            Self::Texture => "Texture",
            Self::Shift => "Spectrum shift",
            Self::Range => "Spectrum range",
            Self::Mix => "Image colour mix",
        }
    }

    /// A line under the control saying what it does, where the name alone does not.
    pub fn help(self, look: Look) -> Option<&'static str> {
        match self {
            Self::Focus => Some("Keep detail near a point or painted strokes and soften the background. Zero turns focus off."),
            Self::FocusRadius | Self::FocusX | Self::FocusY => None,
            Self::Edge => Some("Use nearby tones to separate marks along edges. Zero keeps the original placement."),
            Self::Grain | Self::Brightness | Self::Contrast => None,
            Self::Knob => Some(match look {
                Look::Visor | Look::Blocks | Look::Dither | Look::Hatch => "How strongly tone separates dense marks from light ones.",
                Look::Crt | Look::Scan => "Lifts or sinks the phosphor glow around each mark.",
                Look::Ansi => "How much of the still's colour the characters carry.",
                Look::Stipple => "How far dots shrink in the shadows.",
            }),
            Self::Strength => Some("How far marks move toward the palette from grey."),
            Self::Gamma => Some("Bends midtones. Above 1 opens shadows, below 1 deepens them."),
            Self::Texture => Some("Grain inside each spectrum cell."),
            Self::Shift => Some("Rotates which tones take which spectrum colour."),
            Self::Range => Some("How much of the spectrum the tones span."),
            Self::Mix => Some("Blends the still's own colour back into the spectrum."),
        }
    }

    pub fn range(self, look: Look) -> RangeInclusive<f32> {
        match self {
            Self::Knob => look.knob().1,
            Self::FocusRadius => 0.05..=1.0,
            Self::Focus | Self::FocusX | Self::FocusY
            | Self::Edge | Self::Grain | Self::Texture | Self::Mix | Self::Strength => 0.0..=1.0,
            Self::Shift | Self::Brightness => -0.5..=0.5,
            Self::Range => 0.0..=2.0,
            Self::Contrast => 0.4..=2.0,
            Self::Gamma => 0.4..=2.5,
        }
    }

    pub fn value(self, s: &mut Settings) -> &mut f32 {
        match self {
            Self::Knob => match s.look {
                Look::Visor | Look::Blocks | Look::Dither | Look::Hatch => &mut s.contrast,
                Look::Crt | Look::Scan => &mut s.brightness,
                Look::Ansi => &mut s.saturation,
                Look::Stipple => &mut s.stipple_shadow,
            },
            Self::Focus => &mut s.focus.strength,
            Self::FocusRadius => &mut s.focus.radius,
            Self::FocusX => &mut s.focus.x,
            Self::FocusY => &mut s.focus.y,
            Self::Edge => &mut s.edge,
            Self::Grain => &mut s.grain,
            Self::Texture => &mut s.visor_texture,
            Self::Shift => &mut s.spectrum_shift,
            Self::Range => &mut s.spectrum_range,
            Self::Mix => &mut s.spectrum_mix,
            Self::Strength => &mut s.filter_strength,
            Self::Brightness => &mut s.tone_brightness,
            Self::Contrast => &mut s.tone_contrast,
            Self::Gamma => &mut s.tone_gamma,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Switch {
    AutoLevels,
    Invert,
}

impl Switch {
    pub const ALL: [Switch; 2] = [Switch::AutoLevels, Switch::Invert];

    pub fn key(self) -> &'static str {
        match self {
            Self::Invert => "invert",
            Self::AutoLevels => "auto-levels",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Invert => "Invert",
            Self::AutoLevels => "Auto levels",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Self::Invert => "Swaps which tones receive dense marks and palette colours.",
            Self::AutoLevels => "Stretches the still to its own tonal range, ignoring isolated extremes.",
        }
    }

    pub fn value(self, s: &mut Settings) -> &mut bool {
        match self {
            Self::Invert => &mut s.invert,
            Self::AutoLevels => &mut s.auto_levels,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Duo {
    Ink,
    Paper,
}

impl Duo {
    pub const ALL: [Duo; 2] = [Duo::Ink, Duo::Paper];

    pub fn key(self) -> &'static str {
        match self {
            Self::Ink => "ink",
            Self::Paper => "paper",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ink => "Ink",
            Self::Paper => "Paper",
        }
    }

    pub fn value(self, s: &mut Settings) -> &mut [u8; 3] {
        match self {
            Self::Ink => &mut s.duo_ink,
            Self::Paper => &mut s.duo_paper,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tune {
    Dial(Dial),
    Switch(Switch),
    Duo(Duo),
}

impl Tune {
    /// The control name it posts under.
    pub fn key(self) -> &'static str {
        match self {
            Tune::Dial(d) => d.key(),
            Tune::Switch(s) => s.key(),
            Tune::Duo(d) => d.key(),
        }
    }

    /// The value it shows for these settings.
    pub fn value(self, s: &Settings) -> String {
        let mut s = *s;
        match self {
            Tune::Dial(d) => format!("{:.2}", d.value(&mut s)),
            Tune::Switch(sw) => sw.value(&mut s).to_string(),
            Tune::Duo(side) => hex(*side.value(&mut s)),
        }
    }
}

/// Every adjustment either surface can show, in the order they appear:
/// tone, then the palette's own controls, then the advanced ones.
pub const TUNES: [Tune; 14] = [
    Tune::Dial(Dial::Brightness),
    Tune::Dial(Dial::Contrast),
    Tune::Dial(Dial::Knob),
    Tune::Dial(Dial::Grain),
    Tune::Dial(Dial::Strength),
    Tune::Duo(Duo::Ink),
    Tune::Duo(Duo::Paper),
    Tune::Dial(Dial::Shift),
    Tune::Dial(Dial::Range),
    Tune::Dial(Dial::Mix),
    Tune::Switch(Switch::AutoLevels),
    Tune::Dial(Dial::Gamma),
    Tune::Switch(Switch::Invert),
    Tune::Dial(Dial::Texture),
];

/// Where each group of `TUNES` sits in the sidebar.
pub const TONE: std::ops::Range<usize> = 0..4;
pub const PALETTE: std::ops::Range<usize> = 4..10;
pub const ADVANCED: std::ops::Range<usize> = 10..14;

/// What Adjust offers for these settings. `tone` and `palette` sit in the
/// open: tone and the style's own knob above Mark and Palette, the chosen
/// palette's strength, colours or spectrum below them. `advanced` is
/// collapsed: level stretching, gamma, inversion and the Visor's texture.
/// Anything the settings would ignore is left out.
#[derive(Clone, PartialEq, Debug)]
pub struct Adjust {
    pub tone: Vec<Tune>,
    pub palette: Vec<Tune>,
    pub advanced: Vec<Tune>,
}

impl Adjust {
    pub fn of(s: &Settings) -> Self {
        let tone = TUNES[TONE].to_vec();
        let palette = match s.color_kind {
            ColorKind::Cream | ColorKind::Teal | ColorKind::Coral => vec![Tune::Dial(Dial::Strength)],
            ColorKind::Duo => vec![Tune::Duo(Duo::Ink), Tune::Duo(Duo::Paper)],
            ColorKind::Visor => vec![Tune::Dial(Dial::Shift), Tune::Dial(Dial::Range), Tune::Dial(Dial::Mix)],
            _ => Vec::new(),
        };
        let mut advanced = vec![Tune::Switch(Switch::AutoLevels), Tune::Dial(Dial::Gamma), Tune::Switch(Switch::Invert)];
        if s.look == Look::Visor && s.dither == Dither::Default {
            advanced.push(Tune::Dial(Dial::Texture));
        }
        let mut adjust = Self { tone, palette, advanced };
        if cfg!(target_arch = "wasm32") {
            adjust.limit_to_renderer(s);
        }
        adjust
    }

    fn limit_to_renderer(&mut self, s: &Settings) {
        // Dots use full ink regardless of tone, except for gradient stops.
        if s.look == Look::Stipple {
            match s.color_kind {
                ColorKind::Cream => self.palette.clear(),
                ColorKind::Duo => self.palette.retain(|&t| t != Tune::Duo(Duo::Ink)),
                _ => {}
            }
        }
        if s.color_kind == ColorKind::Visor && s.spectrum_mix == 1.0 {
            self.palette.retain(|&t| t == Tune::Dial(Dial::Mix));
        }
    }

    pub fn offers(&self, item: Tune) -> bool {
        item == EDGE || FOCUS.map(Tune::Dial).contains(&item)
            || [&self.tone, &self.palette, &self.advanced].iter().any(|group| group.contains(&item))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SizeMode { Edge, Custom, Print }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Paper { A4, A5, Letter }

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sizing {
    pub side: u32,
    mode: SizeMode,
    custom: (u32, u32),
    paper: Paper,
    landscape: bool,
}

impl Default for Sizing {
    fn default() -> Self {
        Self { side: 3200, mode: SizeMode::Edge, custom: (1920, 1080), paper: Paper::A4, landscape: false }
    }
}

impl Sizing {
    pub fn size(self) -> io::ExportSize {
        let (w, h) = match self.mode {
            SizeMode::Edge => return io::ExportSize::LongEdge(self.side),
            SizeMode::Custom => self.custom,
            SizeMode::Print => {
                let (w, h) = match self.paper {
                    Paper::A4 => (2480, 3508),
                    Paper::A5 => (1748, 2480),
                    Paper::Letter => (2550, 3300),
                };
                if self.landscape { (h, w) } else { (w, h) }
            }
        };
        if self.mode == SizeMode::Print { io::ExportSize::Print(w, h) } else { io::ExportSize::Exact(w, h) }
    }
}

/// Everything either surface can ask of the app.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    #[cfg(not(target_arch = "wasm32"))]
    Suggest,
    ShowHistory, JumpHistory(u64, usize),
    Undo, Redo, Pin, Compare, Gesture(bool), Original(bool), Zoom(i8),
    Inspect { midpoint: eframe::egui::Vec2, delta: eframe::egui::Vec2, scale: f32 },
    Style(Style),
    Medium(Look),
    Letters,
    Ramp(Option<GlyphRamp>),
    Directional(bool),
    Dither(Dither),
    Gradient([[u8; 3]; 3]),
    GradientStop(usize, [u8; 3]),
    Mark(MarkChoice),
    Colour(ColorKind),
    Columns(u32),
    AutoDetail,
    Dial(Dial, f32),
    PlaceFocus { x: f32, y: f32 },
    PaintFocus(Option<Brush>),
    Switch(Switch, bool),
    Duo(Duo, [u8; 3]),
    ShowAdvanced(bool),
    Reset,
    SaveRecipe,
    ApplyRecipe,
    Size(u32),
    SizeMode(SizeMode),
    Width(u32),
    Height(u32),
    Paper(Paper),
    Landscape(bool),
    Transparent(bool),
    Format(ExportKind),
    Export,
    CopyText,
    CopyImage,
}

fn use_characters(s: &mut Settings) {
    if !matches!(s.look, Look::Ansi | Look::Crt) {
        Look::Ansi.set_medium(s);
    }
    s.mark = Mark::Chars;
}

impl App {
    /// Ignore inapplicable controls and clamp numeric values before editing.
    pub(crate) fn run(&mut self, command: Command, ctx: &eframe::egui::Context) {
        match command {
            Command::Original(show) => { self.inspection.original = show; return; }
            Command::Inspect { midpoint, delta, scale } => {
                self.inspection.touch(midpoint, delta, scale);
                return;
            }
            Command::Zoom(step) => {
                let factor = match step { 1 => 1.5, -1 => 1.0/1.5, _ => 0.0 };
                self.inspection.scale(factor, eframe::egui::Vec2::ZERO);
                return;
            }
            Command::ShowHistory => {
                #[cfg(target_arch = "wasm32")]
                web::show_history(self);
                return;
            }
            Command::Undo | Command::Redo | Command::JumpHistory(..) => {
                let current = self.history_position();
                let position = match command {
                    Command::Undo => current.saturating_sub(1),
                    Command::Redo => current + 1,
                    Command::JumpHistory(picture, i) if picture == self.picture_gen => i,
                    _ => return,
                };
                let cols = self.settings.cols;
                self.jump_history(position);
                if self.settings.cols != cols { self.auto_detail = false; }
                return;
            }
            Command::AutoDetail => {
                self.auto_detail = !self.auto_detail;
                return;
            }
            Command::Gesture(on) => {
                self.edits.gesture(on);
                if !on { self.transient = false; }
                return;
            }
            Command::Export | Command::CopyText | Command::CopyImage if self.dirty => self.rebuild(),
            _ => {}
        }
        self.edit(|app| {
            let before = app.settings;
            app.apply_command(command, ctx);
            if matches!(command, Command::Style(_) | Command::Reset)
                || (before != app.settings && !matches!(command, Command::Columns(_)))
            {
                app.auto_style = false;
            }
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn suggested_style(&self) -> Option<(Style, Settings)> {
        let mut suggested = crate::ascii::suggest(self.source.as_deref()?);
        suggested.cols = self.settings.cols;
        let style = Style::ALL.into_iter().find(|s| s.look() == suggested.look)?;
        Some((style, suggested))
    }

    fn apply_command(&mut self, command: Command, ctx: &eframe::egui::Context) {
        let offers = |s: &Settings, item: Tune| Adjust::of(s).offers(item);
        match command {
            #[cfg(not(target_arch = "wasm32"))]
            Command::Suggest => {
                if let Some((style, settings)) = self.suggested_style() {
                    self.select(style, settings);
                }
            }
            Command::Pin if self.source.is_some() => self.edits.reference = Some((self.style, self.settings)),
            Command::Compare => self.swap_reference(),
            // Auto uses the Colour slot. Explicitly choosing it restores the preset.
            Command::Style(style) if self.auto_style && self.style == style => {
                self.select(style, style.settings(self.settings.cols));
            }
            Command::Style(style) => self.apply_style(style),
            Command::Letters => use_characters(&mut self.settings),
            Command::Medium(look) => look.set_medium(&mut self.settings),
            Command::Ramp(ramp) => {
                if ramp.is_some() { use_characters(&mut self.settings); }
                self.settings.custom_ramp = ramp;
            }
            Command::Directional(on) => {
                if on { use_characters(&mut self.settings); }
                self.settings.directional = on;
            }
            Command::Dither(method) => self.settings.dither = method,
            Command::Gradient(stops) if self.settings.color_kind == ColorKind::Gradient => {
                self.settings.gradient = stops;
            }
            Command::GradientStop(i, rgb) if self.settings.color_kind == ColorKind::Gradient => {
                self.settings.gradient[i] = rgb;
            }
            Command::Mark(mark) => mark.apply(&mut self.settings),
            Command::Colour(kind) => self.settings.color_kind = kind,
            Command::Columns(cols) => {
                self.auto_detail = false;
                self.settings.cols = cols.clamp(*COLUMNS.start(), *COLUMNS.end());
            }
            Command::PlaceFocus { x, y } => {
                let focus = &mut self.settings.focus;
                focus.brush = None;
                focus.x = x;
                focus.y = y;
                if focus.strength == 0.0 { focus.strength = 0.5; }
            }
            Command::PaintFocus(brush) => {
                let focus = &mut self.settings.focus;
                focus.brush = brush;
                if brush.is_none() {
                    focus.strength = 0.0;
                } else if focus.strength == 0.0 {
                    focus.strength = 0.5;
                }
            }
            Command::Dial(dial, v) if offers(&self.settings, Tune::Dial(dial)) && v.is_finite() => {
                let range = dial.range(self.settings.look);
                *dial.value(&mut self.settings) = v.clamp(*range.start(), *range.end());
            }
            Command::Switch(switch, on) if offers(&self.settings, Tune::Switch(switch)) => {
                *switch.value(&mut self.settings) = on;
            }
            Command::Duo(side, rgb) if offers(&self.settings, Tune::Duo(side)) => *side.value(&mut self.settings) = rgb,
            Command::ShowAdvanced(open) => self.advanced_open = open,
            Command::Reset => self.settings = self.style.settings(self.settings.cols),
            Command::SaveRecipe => {
                if recipe::save(self.style, self.settings) {
                    self.recipes[self.style.index()] = Some(self.settings);
                    self.error = None;
                } else {
                    self.error = Some("Browser storage unavailable. Recipe could not be saved.".into());
                }
            }
            Command::ApplyRecipe => {
                if let Some(saved) = self.recipes[self.style.index()] {
                    self.auto_detail = false;
                    self.auto_style = false;
                    self.settings = saved;
                }
            }
            Command::Size(side) if SIDES.contains(&side) => self.sizing.side = side,
            Command::SizeMode(mode) => self.sizing.mode = mode,
            Command::Width(w) => self.sizing.custom.0 = w,
            Command::Height(h) => self.sizing.custom.1 = h,
            Command::Paper(paper) => self.sizing.paper = paper,
            Command::Landscape(on) => self.sizing.landscape = on,
            Command::Transparent(on) => self.transparent = on,
            Command::Format(kind) if FORMATS.contains(&kind) => self.format = kind,
            Command::Export => self.export(ctx),
            Command::CopyText => self.copy_txt(ctx),
            Command::CopyImage => self.copy_image(ctx),
            _ => {}
        }

    }
}

/// The last file the web build handed the browser, kept downloadable.
#[derive(Clone, PartialEq, Debug)]
pub struct Export {
    pub name: String,
    pub detail: String,
    pub url: String,
}

/// The written file: its measure read back from the bytes, then its size.
pub fn describe(kind: ExportKind, bytes: &[u8], cols: u32, rows: u32) -> String {
    let shape = match kind {
        ExportKind::Png | ExportKind::Jpeg | ExportKind::Webp => image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()
            .and_then(|r| r.into_dimensions().ok())
            .map(|(w, h)| format!("{w} × {h} px")),
        ExportKind::Txt | ExportKind::Ansi | ExportKind::Html => Some(format!("{cols} × {rows} characters")),
        ExportKind::Svg => Some(format!("{cols} × {rows} cells, vector")),
    };
    let size = match bytes.len() {
        n if n < 1024 => format!("{n} B"),
        n if n < 1024 * 1024 => format!("{} KB", n.div_ceil(1024)),
        n => format!("{:.1} MB", n as f64 / (1024.0 * 1024.0)),
    };
    match shape {
        Some(shape) => format!("{shape}, {size}"),
        None => size,
    }
}

/// What went to the clipboard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Copied {
    Text,
    Image,
}

impl Copied {
    pub fn noun(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Image => "image",
        }
    }
}

/// The last thing that finished, said in the status line.
#[derive(Clone, PartialEq, Debug)]
pub enum Notice {
    Saved(String),
    Copied(Copied),
}

impl Notice {
    pub fn status(&self) -> String {
        match self {
            Self::Saved(name) => format!("saved {name}"),
            Self::Copied(what) => format!("copied {}", what.noun()),
        }
    }
}

/// What this browser lets the page put on the clipboard. Native copies both.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Clipboard {
    pub text: bool,
    pub image: bool,
}

/// The toast over the artwork: a copy that landed, or what failed. Saved
/// files show as their download link instead.
#[derive(Clone, PartialEq, Debug)]
pub enum Feedback {
    Copied(Copied),
    Error(String),
}

impl Feedback {
    pub fn text(&self) -> String {
        match self {
            Self::Copied(what) => format!("Copied {} to the clipboard.", what.noun()),
            Self::Error(error) => error.clone(),
        }
    }
}

/// Where the still is, which agents and assistive tech wait on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Readiness {
    Empty,
    Busy,
    Ready,
    Error,
}

/// The app as the controls show it.
#[derive(Clone, PartialEq)]
pub struct View {
    pub readiness: Readiness,
    pub status: String,
    pub notice: String,
    pub open_label: &'static str,
    pub style: Style,
    /// Tuned away from the style; Reset returns to it.
    pub custom: bool,
    pub mark: Option<usize>,
    pub colour: Option<usize>,
    pub settings: Settings,
    pub adjust: Adjust,
    pub auto_detail: bool,
    pub auto_style: bool,
    /// Advanced controls tuned away from the style, so a collapsed section
    /// still says it holds changes.
    pub advanced_changed: usize,
    pub advanced_open: bool,
    pub zoom: u16,
    pub original: bool,
    pub recipe: Option<Settings>,
    pub layout: String,
    pub history: [bool; 2],
    pub reference: Option<(Style, u32)>,
    pub demo: bool,
    pub source_gen: u64,
    pub has_still: bool,
    pub format: ExportKind,
    pub sizing: Sizing,
    pub size_error: Option<String>,
    pub transparent: bool,
    /// What the chosen format will measure, once there is a grid.
    pub output: Option<String>,
    /// The same, short enough for the Export button.
    pub output_short: Option<String>,
    pub exporting: bool,
    pub export: Option<Export>,
    pub feedback: Option<Feedback>,
    /// The last thing that finished was a save, so its link is news.
    pub saved: bool,
    pub clipboard: Clipboard,
}

impl View {
    pub fn of(app: &App) -> Self {
        let s = app.settings;

        let has_still = app.source.is_some() && !app.grid.cells.is_empty();
        let custom = app.style.is_custom(&s);
        let adjust = Adjust::of(&s);
        let base = app.style.settings(s.cols);
        let advanced_changed = adjust.advanced.iter().filter(|&&t| {
            !(cfg!(target_arch = "wasm32") && t == Tune::Dial(Dial::Texture)) && t.value(&s) != t.value(&base)
        }).count();
        let style_name = if custom { format!("{} (custom)", app.style.name()) } else { app.style.name().to_string() };
        let (readiness, status) = if let Some(busy) = app.busy {
            (Readiness::Busy, busy.to_string())
        } else if let Some(err) = &app.error {
            (Readiness::Error, err.clone())
        } else if !has_still {
            (Readiness::Empty, "No image loaded".to_string())
        } else {
            let parts = [app.source_name.clone(), format!("{} × {} cells", app.grid.cols, app.grid.rows), style_name];
            (Readiness::Ready, parts.join(" · "))
        };
        let open_label = match app.busy {
            Some(label @ ("Opening…" | "Decoding…")) => label,
            _ if app.demo => "Open image",
            _ if app.source.is_none() => "Choose image",
            _ => "Replace",
        };
        let (cols, rows) = (app.grid.cols, app.grid.rows);
        let pixels = has_still.then(|| app.sizing.size().dimensions(cols, rows, app.grid.settings.mark));
        let (output, output_short) = match &pixels {
            None => (None, None),
            Some(_) if matches!(app.format, ExportKind::Txt | ExportKind::Ansi | ExportKind::Html) => {
                (Some(format!("{cols} × {rows} characters")), Some(format!("{cols}×{rows} chars")))
            }
            Some(Ok((w, h))) => {
                let suffix = if app.format == ExportKind::Svg { ", vector" } else { "" };
                (Some(format!("{w} × {h} px{suffix}")), Some(format!("{w}×{h}")))
            }
            Some(Err(_)) => (None, None),
        };
        Self {
            readiness,
            status,
            notice: match (&app.error, &app.notice) {
                (None, Some(notice)) => notice.status(),
                _ => String::new(),
            },
            open_label,
            style: app.style,
            custom,
            mark: MarkChoice::ALL.iter().position(|m| *m == MarkChoice::of(&s)),
            colour: web_colours().position(|k| k == s.color_kind),
            settings: s,
            adjust,
            auto_detail: app.auto_detail,
            auto_style: app.auto_style,
            advanced_changed,
            advanced_open: app.advanced_open,
            zoom: (app.inspection.zoom * 100.0).round() as u16,
            original: app.inspection.original,
            recipe: app.recipes[app.style.index()],
            layout: app.edits.layout.clone(),
            history: app.edits.available(),
            reference: app.edits.reference.map(|(style, settings)| (style, settings.cols)),
            demo: app.demo,
            source_gen: app.source_gen,
            has_still,
            format: app.format,
            sizing: app.sizing,
            size_error: pixels.and_then(Result::err),
            transparent: app.transparent,
            output,
            output_short,
            exporting: app.busy == Some("Exporting…"),
            export: app.last_export.clone(),
            feedback: match (&app.error, &app.notice) {
                (Some(error), _) => Some(Feedback::Error(error.clone())),
                (None, Some(Notice::Copied(what))) => Some(Feedback::Copied(*what)),
                _ => None,
            },
            saved: app.error.is_none() && matches!(app.notice, Some(Notice::Saved(_))),
            clipboard: crate::clipboard_support(),
        }
    }

    /// Export and copy need a grid and an idle app.
    pub fn supports_alpha(&self) -> bool {
        matches!(self.format, ExportKind::Png | ExportKind::Webp | ExportKind::Svg)
    }

    pub fn image_format(&self) -> bool {
        self.supports_alpha() || self.format == ExportKind::Jpeg
    }

    pub fn can_export(&self) -> bool {
        self.has_still && self.readiness != Readiness::Busy && self.output.is_some()
    }
}

/// Turns a control's name and value back into a command. Choice values are
/// indexes into the registries the markup was built from.
pub fn parse(name: &str, value: &str) -> Option<Command> {
    let index = || value.parse::<usize>().ok();
    let flag = || match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    };
    let command = match name {
        "original" => Command::Original(flag()?),
        "paint-focus" => Command::PaintFocus(if value.is_empty() { None } else { Some(recipe::brush(value)?) }),
        "place-focus" => {
            let (x, y) = value.split_once(',')?;
            let coordinate = |s: &str| s.parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v));
            Command::PlaceFocus { x: coordinate(x)?, y: coordinate(y)? }
        }
        "inspect" => {
            let mut parts = value.split(',');
            let mut motion = [0.0_f32; 5];
            for v in &mut motion {
                *v = parts.next()?.parse().ok()?;
                if !v.is_finite() { return None; }
            }
            let [x, y, dx, dy, scale] = motion;
            if parts.next().is_some() || scale <= 0.0 { return None; }
            Command::Inspect {
                midpoint: eframe::egui::vec2(x, y),
                delta: eframe::egui::vec2(dx, dy),
                scale,
            }
        }
        "zoom" => Command::Zoom(match value { "in" => 1, "out" => -1, "fit" => 0, _ => return None }),
        "history" => Command::ShowHistory,
        "history-jump" => {
            let (picture, i) = value.split_once(',')?;
            Command::JumpHistory(picture.parse().ok()?, i.parse().ok()?)
        }
        "undo" => Command::Undo,
        "redo" => Command::Redo,
        "gesture" => Command::Gesture(flag()?),
        "style" => Command::Style(*Style::ALL.get(index()?)?),
        "letters" => Command::Letters,
        "medium" => Command::Medium(*Look::ALL.get(index()?)?),
        "mark" => Command::Mark(*MarkChoice::ALL.get(index()?)?),
        "colour" => Command::Colour(web_colours().nth(index()?)?),
        "ramp" => Command::Ramp(if value.is_empty() { None } else { Some(GlyphRamp::parse(value)?) }),
        "directional" => Command::Directional(flag()?),
        "gradient" => Command::Gradient(GRADIENTS.get(index()?)?.1),
        "dither" => Command::Dither(*Dither::ALL.get(index()?)?),
        "auto-detail" => Command::AutoDetail,
        "columns" => Command::Columns(value.trim().parse::<f32>().ok().filter(|v| v.is_finite())?.round().max(0.0) as u32),
        "advanced" => Command::ShowAdvanced(flag()?),
        "reset" => Command::Reset,
        "save-recipe" => Command::SaveRecipe,
        "apply-recipe" => Command::ApplyRecipe,
        "size-mode" => Command::SizeMode(match value {
            "edge" => SizeMode::Edge, "custom" => SizeMode::Custom, "print" => SizeMode::Print, _ => return None,
        }),
        "export-paper" => Command::Paper(match value {
            "a4" => Paper::A4, "a5" => Paper::A5, "letter" => Paper::Letter, _ => return None,
        }),
        "orientation" => Command::Landscape(match value {
            "portrait" => false, "landscape" => true, _ => return None,
        }),
        "export-width" => Command::Width(value.parse().unwrap_or(0)),
        "export-height" => Command::Height(value.parse().unwrap_or(0)),
        "size" => Command::Size(*SIDES.iter().find(|side| side.to_string() == value)?),
        "transparent" => Command::Transparent(flag()?),
        "format" => Command::Format(*FORMATS.iter().find(|k| k.ext() == value)?),
        "export" => Command::Export,
        "copy" => match value {
            "text" => Command::CopyText,
            "image" => Command::CopyImage,
            _ => return None,
        },
        key => {
            if let Some(i) = STOPS.iter().position(|&name| name == key) {
                Command::GradientStop(i, parse_hex(value)?)
            } else if let Some(switch) = Switch::ALL.into_iter().find(|s| s.key() == key) {
                Command::Switch(switch, flag()?)
            } else if let Some(side) = Duo::ALL.into_iter().find(|d| d.key() == key) {
                Command::Duo(side, parse_hex(value)?)
            } else {
                let dial = *Dial::ALL.iter().find(|d| d.key() == key)?;
                Command::Dial(dial, value.trim().parse::<f32>().ok()?)
            }
        }
    };
    Some(command)
}

fn parse_hex(value: &str) -> Option<[u8; 3]> {
    let hex = value.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The step a dial moves by, fine enough for its range.
pub fn dial_step(dial: Dial) -> f32 {
    match dial {
        Dial::Range | Dial::Gamma => 0.05,
        _ => 0.01,
    }
}

fn radio_options(name: &str, labels: impl IntoIterator<Item = &'static str>) -> String {
    labels
        .into_iter()
        .enumerate()
        .map(|(i, label)| {
            format!(
                "<label class=\"ca-seg-item\"><input type=\"radio\" name=\"{name}\" value=\"{i}\"><span>{}</span></label>",
                escape(label)
            )
        })
        .collect()
}

/// One adjustment's control. Every one exists in the page from the start
/// and `sync` hides what the settings do not offer, so a focused control
/// is never rebuilt under the pointer or the keyboard.
fn tune_markup(item: Tune) -> String {
    let key = item.key();
    let help_id = format!("ca-help-{key}");
    match item {
        Tune::Dial(dial) => {
            // Ranges and labels are written by `sync` for the current look.
            let range = dial.range(Look::Blocks);
            let help = dial.help(Look::Blocks).map_or(String::new(), |h| {
                format!("<p class=\"ca-help\" id=\"{help_id}\">{}</p>", escape(h))
            });
            let described = if help.is_empty() { String::new() } else { format!(" aria-describedby=\"{help_id}\"") };
            // The number field takes an exact value; it has no `inputmode`
            // so phone keyboards keep the minus sign.
            let (label, lo, hi, step) = (dial.label(Look::Blocks), range.start(), range.end(), dial_step(dial));
            format!(
                "<div class=\"ca-dial\" data-tune=\"{key}\"><div class=\"ca-dial-head\">\
                 <label for=\"ca-{key}\">{label}</label><input type=\"number\" class=\"ca-exact\" id=\"ca-{key}-number\" \
                 name=\"{key}\" min=\"{lo:.2}\" max=\"{hi:.2}\" step=\"{step}\" aria-label=\"{label} value\"></div>\
                 <input type=\"range\" id=\"ca-{key}\" name=\"{key}\" min=\"{lo:.2}\" max=\"{hi:.2}\" step=\"{step}\"{described}>{help}</div>",
            )
        }
        Tune::Switch(switch) => format!(
            "<div class=\"ca-switch\" data-tune=\"{key}\"><label><input type=\"checkbox\" name=\"{key}\" \
             aria-describedby=\"{help_id}\"><span>{}</span></label><p class=\"ca-help\" id=\"{help_id}\">{}</p></div>",
            switch.label(),
            escape(switch.help())
        ),
        Tune::Duo(side) => format!(
            "<label class=\"ca-colour-field\" data-tune=\"{key}\"><span>{}</span><input type=\"color\" name=\"{key}\"></label>",
            side.label()
        ),
    }
}

/// The two characters a style's dock entry shows, drawn in its own colours
/// by the page's CSS.
fn glyph(style: Style) -> &'static str {
    match style {
        Style::Colour => "▓▒",
        Style::Spectrum => "█▇",
        Style::Terminal => ">_",
        Style::AmberCrt => "▒▒",
        Style::Newsprint => "•·",
        Style::Hatch => "//",
        Style::Scan => "≡≡",
        Style::Stipple => ":.",
    }
}

/// The header's Export button and its drawer.
pub fn head_markup() -> String {
    let choices = |name: &str, options: &[(&str, &str)]| options.iter().map(|(value, label)| {
        format!(r#"<label class="ca-seg-item"><input type="radio" name="{name}" value="{value}"><span>{label}</span></label>"#)
    }).collect::<String>();
    let (width, height) = Sizing::default().custom;
    let formats = |kinds: &[ExportKind]| -> String { kinds
        .iter()
        .map(|k| {
            format!(
                "<label class=\"ca-seg-item\"><input type=\"radio\" name=\"format\" value=\"{}\"><span>{}</span></label>",
                k.ext(),
                format_short(*k)
            )
        })
        .collect() };
    format!(
        "<div class=\"ca-split\" role=\"group\" aria-label=\"Export\">\
           <button type=\"button\" class=\"ca-export\" id=\"ca-export\" name=\"export\" aria-describedby=\"ca-output\" disabled>\
             <span id=\"ca-export-label\"><span aria-hidden=\"true\">↓ </span><span class=\"ca-wide\">Export </span>PNG</span>\
             <span class=\"ca-dims\" id=\"ca-dims\">—</span></button>\
           <button type=\"button\" class=\"ca-caret\" popovertarget=\"ca-export-menu\" aria-label=\"Export options\">\
             <span aria-hidden=\"true\">▾</span></button>\
         </div>\
         <div class=\"ca-drawer ca-export-menu\" id=\"ca-export-menu\" popover aria-labelledby=\"ca-export-title\">\
           <h2 class=\"ca-drawer-head\" id=\"ca-export-title\">Export</h2>\
           <fieldset class=\"ca-group\" aria-describedby=\"ca-format-note\"><legend>Format</legend>\
             <div class=\"ca-seg\" role=\"group\" aria-label=\"Image\">{images}</div>\
             <div class=\"ca-seg\" role=\"group\" aria-label=\"Vector\">{vector}</div>\
             <div class=\"ca-seg\" role=\"group\" aria-label=\"Text\">{text}</div></fieldset>\
           <p class=\"ca-help\" id=\"ca-format-note\">{note}</p>\
           <fieldset class=\"ca-group\" id=\"ca-size\"><legend>Size</legend>\
             <div class=\"ca-seg\">{modes}</div>\
             <div id=\"ca-size-edge\">\
               <div class=\"ca-seg\" role=\"group\" aria-label=\"Target long edge in pixels\">{sizes}</div>\
               <p class=\"ca-help\">Long edge in px. Rounds up to whole cells.</p>\
             </div>\
             <div id=\"ca-custom\" hidden>\
               <label>Width · px<input type=\"number\" inputmode=\"numeric\" min=\"1\" max=\"16383\" name=\"export-width\" value=\"{width}\" aria-describedby=\"ca-output\"></label>\
               <span aria-hidden=\"true\">×</span>\
               <label>Height · px<input type=\"number\" inputmode=\"numeric\" min=\"1\" max=\"16383\" name=\"export-height\" value=\"{height}\" aria-describedby=\"ca-output\"></label>\
             </div>\
             <div id=\"ca-print\" hidden>\
               <div class=\"ca-seg\" role=\"group\" aria-label=\"Paper size\">{papers}</div>\
               <div class=\"ca-seg\" role=\"group\" aria-label=\"Orientation\">{orientations}</div>\
               <p class=\"ca-help\">Pixel dimensions for print at 300 ppi.</p>\
             </div>\
             <p class=\"ca-help\" id=\"ca-padding\" hidden>Fits the whole image with centered padding.</p>\
           </fieldset>\
           <label id=\"ca-alpha\"><input type=\"checkbox\" name=\"transparent\"> Transparent background</label>\
           <p class=\"ca-output\" id=\"ca-output\" aria-live=\"polite\">Load an image to see the output size.</p>\
           <button type=\"button\" class=\"ca-download\" id=\"ca-download\" name=\"export\" disabled>Download PNG</button>\
           <button type=\"button\" class=\"ca-secondary\" id=\"ca-proof\" aria-haspopup=\"dialog\" disabled>Preview file and size</button>\
           <div class=\"ca-copies\"><button type=\"button\" class=\"ca-secondary\" name=\"copy\" value=\"text\" disabled>Copy text</button>\
             <button type=\"button\" class=\"ca-secondary\" name=\"copy\" value=\"image\" disabled>Copy image</button></div>\
           <p class=\"ca-help\" id=\"ca-copy-note\" hidden></p>\
           <p class=\"ca-artifact\" id=\"ca-artifact\" hidden></p>\
         </div>",
        images = formats(&FORMATS[..3]), vector = formats(&FORMATS[3..4]), text = formats(&FORMATS[4..]),
        modes = choices("size-mode", &[("edge", "Long edge"), ("custom", "Custom"), ("print", "Print")]),
        papers = choices("export-paper", &[("a4", "A4"), ("a5", "A5"), ("letter", "US Letter")]),
        orientations = choices("orientation", &[("portrait", "Portrait"), ("landscape", "Landscape")]),
        sizes = SIDES.map(|side| format!(r#"<label class="ca-seg-item"><input type="radio" name="size" value="{side}"><span>{side}</span></label>"#)).join(""),
        note = format_note(FORMATS[0]),
    )
}

/// The controls over the artwork: the adjust strip, the style's options
/// drawer, the style dock and the toast. Built from the same registries as
/// the canvas.
pub fn panel_markup() -> String {
    let styles: String = Style::ALL
        .iter()
        .enumerate()
        .map(|(i, style)| {
            format!(
                "<label class=\"ca-style\" data-glyph=\"{slug}\"><input type=\"radio\" name=\"style\" value=\"{i}\" \
                 aria-keyshortcuts=\"{n}\"><span class=\"ca-key\" aria-hidden=\"true\">{n}</span>\
                 <span class=\"ca-glyph\" aria-hidden=\"true\">{glyph}</span><span class=\"ca-name\">{name}</span></label>",
                slug = style.slug(),
                n = i + 1,
                glyph = escape(glyph(*style)),
                name = escape(style.name()),
            )
        })
        .collect();
    let palette: String = TUNES[PALETTE].iter().map(|&t| tune_markup(t)).collect();
    let light: String = TUNES[ADVANCED].iter().copied()
        .filter(|&t| t != Tune::Dial(Dial::Texture))
        .map(tune_markup).collect();
    let ramps: String = RAMPS.into_iter().map(|(name, text)| {
        let sample = escape(text);
        format!(r#"<button type="button" name="ramp" value="{sample}" aria-pressed="false">{name}<code>{sample}</code></button>"#)
    }).collect();
    let gradients: String = GRADIENTS.into_iter().enumerate().map(|(i, (name, stops))| {
        let colours = stops.map(hex).join(",");
        format!(r#"<button type="button" name="gradient" value="{i}" aria-pressed="false"><span style="background:linear-gradient(to right,{colours})"></span>{name}</button>"#)
    }).collect();
    let dithers: String = Dither::ALL.into_iter().enumerate().map(|(i, method)| {
        let (name, texture) = match method {
            Dither::Default => ("Medium default", "default"),
            Dither::Off => ("Off", "off"),
            Dither::Bayer => ("Grid", "grid"),
            Dither::FloydSteinberg => ("Fine grain", "fine"),
            Dither::Atkinson => ("Bold grain", "bold"),
        };
        let algorithm = method.name();
        format!(r#"<label class="ca-seg-item" title="{algorithm}"><input type="radio" name="dither" value="{i}" aria-describedby="ca-dither-help"><span class="ca-texture {texture}" aria-hidden="true"></span>{name}</label>"#)
    }).collect();
    let stops: String = STOPS.into_iter().zip(["Shadows", "Midtones", "Highlights"]).map(|(key, label)| {
        format!(r#"<label>{label}<input type="color" name="{key}"></label>"#)
    }).collect();
    format!(
        "<div class=\"ca-tune\" role=\"group\" aria-label=\"Adjust\">\
           <div class=\"ca-cols\">\
             <label class=\"ca-cols-label\" for=\"ca-columns\">Detail</label>\
             <button type=\"button\" name=\"auto-detail\" id=\"ca-auto-detail\" aria-pressed=\"true\" title=\"Fit detail to the image on screen\">Auto</button>\
             <input type=\"range\" id=\"ca-columns\" name=\"columns\" min=\"{lo}\" max=\"{hi}\" step=\"1\" aria-label=\"Detail\">\
             <input type=\"number\" id=\"ca-columns-number\" name=\"columns\" min=\"{lo}\" max=\"{hi}\" step=\"1\" \
               inputmode=\"numeric\" aria-label=\"Detail value\" aria-describedby=\"ca-columns-hint\">\
             <p class=\"ca-hint\" id=\"ca-columns-hint\" aria-live=\"polite\"></p>\
           </div>\
           <button type=\"button\" id=\"ca-motion\" aria-controls=\"studio\" title=\"Play a loop from this image\" disabled>Motion</button>\
           <button type=\"button\" class=\"ca-more\" popovertarget=\"ca-options\">\
             <span id=\"ca-options-label\">Options</span><span class=\"ca-chev\" aria-hidden=\"true\"></span></button>\
         </div>\
         <div class=\"ca-tools\" role=\"group\" aria-label=\"Explore\">\
         <div class=\"ca-undo-group\">\
         <button name=\"undo\" id=\"ca-undo\" aria-keyshortcuts=\"Control+z Meta+z\" disabled>Undo</button>\
         <button type=\"button\" id=\"ca-history\" name=\"history\" aria-label=\"Edit history\" title=\"Edit history\" aria-haspopup=\"dialog\" aria-controls=\"history-dialog\" disabled></button></div>\
         <button name=\"redo\" id=\"ca-redo\" disabled>Redo</button>\
         <button type=\"button\" id=\"ca-crop\" aria-haspopup=\"dialog\" disabled>Crop</button>\
         <button id=\"ca-original\" aria-pressed=\"false\" title=\"Hold to see the original (O)\">Original</button>\
         <div class=\"ca-magnify\">\
         <button name=\"zoom\" value=\"out\" aria-label=\"Zoom out\">−</button>\
         <button name=\"zoom\" id=\"ca-fit\" value=\"fit\" aria-label=\"Fit image\">100%</button>\
         <button name=\"zoom\" value=\"in\" aria-label=\"Zoom in\">+</button>\
         </div></div>\
         <input type=\"hidden\" name=\"gesture\" id=\"ca-gesture\">\
         <input type=\"hidden\" name=\"paint-focus\" id=\"ca-paint-focus\">\
         <input type=\"hidden\" name=\"place-focus\" id=\"ca-place-focus\">\
         <input type=\"hidden\" name=\"inspect\" id=\"ca-inspect\">\
         <input type=\"hidden\" name=\"original\" id=\"ca-source\">\
         <div class=\"ca-drawer ca-options\" id=\"ca-options\" popover aria-labelledby=\"ca-options-title\">\
           <h2 class=\"ca-drawer-head\" ><span id=\"ca-options-title\">Options</span><button class=\"ca-link\" popovertarget=\"ca-options\" popovertargetaction=\"hide\">Done</button></h2>\
           <p class=\"ca-help\" id=\"ca-style-note\"></p>\
           <div class=\"ca-edited\" id=\"ca-edited\"><span class=\"ca-dot\" aria-hidden=\"true\"></span>\
             <span id=\"ca-style-state\"></span>\
             <button type=\"button\" class=\"ca-link\" id=\"ca-reset\" name=\"reset\" aria-disabled=\"true\">Reset</button></div>\
           <div id=\"ca-adjust-groups\" role=\"group\" aria-label=\"Adjustments\">\
             <button type=\"button\" aria-pressed=\"true\" aria-controls=\"adjust-light\">Basics</button>\
             <button type=\"button\" aria-pressed=\"false\" aria-controls=\"adjust-shape\">Shape</button>\
             <button type=\"button\" aria-pressed=\"false\" aria-controls=\"adjust-colour\">Colour</button>\
             <button type=\"button\" aria-pressed=\"false\" aria-controls=\"adjust-texture\">Texture</button>\
           </div>\
           <section id=\"adjust-light\">\
           {brightness}{contrast}\
           <details class=\"ca-advanced\" id=\"ca-advanced\"><summary>Levels, gamma &amp; inversion<span id=\"ca-advanced-changed\"></span></summary>\
             <div>{light}</div></details>\
           <details class=\"ca-advanced\" id=\"ca-focus-controls\"><summary>Focus<span id=\"ca-focus-state\"></span></summary>\
             <div><div class=\"ca-focus-actions\"><button type=\"button\" class=\"ca-link\" id=\"ca-pick-focus\" aria-haspopup=\"dialog\">Pick on image</button> \
             <button type=\"button\" class=\"ca-link\" id=\"ca-brush-focus\" aria-haspopup=\"dialog\">Paint focus</button></div>{focus}</div></details>\
           </section>\
           <section id=\"adjust-shape\" hidden>\
           <fieldset class=\"ca-group\"><legend>Medium</legend>\
             <div class=\"ca-seg ca-wrap\">{media}</div></fieldset>\
           <fieldset class=\"ca-group\"><legend>Mark</legend>\
             <div class=\"ca-seg\">{marks}</div></fieldset>\
           <button type=\"button\" class=\"ca-link\" id=\"ca-letters\" name=\"letters\">Switch to editable characters</button>\
           <details class=\"ca-advanced\" id=\"ca-placement\"><summary>Characters</summary>\
             <div><fieldset class=\"ca-group\"><legend>Character sets</legend>\
               <div class=\"ca-samples\">{ramps}</div></fieldset>\
               <div class=\"ca-group\"><div class=\"ca-ramp-label\"><label for=\"ca-ramp\">Custom characters</label>\
               <button class=\"ca-link\" type=\"button\" name=\"ramp\" value=\"\" id=\"ca-ramp-reset\">Reset characters</button></div>\
               <input id=\"ca-ramp\" name=\"ramp\" type=\"text\" autocomplete=\"off\" autocapitalize=\"off\" spellcheck=\"false\" \
                 placeholder=\" .:-=+*#%@\" aria-describedby=\"ca-ramp-help ca-ramp-error\">\
               <p class=\"ca-help\" id=\"ca-ramp-help\">Edit the set from light to dense. Use 2 to 95 printable ASCII characters, including spaces.</p>\
               <p id=\"ca-ramp-error\" role=\"status\"></p></div>\
               <div class=\"ca-switch\"><label><input type=\"checkbox\" id=\"ca-directional\" name=\"directional\" aria-describedby=\"ca-direction-help\">\
                 <span>Follow contours</span></label>\
                 <div class=\"ca-contours\" aria-hidden=\"true\"><span>Off<code>  ####  \n #....# \n#......#\n#......#</code></span>\
                 <span>On<code>  ----  \n /....\\ \n/......\\\n|......|</code></span></div>\
                 <p class=\"ca-help\" id=\"ca-direction-help\"></p></div>\
             </div></details>\
           {knob}{edge}\
           </section>\
           <section id=\"adjust-colour\" hidden>\
           <fieldset class=\"ca-group\"><legend>Palette</legend>\
             <div class=\"ca-seg ca-wrap\">{colours}</div></fieldset>\
           <div id=\"ca-gradient\" hidden><div class=\"ca-samples\" role=\"group\" aria-label=\"Gradient swatches\">{gradients}</div><div id=\"ca-gradient-strip\" aria-hidden=\"true\"></div>{stops}</div>\
           {palette}\
           </section>\
           <section id=\"adjust-texture\" hidden>\
           {grain}{texture}\
           <fieldset class=\"ca-group\"><legend>Dithering</legend><div class=\"ca-seg ca-wrap\">{dithers}</div>\
             <p class=\"ca-help\" id=\"ca-dither-help\">Use the texture of the selected medium.</p></fieldset>\
           </section>\
           <div id=\"ca-looks\"></div>\
         </div>\
         <fieldset class=\"ca-dock\"><legend class=\"ca-sr\">Style</legend>{styles}</fieldset>\
         <div class=\"ca-toast\" id=\"ca-toast\" hidden><span class=\"ca-toast-mark\" aria-hidden=\"true\"></span>\
           <p id=\"ca-toast-text\"></p>\
           <button type=\"button\" class=\"ca-toast-close\" data-dismiss aria-label=\"Dismiss\">×</button></div>",
        lo = COLUMNS.start(),
        hi = COLUMNS.end(),
        media = radio_options("medium", Look::ALL.map(Look::medium)),
        marks = radio_options("mark", MarkChoice::ALL.map(MarkChoice::name)),
        colours = radio_options("colour", web_colours().map(ColorKind::name)),
        knob = tune_markup(Tune::Dial(Dial::Knob)),
        edge = tune_markup(EDGE),
        focus = FOCUS.into_iter().map(|d| tune_markup(Tune::Dial(d))).collect::<String>(),
        brightness = tune_markup(Tune::Dial(Dial::Brightness)),
        contrast = tune_markup(Tune::Dial(Dial::Contrast)),
        grain = tune_markup(Tune::Dial(Dial::Grain)),
        texture = tune_markup(Tune::Dial(Dial::Texture)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;
    use image::{Rgba, RgbaImage};

    fn loaded() -> (App, egui::Context) {
        let ctx = egui::Context::default();
        let mut app = App::blank(true);
        app.set_source(RgbaImage::from_pixel(80, 60, Rgba([120, 90, 60, 255])), "photo.jpg".into(), &ctx);
        app.rebuild();
        (app, ctx)
    }

    #[test]
    fn crop_history_uses_the_full_picture_and_resets_on_replacement() {
        use crate::edits::Crop;
        let (mut app, ctx) = loaded();
        let original = RgbaImage::from_fn(80, 60, |x, y| Rgba([x as u8, y as u8, 0, 255]));
        app.set_source(original.clone(), "a.png".into(), &ctx);
        let left = Crop { x: 0, y: 0, w: 40, h: 60 };
        app.edit(|app| app.set_crop(left));
        app.edit(|app| app.set_crop(Crop { x: 40, ..left }));
        app.rebuild();
        assert_eq!(app.source.as_ref().unwrap().get_pixel(0, 0)[0], 40);
        let right = image::imageops::crop_imm(&original, 40, 0, 40, 60).to_image();
        assert_eq!(app.source.as_deref(), Some(&right));
        check_export_grid(&app);
        app.run(Command::Undo, &ctx);
        assert_eq!(app.source.as_ref().unwrap().get_pixel(0, 0)[0], 0);
        app.run(Command::Redo, &ctx);
        assert_eq!(app.source.as_deref(), Some(&right));
        app.edit(|app| app.set_crop(Crop { w: 80, ..left }));
        assert_eq!(app.source.as_deref(), Some(&original));
        app.run(Command::Undo, &ctx);
        app.set_source(original.clone(), "b.png".into(), &ctx);
        assert_eq!(app.source.as_deref(), Some(&original));
        assert_eq!(app.edits.available(), [false, false]);
    }

    /// What a control posts, as the browser would send it, run on the app.
    fn post(app: &mut App, ctx: &egui::Context, name: &str, value: &str) {
        let command = parse(name, value).unwrap_or_else(|| panic!("{name}={value} should parse"));
        app.run(command, ctx);
        app.finish_export();
        if app.dirty {
            app.rebuild();
        }
    }

    fn style_index(style: Style) -> String {
        style.index().to_string()
    }

    /// Everything the page is given: the header's actions and the panel.
    fn markup() -> String {
        head_markup() + &panel_markup()
    }

    #[test]
    fn each_painted_stroke_and_clear_is_one_edit() {
        let (mut app, ctx) = loaded();
        let base = app.settings;
        let first = format!("01{}", "00".repeat(511));
        let second = format!("01{}80", "00".repeat(510));
        post(&mut app, &ctx, "paint-focus", &first);
        let one = app.settings;
        assert_eq!(one.focus.strength, 0.5);
        post(&mut app, &ctx, "paint-focus", &second);
        let two = app.settings;
        assert!(one != two);
        let saved = recipe::encode(app.style, two);
        assert!(recipe::decode(app.style, &saved) == Some(two));
        for bad in ["00".repeat(512), "gg".repeat(512), first[..1022].to_owned(), first.repeat(2)] {
            assert!(parse("paint-focus", &bad).is_none());
            assert!(recipe::decode(app.style, &saved.replace(&second, &bad)).is_none());
        }
        post(&mut app, &ctx, "paint-focus", "");
        assert!(app.settings == base);
        for expected in [two, one, base] {
            post(&mut app, &ctx, "undo", "");
            assert!(app.settings == expected);
        }
        post(&mut app, &ctx, "redo", "");
        assert!(app.settings == one);
        post(&mut app, &ctx, "place-focus", "0.3,0.6");
        assert!(app.settings.focus.brush.is_none());
        assert!(recipe::encode(app.style, app.settings).starts_with("v3|"));
    }

    #[test]
    fn placing_focus_is_one_edit() {
        let (mut app, ctx) = loaded();
        let base = app.settings;
        post(&mut app, &ctx, "place-focus", "0.8,0.1");
        let focus = app.settings.focus;
        assert_eq!((focus.x, focus.y, focus.strength), (0.8, 0.1, 0.5));
        post(&mut app, &ctx, "undo", "");
        assert!(app.settings == base);
        post(&mut app, &ctx, "focus", "0.75");
        post(&mut app, &ctx, "place-focus", "1,0");
        assert_eq!(app.settings.focus.strength, 0.75);
        for invalid in ["0", "1,0,1", "NaN,0", "-0.1,0", "0,1.1"] {
            assert!(parse("place-focus", invalid).is_none());
        }
    }

    #[test]
    fn focus_survives_history_and_saved_looks_and_resets_with_the_style() {
        let (mut app, ctx) = loaded();
        let base = app.settings;
        for (key, value) in [("focus-x", "0.8"), ("focus-y", "0.1"), ("focus-radius", "0.2"), ("focus", "0.75")] {
            post(&mut app, &ctx, key, value);
        }
        let focused = app.settings;
        assert!(focused.focus == crate::ascii::Focus { brush: None, x: 0.8, y: 0.1, radius: 0.2, strength: 0.75 });
        let recipe = recipe::encode(app.style, focused);
        assert!(recipe::decode(app.style, &recipe) == Some(focused));
        for (field, bad) in [("focus=0.75", "focus=NaN"), ("focus-radius=0.2", "focus-radius=0"),
            ("focus-x=0.8", "focus-x=1.1"), ("focus-y=0.1", "focus-y=-0.1"), ("|focus-y=0.1", "")] {
            assert!(recipe::decode(app.style, &recipe.replace(field, bad)).is_none());
        }
        post(&mut app, &ctx, "undo", "");
        assert_eq!(app.settings.focus.strength, 0.0);
        post(&mut app, &ctx, "redo", "");
        assert!(app.settings == focused);
        post(&mut app, &ctx, "save-recipe", "");
        post(&mut app, &ctx, "reset", "");
        assert!(app.settings == base);
        post(&mut app, &ctx, "apply-recipe", "");
        assert!(app.settings == focused);
    }

    #[test]
    fn gradient_swatch_changes_all_stops_in_one_edit() {
        let (mut app, ctx) = loaded();
        post(&mut app, &ctx, "colour", "8");
        post(&mut app, &ctx, "midtones", "#102030");
        let before = app.settings;
        post(&mut app, &ctx, "gradient", "0");
        assert_eq!(app.settings.gradient, [[32, 13, 36], [211, 69, 43], [255, 231, 154]]);
        post(&mut app, &ctx, "undo", "");
        assert!(app.settings == before);
        assert!(parse("gradient", "3").is_none());
    }

    #[test]
    fn character_edits_survive_recipes_comparison_history_and_styles() {
        let (mut app, ctx) = loaded();
        let ramp = " .-|/\\\"'&<>$ ";
        for invalid in ["a", "  ", "\na", "é#", &"123".repeat(32)] {
            assert!(parse("ramp", invalid).is_none());
        }
        post(&mut app, &ctx, "columns", "32");
        let base = app.settings;
        assert!(recipe::encode(app.style, base).starts_with("v1|"));
        app.run(Command::Pin, &ctx);
        for (key, value) in [("ramp", ramp), ("directional", "true"), ("edge", "0.75"),
            ("colour", "8"), ("shadows", "#002244"), ("midtones", "#4488aa"),
            ("highlights", "#eeeeff"), ("dither", "3")] {
            post(&mut app, &ctx, key, value);
        }
        let custom = app.settings;
        assert!(custom.mark == Mark::Chars && custom.directional);
        assert_eq!(custom.custom_ramp.unwrap().text(), ramp);
        assert_eq!(custom.gradient, [[0, 34, 68], [68, 136, 170], [238, 238, 255]]);
        assert!(app.grid.cells.iter().all(|c| ramp.contains(c.ch)));
        let recipe = recipe::encode(app.style, custom);
        assert!(recipe.starts_with("v2|"));
        assert!(recipe::decode(app.style, &recipe) == Some(custom));
        for (key, bad) in [("ramp=20", "ramp=00"), ("edge=0.75", "edge=NaN"),
            ("Floyd–Steinberg", "invalid"), ("Chars", "Cells"), ("#4488aa", "#aabbxx")] {
            assert!(recipe::decode(app.style, &recipe.replace(key, bad)).is_none());
        }
        post(&mut app, &ctx, "undo", "");
        assert_eq!(app.settings.dither, Dither::Default);
        post(&mut app, &ctx, "redo", "");
        assert!(app.settings == custom);
        app.run(Command::Compare, &ctx);
        assert!(app.settings == base);
        app.run(Command::Compare, &ctx);
        assert!(app.settings == custom);
        post(&mut app, &ctx, "style", "7");
        post(&mut app, &ctx, "style", "0");
        assert!(app.settings == custom);
        post(&mut app, &ctx, "medium", "4");
        assert!(app.settings.custom_ramp.is_none() && !app.settings.directional);
    }

    #[test]
    fn plain_imports_choose_a_treatment_until_the_user_takes_over() {
        let (mut app, ctx) = loaded();
        app.auto_style = true;
        let import = |app: &mut App, pixel| {
            app.jobs_tx.send(crate::Job::Loaded {
                name: "photo.png".into(),
                img: RgbaImage::from_pixel(64, 64, Rgba(pixel)),
            }).unwrap();
            app.poll_jobs(&ctx);
        };
        let flat = [128, 128, 128, 255];
        let red = [255, 0, 0, 255];
        post(&mut app, &ctx, "columns", "97");
        import(&mut app, flat);
        assert_eq!(app.style, Style::Colour);
        let photo = app.settings;
        assert!(photo.look == Look::Ansi && photo.mark == Mark::Chars);
        assert!(photo.color_kind == ColorKind::Source && !photo.shade_cells && photo.auto_levels);
        assert!(photo.adaptive && photo.cols == 97);
        assert!(recipe::decode(app.style, &recipe::encode(app.style, photo)) == Some(photo));
        post(&mut app, &ctx, "undo", "");
        assert!(app.settings == Style::Colour.settings(97));
        post(&mut app, &ctx, "redo", "");
        assert!(app.settings == photo);
        import(&mut app, red);
        assert_eq!(app.style, Style::Colour);
        assert!(app.settings == photo, "the same recipe meters each source independently");
        post(&mut app, &ctx, "style", &style_index(Style::Spectrum));
        assert!(app.settings == Style::Spectrum.settings(97));
        post(&mut app, &ctx, "undo", "");
        post(&mut app, &ctx, "brightness", "0.25");
        let edited = app.settings;
        import(&mut app, flat);
        assert!(app.settings == edited);
        assert_eq!(app.edits.available(), [false, false]);
        assert!(!markup().contains("Suggest"));
    }

    #[test]
    fn reselecting_a_style_or_restoring_an_identical_recipe_is_explicit() {
        for action in ["style", "apply-recipe"] {
            let (mut app, ctx) = loaded();
            app.auto_style = true;
            app.recipes[app.style.index()] = Some(app.settings);
            let explicit = app.settings;
            post(&mut app, &ctx, action, "0");
            app.jobs_tx.send(crate::Job::Loaded {
                name: "gray.png".into(),
                img: RgbaImage::from_pixel(32, 32, Rgba([80, 80, 80, 255])),
            }).unwrap();
            app.poll_jobs(&ctx);
            assert_eq!(app.style, Style::Colour);
            assert!(app.settings == explicit);
        }
    }

    #[test]
    fn web_adjust_omits_unused_ink_and_spectrum_controls() {
        let palette = |s: &Settings| {
            let mut a = Adjust::of(s);
            a.limit_to_renderer(s);
            a.palette.into_iter().map(|t| t.key()).collect::<Vec<_>>()
        };
        let mut s = Style::Stipple.settings(100);
        assert!(palette(&s).is_empty());
        s.color_kind = ColorKind::Duo;
        assert_eq!(palette(&s), ["paper"]);
        s.color_kind = ColorKind::Teal;
        assert_eq!(palette(&s), ["strength"]);
        s.color_kind = ColorKind::Visor;
        s.spectrum_mix = 1.0;
        assert_eq!(palette(&s), ["mix"]);
        s.spectrum_mix = 0.5;
        assert_eq!(palette(&s), ["shift", "range", "mix"]);
    }

    #[test]
    fn auto_detail_follows_the_fit_until_manual_input_history_or_a_recipe() {
        let (mut app, ctx) = loaded();
        app.auto_detail = true;
        app.fit_detail(360.0);
        let narrow = app.settings.cols;
        assert!((60..=80).contains(&narrow));
        app.fit_detail(1200.0);
        let wide = app.settings.cols;
        assert!(wide > narrow && wide <= 200);
        assert_eq!(app.edits.available(), [false, false]);

        post(&mut app, &ctx, "columns", "337");
        app.fit_detail(360.0);
        assert_eq!(app.settings.cols, 337);
        post(&mut app, &ctx, "undo", "");
        app.fit_detail(360.0);
        assert_eq!(app.settings.cols, wide);
        post(&mut app, &ctx, "auto-detail", "");
        app.fit_detail(360.0);
        assert_eq!(app.settings.cols, narrow);

        app.recipes[app.style.index()] = Some(app.style.settings(245));
        post(&mut app, &ctx, "apply-recipe", "");
        app.fit_detail(1200.0);
        assert_eq!(app.settings.cols, 245);
        assert!(!View::of(&app).auto_detail);
    }

    #[test]
    fn dock_lists_every_style_once_and_nothing_retired() {
        let html = markup();
        for style in Style::ALL {
            let entry = format!("<span class=\"ca-name\">{}</span>", escape(style.name()));
            assert_eq!(html.matches(&entry).count(), 1, "{}", style.name());
            assert_eq!(html.matches(&format!("data-glyph=\"{}\"", style.slug())).count(), 1, "{}", style.name());
        }
        let lower = html.to_lowercase();
        for retired in ["ink on paper", "data-glyph=\"ink\"", "blueprint", "preset", "name=\"look\"", "tuning", "name=\"save\""] {
            assert!(!lower.contains(retired), "{retired} should be gone");
        }
        assert_eq!(html.matches("name=\"style\"").count(), Style::ALL.len());
        assert_eq!(html.matches("name=\"format\"").count(), FORMATS.len());
        assert_eq!(html.matches("name=\"export\"").count(), 2, "the header button and the drawer's Download");
        for item in TUNES {
            assert_eq!(html.matches(&format!("data-tune=\"{}\"", item.key())).count(), 1, "{}", item.key());
        }
        // Every choice the markup offers parses back to a command, and nothing past the end does.
        for (name, count) in [("style", Style::ALL.len()), ("mark", 3), ("colour", web_colours().count())] {
            for i in 0..count {
                assert!(parse(name, &i.to_string()).is_some(), "{name} {i}");
            }
            assert!(parse(name, &count.to_string()).is_none(), "{name} past the end");
        }
        for retired in ["8", "9", "ink", "Ink on paper"] {
            assert!(parse("style", retired).is_none(), "retired style {retired}");
        }
        for kind in FORMATS {
            assert_eq!(parse("format", kind.ext()), Some(Command::Format(kind)));
        }
        assert!(parse("format", "unknown").is_none() && parse("advanced", "maybe").is_none());
    }

    #[test]
    fn changing_medium_preserves_colour_tone_grain_and_columns() {
        let (mut app, ctx) = loaded();
        post(&mut app, &ctx, "style", "2");
        post(&mut app, &ctx, "columns", "80");
        post(&mut app, &ctx, "brightness", "0.21");
        post(&mut app, &ctx, "grain", "0.34");
        let palette = app.settings.color_kind;
        for (index, medium) in Look::ALL.into_iter().enumerate() {
            post(&mut app, &ctx, "medium", &index.to_string());
            let s = app.settings;
            assert_eq!(s.look, medium);
            assert_eq!((s.color_kind, s.tone_brightness, s.grain, s.cols), (palette, 0.21, 0.34, 80));
            assert!(recipe::decode(app.style, &recipe::encode(app.style, s)) == Some(s));
        }
    }

    #[test]
    fn dragging_retains_the_start_and_discards_intermediate_previews() {
        let (mut app, ctx) = loaded();
        post(&mut app, &ctx, "gesture", "true");
        post(&mut app, &ctx, "columns", "90");
        let retained = app.recent.bytes();
        for value in ["104", "111", "133"] {
            post(&mut app, &ctx, "columns", value);
            assert_eq!(app.recent.bytes(), retained);
        }
        post(&mut app, &ctx, "gesture", "false");
        post(&mut app, &ctx, "undo", "");
        assert_eq!(app.grid.cols, 500);
        post(&mut app, &ctx, "redo", "");
        assert_eq!(app.grid.cols, 133);
    }

    #[test]
    fn exploration_preserves_edits_and_groups_each_drag() {
        let (mut app, ctx) = loaded();
        for (key, value) in [("columns","64"), ("gesture","true"), ("brightness","0.1"),
            ("brightness","0.2"), ("gesture","false"), ("undo","")] {
            post(&mut app, &ctx, key, value);
        }
        assert_eq!(app.settings.tone_brightness, 0.0);
        post(&mut app, &ctx, "redo", "");
        let tuned = app.settings;
        assert_eq!(tuned.tone_brightness, 0.2);
        assert!(parse("pin", "").is_none() && parse("compare", "").is_none());
        app.run(Command::Pin, &ctx);
        post(&mut app, &ctx, "style", "2");
        post(&mut app, &ctx, "columns", "85");
        app.run(Command::Compare, &ctx);
        assert!(app.settings == tuned);
        app.run(Command::Compare, &ctx);
        assert!(app.settings == Style::Terminal.settings(85));
        post(&mut app, &ctx, "style", "0");
        assert!(app.settings == Settings {cols:85, ..tuned});
        post(&mut app, &ctx, "reset", "");
        post(&mut app, &ctx, "undo", "");
        assert_eq!(app.settings.tone_brightness, 0.2);
        post(&mut app, &ctx, "contrast", "1.2");
        post(&mut app, &ctx, "redo", "");
        assert_eq!(app.settings.tone_contrast, 1.2);
        app.set_source(banded(50,30), "new.jpg".into(), &ctx);
        post(&mut app, &ctx, "undo", "");
        assert_eq!(app.settings.tone_contrast, 1.2);
        assert!(View::of(&app).reference.is_none());
    }

    #[test]
    fn choosing_a_style_resets_its_settings_but_keeps_detail_and_the_still() {
        let (mut app, ctx) = loaded();
        post(&mut app, &ctx, "columns", "240");
        post(&mut app, &ctx, "invert", "true");
        post(&mut app, &ctx, "style", &style_index(Style::Terminal));
        assert!(app.settings == Style::Terminal.settings(240));
        assert_eq!((app.grid.cols, app.source_name.as_str()), (240, "photo.jpg"));
        let view = View::of(&app);
        assert!(view.style == Style::Terminal && !view.custom);
        assert!(view.status.ends_with("· Terminal"), "{}", view.status);
    }

    #[test]
    fn a_manual_edit_marks_the_style_custom_and_reset_returns_to_that_style() {
        let (mut app, ctx) = loaded();
        post(&mut app, &ctx, "style", &style_index(Style::Stipple));
        post(&mut app, &ctx, "columns", "300");
        assert!(!View::of(&app).custom, "detail is not a tweak to the style");
        post(&mut app, &ctx, "contrast", "1.6");
        post(&mut app, &ctx, "colour", &COLOURS.iter().position(|k| *k == ColorKind::Amber).unwrap().to_string());
        let view = View::of(&app);
        assert!(view.style == Style::Stipple && view.custom);
        assert!(view.status.ends_with("· Stipple (custom)"), "{}", view.status);
        post(&mut app, &ctx, "reset", "");
        assert!(app.settings == Style::Stipple.settings(300), "reset lands on the chosen style, not the lead");
        assert!(!View::of(&app).custom);
    }

    #[test]
    fn controls_the_style_does_not_offer_are_absent_and_ignored() {
        let (mut app, ctx) = loaded();
        post(&mut app, &ctx, "texture", "0.1");
        post(&mut app, &ctx, "shift", "0.3");
        assert!(app.settings == Style::lead());
        post(&mut app, &ctx, "knob", "99");
        assert_eq!(app.settings.contrast, 4.0);
        post(&mut app, &ctx, "brightness", "-9");
        assert_eq!(app.settings.tone_brightness, -0.5);
        post(&mut app, &ctx, "columns", "9000");
        assert_eq!(app.settings.cols, *COLUMNS.end());
        assert_eq!(app.grid.cols, crate::ascii::sampling_cols(&app.settings), "the grid is rebuilt at the clamped detail");
        post(&mut app, &ctx, "columns", "2");
        assert_eq!(app.settings.cols, *COLUMNS.start());
    }

    #[test]
    fn adjust_shows_tone_then_the_palette_and_keeps_advanced_small() {
        let keys = |items: &[Tune]| items.iter().map(|i| i.key()).collect::<Vec<_>>();
        let colour = Adjust::of(&Style::Colour.settings(150));
        assert_eq!(keys(&colour.tone), ["brightness", "contrast", "knob", "grain"]);
        assert!(colour.palette.is_empty());
        assert_eq!(keys(&colour.advanced), ["auto-levels", "gamma", "invert"]);
        let spectrum = Adjust::of(&Style::Spectrum.settings(150));
        assert_eq!(keys(&spectrum.palette), ["shift", "range", "mix"], "a spectrum's own controls stay in the open");
        assert_eq!(keys(&spectrum.advanced), ["auto-levels", "gamma", "invert", "texture"]);
        let stipple = Adjust::of(&Style::Stipple.settings(150));
        assert_eq!(keys(&stipple.palette), ["strength"]);
        let news = Adjust::of(&Style::Newsprint.settings(150));
        assert_eq!(keys(&news.palette), ["ink", "paper"]);
        assert_eq!(Dial::Knob.label(Look::Crt), "Glow");
        // Every control any style can show is in the static markup, in its own group.
        for style in Style::ALL {
            let a = Adjust::of(&style.settings(150));
            for (group, range) in [(&a.tone, TONE), (&a.palette, PALETTE), (&a.advanced, ADVANCED)] {
                assert!(group.iter().all(|t| TUNES[range.clone()].contains(t)), "{}", style.name());
            }
        }
        assert_eq!(TONE.end, PALETTE.start);
        assert_eq!((PALETTE.end, ADVANCED.end), (ADVANCED.start, TUNES.len()));
    }

    #[test]
    fn every_dial_takes_an_exact_value_and_reset_stays_in_place() {
        let html = markup();
        for dial in Dial::ALL {
            let key = dial.key();
            assert!(html.contains(&format!("type=\"number\" class=\"ca-exact\" id=\"ca-{key}-number\" name=\"{key}\"")), "{key}");
            assert!(html.contains(&format!("type=\"range\" id=\"ca-{key}\" name=\"{key}\"")), "{key}");
        }
        assert!(html.contains("id=\"ca-reset\" name=\"reset\" aria-disabled=\"true\""), "Reset stays mounted across updates");
        assert!(!html.contains("inputmode=\"decimal\""), "phone keyboards keep the minus sign");
    }

    #[test]
    fn a_collapsed_advanced_section_counts_its_changes() {
        let (mut app, ctx) = loaded();
        post(&mut app, &ctx, "style", &style_index(Style::Spectrum));
        assert_eq!(View::of(&app).advanced_changed, 0);
        post(&mut app, &ctx, "shift", "0.2");
        assert_eq!(View::of(&app).advanced_changed, 0, "palette controls are in the open");
        post(&mut app, &ctx, "gamma", "1.7");
        post(&mut app, &ctx, "invert", "true");
        let view = View::of(&app);
        assert!(view.custom && view.advanced_changed == 2);
        post(&mut app, &ctx, "reset", "");
        assert_eq!(View::of(&app).advanced_changed, 0);
    }

    #[test]
    fn a_replacement_still_keeps_every_choice() {
        let (mut app, ctx) = loaded();
        post(&mut app, &ctx, "style", &style_index(Style::Hatch));
        post(&mut app, &ctx, "gamma", "1.8");
        post(&mut app, &ctx, "columns", "90");
        let tuned = app.settings;
        app.set_source(RgbaImage::from_pixel(30, 300, Rgba([10, 200, 30, 255])), "tall.png".into(), &ctx);
        app.rebuild();
        assert!(app.settings == tuned && app.style == Style::Hatch);
        assert!(View::of(&app).custom);
        assert_eq!(app.grid.cols, 90);
    }

    #[test]
    fn duo_colours_round_trip() {
        let (mut app, ctx) = loaded();
        post(&mut app, &ctx, "colour", &COLOURS.iter().position(|k| *k == ColorKind::Duo).unwrap().to_string());
        post(&mut app, &ctx, "paper", "#102030");
        assert_eq!(app.settings.duo_paper, [0x10, 0x20, 0x30]);
        assert_eq!(Tune::Duo(Duo::Paper).value(&app.settings), "#102030");
        assert!(parse("paper", "#12").is_none() && parse("paper", "red").is_none());
    }

    #[test]
    fn readiness_and_export_follow_the_still() {
        let mut app = App::blank(true);
        let empty = View::of(&app);
        assert_eq!(empty.settings.cols, 500);
        assert_eq!((empty.readiness, empty.status.as_str(), empty.open_label), (Readiness::Empty, "No image loaded", "Choose image"));
        assert!(!empty.can_export() && empty.output.is_none() && empty.output_short.is_none());
        let ctx = egui::Context::default();
        app.run(Command::Export, &ctx);
        assert!(app.error.is_some() && app.busy.is_none(), "export with no still says why instead of starting");
        app.error = None;
        app.busy = Some("Decoding…");
        let busy = View::of(&app);
        assert_eq!((busy.readiness, busy.open_label), (Readiness::Busy, "Decoding…"));
        assert!(!busy.can_export());

        let (mut app, ctx) = loaded();
        let ready = View::of(&app);
        assert_eq!((ready.readiness, ready.open_label), (Readiness::Ready, "Replace"));
        assert!(ready.status.starts_with(&format!("photo.jpg · 500 × {} cells · Colour", app.grid.rows)), "{}", ready.status);
        assert!(ready.can_export());
        let (w, h) = io::output_px(app.grid.cols, app.grid.rows, Mark::Cells);
        assert_eq!(ready.output, Some(format!("{w} × {h} px")));
        assert_eq!(ready.output_short, Some(format!("{w}×{h}")));
        post(&mut app, &ctx, "format", "txt");
        let text = View::of(&app);
        assert_eq!(text.output, Some(format!("{} × {} characters", app.grid.cols, app.grid.rows)));
        assert_eq!(text.output_short, Some(format!("{}×{} chars", app.grid.cols, app.grid.rows)));
    }

    #[test]
    fn print_and_custom_sizes_survive_format_changes_and_reject_invalid_images() {
        let (mut app, ctx) = loaded();
        post(&mut app, &ctx, "size-mode", "print");
        for (paper, w, h) in [("a4", 2480, 3508), ("a5", 1748, 2480), ("letter", 2550, 3300)] {
            post(&mut app, &ctx, "export-paper", paper);
            for (orientation, x, y) in [("portrait", w, h), ("landscape", h, w)] {
                post(&mut app, &ctx, "orientation", orientation);
                assert_eq!(View::of(&app).output.unwrap(), format!("{x} × {y} px"));
            }
        }
        post(&mut app, &ctx, "size-mode", "custom");
        for bad in ["", "0", "-1", "2.5", "16384", "999999999999"] {
            post(&mut app, &ctx, "export-width", bad);
            assert!(!View::of(&app).can_export());
        }
        post(&mut app, &ctx, "format", "txt");
        assert!(View::of(&app).can_export());
        post(&mut app, &ctx, "format", "svg");
        assert!(!View::of(&app).can_export());
        post(&mut app, &ctx, "export-width", "513");
        post(&mut app, &ctx, "export-height", "777");
        assert_eq!(View::of(&app).output.unwrap(), "513 × 777 px, vector");
    }

    #[test]
    fn output_size_matches_what_export_writes() {
        let (mut app, ctx) = loaded();
        for (style, cols) in [(Style::Colour, 150), (Style::AmberCrt, 137), (Style::Newsprint, 333), (Style::Colour, 700), (Style::Colour, 16)] {
            post(&mut app, &ctx, "style", &style_index(style));
            post(&mut app, &ctx, "columns", &cols.to_string());
            let png = io::encode_at(ExportKind::Png, app.grid.cols, app.grid.rows, &app.grid.cells, app.settings.mark, app.sizing.size(), false).unwrap();
            let (w, h) = image::load_from_memory(&png).unwrap().into_rgba8().dimensions();
            assert_eq!(View::of(&app).output.unwrap(), format!("{w} × {h} px"), "{} at {cols}", style.name());
            assert!(describe(ExportKind::Png, &png, app.grid.cols, app.grid.rows).starts_with(&format!("{w} × {h} px, ")));
        }
        assert_eq!(describe(ExportKind::Txt, &[0; 10], 4, 3), "4 × 3 characters, 10 B");
        assert_eq!(describe(ExportKind::Svg, &[0; 2048], 4, 3), "4 × 3 cells, vector, 2 KB");
    }

    #[test]
    fn copies_report_only_what_landed_and_errors_show_by_export() {
        let (mut app, ctx) = loaded();
        assert_eq!(View::of(&app).feedback, None);
        post(&mut app, &ctx, "copy", "text");
        let view = View::of(&app);
        assert_eq!((view.notice.as_str(), view.feedback), ("copied text", Some(Feedback::Copied(Copied::Text))));
        app.notice = Some(Notice::Saved("photo.png".into()));
        let view = View::of(&app);
        assert_eq!(view.notice, "saved photo.png");
        assert_eq!(view.feedback, None, "a saved file shows as its link, not a copy line");
        assert!(view.saved);
        app.error = Some("Could not copy image.".into());
        let view = View::of(&app);
        assert!(view.notice.is_empty() && view.feedback == Some(Feedback::Error("Could not copy image.".into())));
        assert!(!view.saved, "an error outranks the last save");
        for kind in FORMATS {
            app.format = kind;
            assert_eq!(View::of(&app).supports_alpha(), matches!(kind, ExportKind::Png | ExportKind::Webp | ExportKind::Svg));
        }
        // Export is one click in the header; its drawer holds the copies.
        let head = head_markup();
        let drawer = head.find("id=\"ca-export-menu\"").unwrap();
        assert!(head[..drawer].contains("id=\"ca-export\" name=\"export\""));
        assert_eq!(head[drawer..].matches("name=\"copy\"").count(), 2);
    }

    #[test]
    fn file_names_are_escaped() {
        assert_eq!(escape("<a href=\"x\">&"), "&lt;a href=&quot;x&quot;&gt;&amp;");
    }

    fn banded(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| Rgba([(x * 255 / w) as u8, (y * 255 / h) as u8, ((x ^ y) * 7 % 256) as u8, 255]))
    }

    // Cache correctness depends on the exact inputs to the encoder. Compare
    // every cell here, and exercise the real encoder in the export tests.
    fn check_export_grid(app: &App) {
        let (cols, rows, cells, mark) = app.export_grid(ExportKind::Png);
        let (w, h, fresh) = crate::ascii::convert(app.source.as_ref().unwrap(), &app.settings);
        assert!(mark == app.settings.mark && (cols, rows) == (w,h));
        assert_eq!(cells.len(), fresh.len());
        assert!(cells.iter().zip(fresh).all(|(a,b)| a.ch == b.ch && a.color == b.color));
    }

    /// Settings seen on this still and the cells each produced.
    type Seen = Vec<(Settings, std::sync::Arc<Vec<crate::ascii::Cell>>)>;

    /// Checks the result just shown: it exports what a fresh conversion
    /// would, and it is the earlier result exactly when these settings were
    /// seen before. Returns whether it was a revisit.
    fn check(app: &App, seen: &mut Seen, step: &str) -> bool {
        check_export_grid(app);
        let before = seen.iter().find(|(s, _)| *s == app.settings);
        let revisit = before.is_some();
        match before {
            Some((_, cells)) => assert!(std::sync::Arc::ptr_eq(cells, &app.grid.cells), "{step}: converted again"),
            None => {
                assert!(!seen.iter().any(|(_, c)| std::sync::Arc::ptr_eq(c, &app.grid.cells)), "{step}: reused another result");
                seen.push((app.settings, app.grid.cells.clone()));
            }
        }
        revisit
    }

    #[test]
    fn every_change_shows_its_own_result_and_going_back_reuses_it() {
        let ctx = egui::Context::default();
        let mut app = App::blank(true);
        app.set_source(banded(160, 120), "a.png".into(), &ctx);
        app.rebuild();
        let mut seen = Seen::new();
        check(&app, &mut seen, "first");
        let duo = COLOURS.iter().position(|k| *k == ColorKind::Duo).unwrap().to_string();
        let steps = [
            ("style", style_index(Style::Newsprint)),
            ("style", style_index(Style::Colour)),
            ("columns", "400".into()),
            ("columns", "700".into()),
            ("columns", "150".into()),
            ("gamma", "1.8".into()),
            ("reset", String::new()),
            ("colour", duo),
            ("paper", "#102030".into()),
            ("ink", "#f0e0d0".into()),
            ("paper", "#203040".into()),
            ("contrast", "1.4".into()),
            ("brightness", "0.2".into()),
            ("invert", "true".into()),
            ("reset", String::new()),
            ("style", style_index(Style::Stipple)),
            ("style", style_index(Style::Terminal)),
            ("style", style_index(Style::Newsprint)),
            ("columns", "700".into()),
            ("style", style_index(Style::Terminal)),
            ("columns", "150".into()),
        ];
        let mut revisits = 0;
        for (name, value) in &steps {
            post(&mut app, &ctx, name, value);
            revisits += check(&app, &mut seen, &format!("{name}={value}")) as usize;
        }
        assert!(revisits >= 4, "only {revisits} revisits; the steps no longer go back");

        // A new still drops every result of the old one, even at the same settings.
        app.set_source(banded(90, 200), "b.png".into(), &ctx);
        app.rebuild();
        assert_eq!(app.recent.bytes(), 0);
        let old = std::mem::take(&mut seen);
        for step in ["new still", "style", "back"] {
            if step == "style" { post(&mut app, &ctx, "style", &style_index(Style::Hatch)) }
            if step == "back" { post(&mut app, &ctx, "style", &style_index(Style::Terminal)) }
            assert!(!old.iter().any(|(_, c)| std::sync::Arc::ptr_eq(c, &app.grid.cells)), "{step}: shows the old still");
            check(&app, &mut seen, step);
        }
    }

    #[test]
    fn kept_results_stay_within_budget_and_a_result_past_it_still_shows() {
        let ctx = egui::Context::default();
        let mut app = App::blank(true);
        app.set_source(banded(160, 120), "a.png".into(), &ctx);
        app.rebuild();
        let one = app.grid.bytes();
        for budget in [one / 2, one * 3] {
            app.recent = crate::results::Recent::new(budget);
            for i in 0..40 {
                let style = Style::ALL[i % Style::ALL.len()];
                post(&mut app, &ctx, "style", &style_index(style));
                post(&mut app, &ctx, "gamma", &format!("{}", 0.5 + i as f32 * 0.05));
                check_export_grid(&app);
                assert!(app.recent.bytes() <= budget, "{} kept at budget {budget}", app.recent.bytes());
            }
        }
    }
}
