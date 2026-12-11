//! The controls, as one registry both surfaces draw. On the web they are
//! real form controls over the artwork, so keyboards, screen readers and
//! browser agents use the same
//! interface as everyone else; natively egui paints them. Both send
//! `Command`s to the one `App` and read it back through `View`; nothing
//! here keeps state of its own.

use std::ops::RangeInclusive;

use crate::ascii::{ColorKind, Look, Mark, Settings, COLUMNS};
use crate::io::{self, ExportKind};
use crate::style::Style;
use crate::{App, COLOURS};

#[cfg(target_arch = "wasm32")]
pub mod web;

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
                s.shade_cells = self == Self::Shaded;
            }
        }
    }
}

/// A numeric adjustment. Which settings field the knob moves depends on the look.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dial {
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
    pub const ALL: [Dial; 9] = [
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
            Self::Brightness => "Brightness",
            Self::Contrast => "Contrast",
            Self::Knob => match look {
                Look::Visor | Look::Blocks | Look::Dither | Look::Hatch => "Weight",
                Look::Crt | Look::Scan => "Glow",
                Look::Ansi => "Chroma",
                Look::Stipple => "Shadow",
                Look::InkPaper => "Ink density",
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
            Self::Brightness | Self::Contrast => None,
            Self::Knob => Some(match look {
                Look::Visor | Look::Blocks | Look::Dither | Look::Hatch => "How strongly tone separates dense marks from light ones.",
                Look::Crt | Look::Scan => "Lifts or sinks the phosphor glow around each mark.",
                Look::Ansi => "How much of the still's colour the characters carry.",
                Look::Stipple => "How far dots shrink in the shadows.",
                Look::InkPaper => "How much ink each dot lays down.",
            }),
            Self::Strength => Some("How far marks move toward the palette from grey."),
            Self::Gamma => Some("Bends midtones. Below 1 opens shadows, above 1 deepens them."),
            Self::Texture => Some("Grain inside each spectrum cell."),
            Self::Shift => Some("Rotates which tones take which spectrum colour."),
            Self::Range => Some("How much of the spectrum the tones span."),
            Self::Mix => Some("Blends the still's own colour back into the spectrum."),
        }
    }

    pub fn range(self, look: Look) -> RangeInclusive<f32> {
        match self {
            Self::Knob => look.knob().1,
            Self::Texture | Self::Mix | Self::Strength => 0.0..=1.0,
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
                Look::InkPaper => &mut s.ink_density,
            },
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
pub const TUNES: [Tune; 13] = [
    Tune::Dial(Dial::Brightness),
    Tune::Dial(Dial::Contrast),
    Tune::Dial(Dial::Knob),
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
pub const TONE: std::ops::Range<usize> = 0..3;
pub const PALETTE: std::ops::Range<usize> = 3..9;
pub const ADVANCED: std::ops::Range<usize> = 9..13;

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
        if s.look == Look::Visor {
            advanced.push(Tune::Dial(Dial::Texture));
        }
        Self { tone, palette, advanced }
    }

    pub fn offers(&self, item: Tune) -> bool {
        [&self.tone, &self.palette, &self.advanced].iter().any(|group| group.contains(&item))
    }
}

/// Mark and palette refine a style. Ink on paper draws its own dots in its
/// own two colours, so it has neither.
pub fn chooses_mark_and_colour(s: &Settings) -> bool {
    s.look != Look::InkPaper
}

/// Everything either surface can ask of the app.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    Style(Style),
    Mark(MarkChoice),
    Colour(ColorKind),
    Columns(u32),
    Dial(Dial, f32),
    Switch(Switch, bool),
    Duo(Duo, [u8; 3]),
    ShowAdvanced(bool),
    Reset,
    Format(ExportKind),
    Export,
    CopyText,
    CopyImage,
}

impl App {
    /// Applies one command. Choices the current settings do not offer (a
    /// mark or palette under Ink, a dial Adjust is not showing) are ignored,
    /// and numbers are held to the range the control allows.
    pub(crate) fn run(&mut self, command: Command, ctx: &eframe::egui::Context) {
        let before = self.settings;
        let offers = |s: &Settings, item: Tune| Adjust::of(s).offers(item);
        match command {
            Command::Style(style) => self.apply_style(style),
            Command::Mark(mark) if chooses_mark_and_colour(&self.settings) => mark.apply(&mut self.settings),
            Command::Colour(kind) if chooses_mark_and_colour(&self.settings) => self.settings.color_kind = kind,
            Command::Columns(cols) => self.settings.cols = cols.clamp(*COLUMNS.start(), *COLUMNS.end()),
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
            Command::Format(kind) if FORMATS.contains(&kind) => self.format = kind,
            Command::Export => self.export(ctx),
            Command::CopyText => self.copy_txt(ctx),
            Command::CopyImage => self.copy_image(ctx),
            _ => {}
        }
        if self.settings != before {
            self.dirty = true;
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

/// What a file of this kind will measure: pixels for images, the grid for
/// text and vectors.
pub fn output_size(kind: ExportKind, cols: u32, rows: u32, mark: Mark) -> String {
    match kind {
        ExportKind::Png | ExportKind::Jpeg | ExportKind::Webp => {
            let (w, h) = io::output_px(cols, rows, mark);
            format!("{w} × {h} px")
        }
        ExportKind::Txt | ExportKind::Ansi | ExportKind::Html => format!("{cols} × {rows} characters"),
        ExportKind::Svg => format!("{cols} × {rows} cells, vector"),
    }
}

/// The same measure in the few characters the Export button has room for.
pub fn output_short(kind: ExportKind, cols: u32, rows: u32, mark: Mark) -> String {
    match kind {
        ExportKind::Png | ExportKind::Jpeg | ExportKind::Webp => {
            let (w, h) = io::output_px(cols, rows, mark);
            format!("{w}×{h}")
        }
        ExportKind::Txt | ExportKind::Ansi | ExportKind::Html => format!("{cols}×{rows} chars"),
        ExportKind::Svg => format!("{cols}×{rows} cells"),
    }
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
    /// None while the style has no marks or palettes to choose (Ink).
    pub mark: Option<usize>,
    pub colour: Option<usize>,
    pub settings: Settings,
    pub adjust: Adjust,
    /// Advanced controls tuned away from the style, so a collapsed section
    /// still says it holds changes.
    pub advanced_changed: usize,
    pub advanced_open: bool,
    pub has_still: bool,
    pub format: ExportKind,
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
        let choosing = chooses_mark_and_colour(&s);
        let has_still = app.source.is_some() && !app.grid.cells.is_empty();
        let custom = app.style.is_custom(&s);
        let adjust = Adjust::of(&s);
        let base = app.style.settings(s.cols);
        let advanced_changed = adjust.advanced.iter().filter(|t| t.value(&s) != t.value(&base)).count();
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
            Some(label @ ("Opening…" | "Decoding…" | "Fetching…")) => label,
            _ if app.source.is_none() => "Choose image",
            _ => "Replace",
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
            mark: choosing.then(|| MarkChoice::ALL.iter().position(|m| *m == MarkChoice::of(&s)).unwrap_or(0)),
            colour: choosing.then(|| COLOURS.iter().position(|k| *k == s.color_kind).unwrap_or(0)),
            settings: s,
            adjust,
            advanced_changed,
            advanced_open: app.advanced_open,
            has_still,
            format: app.format,
            output: has_still.then(|| output_size(app.format, app.grid.cols, app.grid.rows, s.mark)),
            output_short: has_still.then(|| output_short(app.format, app.grid.cols, app.grid.rows, s.mark)),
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
    pub fn can_export(&self) -> bool {
        self.has_still && self.readiness != Readiness::Busy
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
        "style" => Command::Style(*Style::ALL.get(index()?)?),
        "mark" => Command::Mark(*MarkChoice::ALL.get(index()?)?),
        "colour" => Command::Colour(*COLOURS.get(index()?)?),
        "columns" => Command::Columns(value.trim().parse::<f32>().ok().filter(|v| v.is_finite())?.round().max(0.0) as u32),
        "advanced" => Command::ShowAdvanced(flag()?),
        "reset" => Command::Reset,
        "format" => Command::Format(*FORMATS.iter().find(|k| k.ext() == value)?),
        "export" => Command::Export,
        "copy" => match value {
            "text" => Command::CopyText,
            "image" => Command::CopyImage,
            _ => return None,
        },
        key => {
            if let Some(switch) = Switch::ALL.into_iter().find(|s| s.key() == key) {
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
    let formats: String = FORMATS
        .iter()
        .map(|k| {
            format!(
                "<label class=\"ca-seg-item\"><input type=\"radio\" name=\"format\" value=\"{}\"><span>{}</span></label>",
                k.ext(),
                format_short(*k)
            )
        })
        .collect();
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
             <div class=\"ca-seg\">{formats}</div></fieldset>\
           <p class=\"ca-help\" id=\"ca-format-note\">{note}</p>\
           <p class=\"ca-output\" id=\"ca-output\">Load an image to see the output size.</p>\
           <button type=\"button\" class=\"ca-download\" id=\"ca-download\" name=\"export\" disabled>Download PNG</button>\
           <div class=\"ca-copies\"><button type=\"button\" class=\"ca-secondary\" name=\"copy\" value=\"text\" disabled>Copy text</button>\
             <button type=\"button\" class=\"ca-secondary\" name=\"copy\" value=\"image\" disabled>Copy image</button></div>\
           <p class=\"ca-help\" id=\"ca-copy-note\" hidden></p>\
           <p class=\"ca-artifact\" id=\"ca-artifact\" hidden></p>\
           <p class=\"ca-foot\">Files save to your browser's downloads folder.</p>\
         </div>",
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
    let group = |range: std::ops::Range<usize>| -> String { TUNES[range].iter().map(|&t| tune_markup(t)).collect() };
    // Brightness and contrast sit in the strip; the style's own knob goes
    // in its options drawer with the rest of what the style offers.
    let (tone, knob) = (group(TONE.start..TONE.end - 1), group(TONE.end - 1..TONE.end));
    let (palette, advanced) = (group(PALETTE), group(ADVANCED));
    format!(
        "<div class=\"ca-tune\" role=\"group\" aria-label=\"Adjust\">\
           <div class=\"ca-cols\">\
             <label class=\"ca-cols-label\" for=\"ca-columns\">Columns<small>{lo} – {hi}</small></label>\
             <input type=\"range\" id=\"ca-columns\" name=\"columns\" min=\"{lo}\" max=\"{hi}\" step=\"1\" aria-label=\"Columns\">\
             <input type=\"number\" id=\"ca-columns-number\" name=\"columns\" min=\"{lo}\" max=\"{hi}\" step=\"1\" \
               inputmode=\"numeric\" aria-label=\"Columns value\" aria-describedby=\"ca-columns-hint\">\
             <p class=\"ca-hint\" id=\"ca-columns-hint\" aria-live=\"polite\"></p>\
           </div>\
           {tone}\
           <div class=\"ca-edited\" id=\"ca-edited\"><span class=\"ca-dot\" aria-hidden=\"true\"></span>\
             <span id=\"ca-style-state\"></span>\
             <button type=\"button\" class=\"ca-link\" id=\"ca-reset\" name=\"reset\" aria-disabled=\"true\">Reset</button></div>\
           <button type=\"button\" class=\"ca-more\" popovertarget=\"ca-options\">\
             <span id=\"ca-options-label\">Options</span><span class=\"ca-chev\" aria-hidden=\"true\"></span></button>\
         </div>\
         <div class=\"ca-drawer ca-options\" id=\"ca-options\" popover aria-labelledby=\"ca-options-title\">\
           <h2 class=\"ca-drawer-head\" id=\"ca-options-title\">Options</h2>\
           <p class=\"ca-help\" id=\"ca-style-note\"></p>\
           {knob}\
           <fieldset class=\"ca-group\" data-when=\"choosing\"><legend>Mark</legend>\
             <div class=\"ca-seg\">{marks}</div></fieldset>\
           <fieldset class=\"ca-group\" data-when=\"choosing\"><legend>Palette</legend>\
             <div class=\"ca-seg ca-wrap\">{colours}</div></fieldset>\
           {palette}\
           <details class=\"ca-advanced\" id=\"ca-advanced\"><summary>Advanced<span id=\"ca-advanced-changed\"></span></summary>\
             <div>{advanced}</div></details>\
         </div>\
         <fieldset class=\"ca-dock\"><legend class=\"ca-sr\">Style</legend>{styles}</fieldset>\
         <div class=\"ca-toast\" id=\"ca-toast\" hidden><span class=\"ca-toast-mark\" aria-hidden=\"true\"></span>\
           <p id=\"ca-toast-text\"></p>\
           <button type=\"button\" class=\"ca-toast-close\" data-dismiss aria-label=\"Dismiss\">×</button></div>",
        lo = COLUMNS.start(),
        hi = COLUMNS.end(),
        marks = radio_options("mark", MarkChoice::ALL.map(MarkChoice::name)),
        colours = radio_options("colour", COLOURS.map(ColorKind::name)),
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
        for (name, count) in [("style", Style::ALL.len()), ("mark", 3), ("colour", COLOURS.len())] {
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
        Look::InkPaper.apply(&mut app.settings);
        let ink = app.settings;
        post(&mut app, &ctx, "mark", "2");
        post(&mut app, &ctx, "colour", "0");
        post(&mut app, &ctx, "texture", "0.1");
        post(&mut app, &ctx, "shift", "0.3");
        assert!(app.settings == ink, "Ink has no mark, palette, texture or spectrum to change");
        let view = View::of(&app);
        assert_eq!((view.mark, view.colour), (None, None));
        assert!(view.adjust.palette.contains(&Tune::Duo(Duo::Paper)));

        post(&mut app, &ctx, "knob", "1.5");
        assert_eq!(app.settings.ink_density, 1.5, "the knob moves the look's own field");
        post(&mut app, &ctx, "knob", "99");
        assert_eq!(app.settings.ink_density, *Look::InkPaper.knob().1.end(), "clamped as the slider is");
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
        assert_eq!(keys(&colour.tone), ["brightness", "contrast", "knob"]);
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
        assert_eq!(ready.output.as_deref(), Some(output_size(ExportKind::Png, app.grid.cols, app.grid.rows, Mark::Cells).as_str()));
        let (w, h) = io::output_px(app.grid.cols, app.grid.rows, Mark::Cells);
        assert_eq!(ready.output_short, Some(format!("{w}×{h}")));
        post(&mut app, &ctx, "format", "txt");
        let text = View::of(&app);
        assert_eq!(text.output, Some(format!("{} × {} characters", app.grid.cols, app.grid.rows)));
        assert_eq!(text.output_short, Some(format!("{}×{} chars", app.grid.cols, app.grid.rows)));
    }

    #[test]
    fn output_size_matches_what_export_writes() {
        let (mut app, ctx) = loaded();
        for (style, cols) in [(Style::Colour, 150), (Style::AmberCrt, 137), (Style::Newsprint, 333), (Style::Colour, 700), (Style::Colour, 16)] {
            post(&mut app, &ctx, "style", &style_index(style));
            post(&mut app, &ctx, "columns", &cols.to_string());
            let png = io::encode(ExportKind::Png, app.grid.cols, app.grid.rows, &app.grid.cells, app.settings.mark).unwrap();
            let (w, h) = image::load_from_memory(&png).unwrap().into_rgba8().dimensions();
            assert_eq!(output_size(ExportKind::Png, app.grid.cols, app.grid.rows, app.settings.mark), format!("{w} × {h} px"), "{} at {cols}", style.name());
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
            assert!(!format_note(kind).to_lowercase().contains("transparen"), "mosaics are opaque");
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

    /// What export writes now, and what a fresh conversion of the still at
    /// the current settings would write.
    fn exported_and_fresh(app: &App) -> (Vec<u8>, Vec<u8>) {
        let (cols, rows, cells, mark) = app.export_grid(ExportKind::Png);
        let shown = io::encode(ExportKind::Png, cols, rows, &cells, mark).unwrap();
        let (cols, rows, cells) = crate::ascii::convert(app.source.as_ref().unwrap(), &app.settings);
        (shown, io::encode(ExportKind::Png, cols, rows, &cells, app.settings.mark).unwrap())
    }

    /// Settings seen on this still and the cells each produced.
    type Seen = Vec<(Settings, std::sync::Arc<Vec<crate::ascii::Cell>>)>;

    /// Checks the result just shown: it exports what a fresh conversion
    /// would, and it is the earlier result exactly when these settings were
    /// seen before. Returns whether it was a revisit.
    fn check(app: &App, seen: &mut Seen, step: &str) -> bool {
        let (shown, fresh) = exported_and_fresh(app);
        assert!(shown == fresh, "{step}: export differs from a fresh conversion");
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
                let (shown, fresh) = exported_and_fresh(&app);
                assert!(shown == fresh, "{} step {i} at budget {budget}", style.name());
                assert!(app.recent.bytes() <= budget, "{} kept at budget {budget}", app.recent.bytes());
            }
        }
    }
}
