//! The page's semantic controls. The canvas sidebar is painted pixels, which
//! keyboards, screen readers and browser agents cannot find, so the web build
//! also offers the same choices as real form controls. Both surfaces send
//! commands to the one `App` and read it back through `View`; nothing here
//! keeps state of its own.

use std::ops::RangeInclusive;

use crate::ascii::{ColorKind, Look, Mark, Preset, Settings};
use crate::io::ExportKind;
use crate::{reset_tuning, App, COLOURS};

#[cfg(target_arch = "wasm32")]
pub mod web;

pub const COLUMNS: RangeInclusive<u32> = 16..=400;

/// Save formats in the order both surfaces list them.
pub const SAVES: [ExportKind; 6] = [
    ExportKind::Png,
    ExportKind::Svg,
    ExportKind::Txt,
    ExportKind::Jpeg,
    ExportKind::Webp,
    ExportKind::Ansi,
];

/// Mark plus the Cells shading switch, as the three chips present them.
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

/// A numeric tuning control. Which settings field it moves can depend on the look.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dial {
    Knob,
    Texture,
    Shift,
    Range,
    Mix,
    Strength,
    Brightness,
    Contrast,
    Gamma,
}

impl Dial {
    const ALL: [Dial; 9] = [
        Dial::Knob,
        Dial::Texture,
        Dial::Shift,
        Dial::Range,
        Dial::Mix,
        Dial::Strength,
        Dial::Brightness,
        Dial::Contrast,
        Dial::Gamma,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Knob => "knob",
            Self::Texture => "texture",
            Self::Shift => "shift",
            Self::Range => "range",
            Self::Mix => "mix",
            Self::Strength => "strength",
            Self::Brightness => "brightness",
            Self::Contrast => "contrast",
            Self::Gamma => "gamma",
        }
    }

    pub fn label(self, look: Look) -> &'static str {
        match self {
            Self::Knob => look.knob().0,
            Self::Texture => "texture",
            Self::Shift => "shift",
            Self::Range => "range",
            Self::Mix => "image mix",
            Self::Strength => "strength",
            Self::Brightness => "brightness",
            Self::Contrast => "contrast",
            Self::Gamma => "gamma",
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
    Invert,
    AutoLevels,
}

impl Switch {
    fn key(self) -> &'static str {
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
            Self::Invert => "Swaps which image tones receive dense marks and palette colours.",
            Self::AutoLevels => {
                "Spreads the image's sampled tones while ignoring isolated extremes. Flat images stay unchanged."
            }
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

#[derive(Clone, PartialEq, Debug)]
pub struct TuneGroup {
    pub heading: &'static str,
    pub items: Vec<Tune>,
}

/// What Tune offers for these settings, in order: the look's own controls,
/// the palette's when it has any, then the image. Both surfaces draw this list.
pub fn tuning(s: &Settings) -> Vec<TuneGroup> {
    let mut look = vec![Tune::Dial(Dial::Knob)];
    if s.look == Look::Visor {
        look.push(Tune::Dial(Dial::Texture));
    }
    look.push(Tune::Switch(Switch::Invert));
    let mut groups = vec![TuneGroup { heading: s.look.name(), items: look }];
    let palette = match s.color_kind {
        ColorKind::Visor => vec![Tune::Dial(Dial::Shift), Tune::Dial(Dial::Range), Tune::Dial(Dial::Mix)],
        ColorKind::Cream | ColorKind::Teal | ColorKind::Coral => vec![Tune::Dial(Dial::Strength)],
        ColorKind::Duo => vec![Tune::Duo(Duo::Ink), Tune::Duo(Duo::Paper)],
        _ => Vec::new(),
    };
    if !palette.is_empty() {
        groups.push(TuneGroup { heading: s.color_kind.name(), items: palette });
    }
    groups.push(TuneGroup {
        heading: "Image",
        items: vec![
            Tune::Switch(Switch::AutoLevels),
            Tune::Dial(Dial::Brightness),
            Tune::Dial(Dial::Contrast),
            Tune::Dial(Dial::Gamma),
        ],
    });
    groups
}

fn offers(s: &Settings, item: Tune) -> bool {
    tuning(s).iter().any(|g| g.items.contains(&item))
}

/// Everything either surface can ask of the app.
#[derive(Clone, Copy, PartialEq)]
pub enum Command {
    Preset(Preset),
    Look(Look),
    Mark(MarkChoice),
    Colour(ColorKind),
    Columns(u32),
    ShowTuning(bool),
    Dial(Dial, f32),
    Switch(Switch, bool),
    Duo(Duo, [u8; 3]),
    ResetTuning,
    Save(ExportKind),
    CopyText,
    CopyImage,
}

impl App {
    /// Applies one command. Choices the current look does not offer (a mark
    /// or palette under Ink, a dial Tune is not showing) are ignored, and
    /// numbers are held to the range the canvas dial allows.
    pub(crate) fn run(&mut self, command: Command, ctx: &eframe::egui::Context) {
        let before = self.settings;
        match command {
            Command::Preset(preset) => self.apply_preset(preset),
            Command::Look(look) => self.apply_look(look),
            Command::Mark(mark) if self.look != Look::InkPaper => {
                mark.apply(&mut self.settings);
                // Look cards are drawn in the current mark.
                self.thumbs = None;
            }
            Command::Colour(kind) if self.look != Look::InkPaper => self.settings.color_kind = kind,
            Command::Columns(cols) => self.settings.cols = cols.clamp(*COLUMNS.start(), *COLUMNS.end()),
            Command::ShowTuning(open) => self.tune_open = open,
            Command::Dial(dial, v) if offers(&self.settings, Tune::Dial(dial)) && v.is_finite() => {
                let range = dial.range(self.look);
                *dial.value(&mut self.settings) = v.clamp(*range.start(), *range.end());
            }
            Command::Switch(switch, on) if offers(&self.settings, Tune::Switch(switch)) => {
                *switch.value(&mut self.settings) = on;
            }
            Command::Duo(side, rgb) if offers(&self.settings, Tune::Duo(side)) => *side.value(&mut self.settings) = rgb,
            Command::ResetTuning => reset_tuning(&mut self.settings),
            Command::Save(kind) => self.save_export(kind),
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

/// Pixel size for raster formats, the grid for text, then the file size.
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

/// Where the still is, which agents and assistive tech wait on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Readiness {
    Empty,
    Busy,
    Ready,
    Error,
}

/// The app as the semantic controls show it.
#[derive(Clone, PartialEq)]
pub struct View {
    pub readiness: Readiness,
    pub status: String,
    pub notice: String,
    pub open_label: &'static str,
    pub preset: Option<usize>,
    pub look: usize,
    /// None while the look has no marks or palettes to choose (Ink).
    pub mark: Option<usize>,
    pub colour: Option<usize>,
    pub settings: Settings,
    pub tuning: Vec<TuneGroup>,
    pub tuning_open: bool,
    pub has_still: bool,
    pub export: Option<Export>,
}

impl View {
    pub fn of(app: &App) -> Self {
        let s = app.settings;
        let choosing = app.look != Look::InkPaper;
        let has_still = app.source.is_some() && !app.grid.is_empty();
        let (readiness, status) = if let Some(busy) = app.busy {
            (Readiness::Busy, busy.to_string())
        } else if let Some(err) = &app.error {
            (Readiness::Error, err.clone())
        } else if !has_still {
            (Readiness::Empty, "No still loaded".to_string())
        } else {
            let mut parts = vec![
                app.source_name.clone(),
                format!("{} × {} cells", app.cols, app.rows),
                app.look.name().to_string(),
            ];
            if choosing {
                parts.push(MarkChoice::of(&s).name().to_string());
                parts.push(s.color_kind.name().to_string());
            }
            (Readiness::Ready, parts.join(" · "))
        };
        let open_label = match app.busy {
            Some(label @ ("Opening…" | "Decoding…" | "Fetching…")) => label,
            _ if app.source.is_none() => "Choose still",
            _ => "Change still",
        };
        Self {
            readiness,
            status,
            notice: if app.error.is_none() { app.notice.clone().unwrap_or_default() } else { String::new() },
            open_label,
            preset: Preset::matching(&s).and_then(|p| Preset::ALL.iter().position(|q| *q == p)),
            look: Look::ALL.iter().position(|l| *l == app.look).unwrap_or(0),
            mark: choosing.then(|| MarkChoice::ALL.iter().position(|m| *m == MarkChoice::of(&s)).unwrap_or(0)),
            colour: choosing.then(|| COLOURS.iter().position(|k| *k == s.color_kind).unwrap_or(0)),
            settings: s,
            tuning: tuning(&s),
            tuning_open: app.tune_open,
            has_still,
            export: app.last_export.clone(),
        }
    }
}

/// Turns a control's name and value back into a command. Choice values are
/// indexes into the registries the markup was built from.
pub fn parse(name: &str, value: &str) -> Option<Command> {
    let index = || value.parse::<usize>().ok();
    let command = match name {
        "preset" => Command::Preset(*Preset::ALL.get(index()?)?),
        "look" => Command::Look(*Look::ALL.get(index()?)?),
        "mark" => Command::Mark(*MarkChoice::ALL.get(index()?)?),
        "colour" => Command::Colour(*COLOURS.get(index()?)?),
        "columns" => Command::Columns(value.trim().parse::<f32>().ok().filter(|v| v.is_finite())?.round().max(0.0) as u32),
        "tuning" => Command::ShowTuning(value == "true"),
        "reset" => Command::ResetTuning,
        "save" => Command::Save(*SAVES.iter().find(|k| k.ext() == value)?),
        "copy" => match value {
            "text" => Command::CopyText,
            "image" => Command::CopyImage,
            _ => return None,
        },
        "invert" => Command::Switch(Switch::Invert, value == "true"),
        "auto-levels" => Command::Switch(Switch::AutoLevels, value == "true"),
        "ink" | "paper" => {
            let side = if name == "ink" { Duo::Ink } else { Duo::Paper };
            Command::Duo(side, parse_hex(value)?)
        }
        dial => {
            let dial = *Dial::ALL.iter().find(|d| d.key() == dial)?;
            Command::Dial(dial, value.trim().parse::<f32>().ok()?)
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

/// The control name a tuning item posts under.
pub fn tune_name(item: Tune) -> &'static str {
    match item {
        Tune::Dial(d) => d.key(),
        Tune::Switch(s) => s.key(),
        Tune::Duo(Duo::Ink) => "ink",
        Tune::Duo(Duo::Paper) => "paper",
    }
}

/// The value a tuning control shows for these settings.
pub fn tune_value(item: Tune, s: &Settings) -> String {
    let mut s = *s;
    match item {
        Tune::Dial(d) => format!("{:.2}", d.value(&mut s)),
        Tune::Switch(sw) => sw.value(&mut s).to_string(),
        Tune::Duo(side) => hex(*side.value(&mut s)),
    }
}

fn radios(name: &str, legend: &str, labels: impl IntoIterator<Item = &'static str>, extra: &str) -> String {
    let options: String = labels
        .into_iter()
        .enumerate()
        .map(|(i, label)| {
            format!(
                "<label class=\"ca-option\"><input type=\"radio\" name=\"{name}\" value=\"{i}\"><span>{}</span></label>",
                escape(label)
            )
        })
        .collect();
    format!("<fieldset class=\"ca-group\"{extra}><legend>{legend}</legend><div class=\"ca-options ca-{name}\">{options}</div></fieldset>")
}

/// The panel's fixed controls, built from the same registries as the canvas.
pub fn markup() -> String {
    let saves: String = SAVES
        .iter()
        .map(|k| {
            format!(
                "<button type=\"button\" class=\"ca-chip\" name=\"save\" value=\"{}\">Save {}</button>",
                k.ext(),
                k.label().to_uppercase()
            )
        })
        .collect();
    [
        "<button type=\"button\" class=\"ca-action\" id=\"ca-open\" name=\"open\">Choose still</button>".to_string(),
        radios("preset", "Preset", Preset::ALL.map(Preset::name), ""),
        radios("look", "Look", Look::ALL.map(Look::name), ""),
        radios("mark", "Mark", MarkChoice::ALL.map(MarkChoice::name), " data-when=\"choosing\""),
        radios("colour", "Colour", COLOURS.map(ColorKind::name), " data-when=\"choosing\""),
        format!(
            "<fieldset class=\"ca-group\"><legend>Detail</legend><label class=\"ca-field\"><span>Columns</span>\
             <input type=\"number\" name=\"columns\" min=\"{}\" max=\"{}\" step=\"1\" inputmode=\"numeric\"></label></fieldset>",
            COLUMNS.start(),
            COLUMNS.end()
        ),
        "<details class=\"ca-group\" id=\"ca-tune\"><summary>Tuning</summary><div id=\"ca-tuning\"></div>\
         <button type=\"button\" class=\"ca-chip ca-wide\" name=\"reset\">Reset tuning</button></details>"
            .to_string(),
        format!(
            "<fieldset class=\"ca-group\" id=\"ca-save\" disabled><legend>Save</legend><div class=\"ca-options ca-saves\">{saves}</div>\
             <div class=\"ca-options ca-copies\"><button type=\"button\" class=\"ca-chip\" name=\"copy\" value=\"text\">Copy text</button>\
             <button type=\"button\" class=\"ca-chip\" name=\"copy\" value=\"image\">Copy image</button></div></fieldset>\
             <p class=\"ca-artifact\" id=\"ca-artifact\" hidden></p>"
        ),
    ]
    .concat()
}

/// The Tune controls for these settings; rebuilt only when the list changes.
pub fn tuning_markup(groups: &[TuneGroup], s: &Settings) -> String {
    groups
        .iter()
        .map(|group| {
            let items: String = group
                .items
                .iter()
                .map(|&item| {
                    let (name, value) = (tune_name(item), tune_value(item, s));
                    match item {
                        Tune::Dial(d) => {
                            let range = d.range(s.look);
                            format!(
                                "<label class=\"ca-field\"><span>{}</span><input type=\"number\" name=\"{name}\" \
                                 min=\"{:.2}\" max=\"{:.2}\" step=\"0.05\" value=\"{value}\"></label>",
                                d.label(s.look),
                                range.start(),
                                range.end()
                            )
                        }
                        Tune::Switch(sw) => format!(
                            "<label class=\"ca-switch\" title=\"{}\"><input type=\"checkbox\" name=\"{name}\"{}><span>{}</span></label>",
                            escape(sw.help()),
                            if value == "true" { " checked" } else { "" },
                            sw.label()
                        ),
                        Tune::Duo(side) => format!(
                            "<label class=\"ca-field\"><span>{}</span><input type=\"color\" name=\"{name}\" value=\"{value}\"></label>",
                            side.label()
                        ),
                    }
                })
                .collect();
            format!("<fieldset class=\"ca-sub\"><legend>{}</legend>{items}</fieldset>", escape(group.heading))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::first_look;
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
        if app.dirty {
            app.rebuild();
        }
    }

    #[test]
    fn panel_lists_every_registered_choice_and_nothing_retired() {
        let html = markup();
        for name in Look::ALL.map(Look::name).into_iter().chain(Preset::ALL.map(Preset::name)).chain(COLOURS.map(ColorKind::name)) {
            assert!(html.contains(&format!("<span>{name}</span>")), "{name} missing");
        }
        assert!(!html.to_lowercase().contains("blueprint"));
        assert_eq!(html.matches("name=\"look\"").count(), Look::ALL.len());
        assert_eq!(html.matches("name=\"save\"").count(), SAVES.len());
        // Every control the markup offers parses back to a command.
        for (name, count) in [("preset", Preset::ALL.len()), ("look", Look::ALL.len()), ("mark", 3), ("colour", COLOURS.len())] {
            for i in 0..count {
                assert!(parse(name, &i.to_string()).is_some(), "{name} {i}");
            }
            assert!(parse(name, &count.to_string()).is_none(), "{name} past the end");
        }
        for kind in SAVES {
            assert!(parse("save", kind.ext()) == Some(Command::Save(kind)));
        }
    }

    #[test]
    fn panel_commands_land_in_the_same_state_as_the_canvas_paths() {
        let (mut a, ctx) = loaded();
        let (mut b, _) = loaded();
        post(&mut a, &ctx, "look", "2");
        b.apply_look(Look::ALL[2]);
        b.rebuild();
        assert!(a.settings == b.settings && a.look == Look::Crt);

        post(&mut a, &ctx, "mark", "1");
        assert!(a.settings.mark == Mark::Cells && a.settings.shade_cells);
        post(&mut a, &ctx, "colour", &COLOURS.iter().position(|k| *k == ColorKind::Teal).unwrap().to_string());
        assert!(a.settings.color_kind == ColorKind::Teal);

        post(&mut a, &ctx, "columns", "120");
        assert_eq!((a.settings.cols, a.cols), (120, 120), "the grid is rebuilt at the new detail");
        post(&mut a, &ctx, "columns", "9000");
        assert_eq!(a.settings.cols, *COLUMNS.end());
        post(&mut a, &ctx, "columns", "2");
        assert_eq!(a.settings.cols, *COLUMNS.start());

        let terminal = Preset::ALL.iter().position(|p| *p == Preset::Terminal).unwrap();
        post(&mut a, &ctx, "preset", &terminal.to_string());
        assert!(a.settings == Preset::Terminal.settings());
        assert_eq!(View::of(&a).preset, Some(terminal));
        post(&mut a, &ctx, "invert", "true");
        assert!(a.settings.invert);
        assert_eq!(View::of(&a).preset, None, "a tweak clears the preset, as on the canvas");
    }

    #[test]
    fn controls_the_look_does_not_offer_are_ignored_and_hidden() {
        let (mut app, ctx) = loaded();
        post(&mut app, &ctx, "look", &Look::ALL.iter().position(|l| *l == Look::InkPaper).unwrap().to_string());
        let ink = app.settings;
        post(&mut app, &ctx, "mark", "2");
        post(&mut app, &ctx, "colour", "0");
        post(&mut app, &ctx, "texture", "0.1");
        assert!(app.settings == ink, "Ink has no mark, palette or texture to change");
        let view = View::of(&app);
        assert_eq!((view.mark, view.colour), (None, None));
        assert!(!view.status.contains("Duo"), "status names only what can be chosen");

        post(&mut app, &ctx, "knob", "1.5");
        assert_eq!(app.settings.ink_density, 1.5, "the knob moves the look's own field");
        post(&mut app, &ctx, "knob", "99");
        assert_eq!(app.settings.ink_density, *Look::InkPaper.knob().1.end());
    }

    #[test]
    fn tuning_follows_look_and_palette_on_both_surfaces() {
        let mut s = Settings::default();
        let names = |s: &Settings| tuning(s).iter().flat_map(|g| g.items.iter().map(|i| tune_name(*i))).collect::<Vec<_>>();
        assert_eq!(names(&s), ["knob", "texture", "invert", "shift", "range", "mix", "auto-levels", "brightness", "contrast", "gamma"]);
        Look::Crt.apply(&mut s);
        assert_eq!(names(&s), ["knob", "invert", "auto-levels", "brightness", "contrast", "gamma"]);
        s.color_kind = ColorKind::Duo;
        assert!(names(&s).contains(&"ink") && names(&s).contains(&"paper"));
        let html = tuning_markup(&tuning(&s), &s);
        assert!(html.contains("<span>glow</span>") && html.contains("type=\"color\" name=\"ink\""));
        assert!(!html.contains("texture"));
    }

    #[test]
    fn duo_colours_and_reset_round_trip() {
        let (mut app, ctx) = loaded();
        post(&mut app, &ctx, "colour", &COLOURS.iter().position(|k| *k == ColorKind::Duo).unwrap().to_string());
        post(&mut app, &ctx, "paper", "#102030");
        assert_eq!(app.settings.duo_paper, [0x10, 0x20, 0x30]);
        assert_eq!(tune_value(Tune::Duo(Duo::Paper), &app.settings), "#102030");
        assert!(parse("paper", "#12").is_none() && parse("paper", "red").is_none());
        post(&mut app, &ctx, "gamma", "2.0");
        post(&mut app, &ctx, "reset", "");
        assert_eq!(app.settings.tone_gamma, 1.0);
        assert_eq!(app.settings.duo_paper, [0x10, 0x20, 0x30], "reset keeps Duo colours, as on the canvas");
    }

    #[test]
    fn status_reports_readiness_from_empty_to_ready() {
        let mut app = App::blank(true);
        let empty = View::of(&app);
        assert_eq!((empty.readiness, empty.status.as_str(), empty.open_label), (Readiness::Empty, "No still loaded", "Choose still"));
        assert!(!empty.has_still);
        app.busy = Some("Decoding…");
        assert_eq!(View::of(&app).readiness, Readiness::Busy);
        assert_eq!(View::of(&app).open_label, "Decoding…");
        app.busy = None;
        let (app, _) = loaded();
        let ready = View::of(&app);
        assert_eq!(ready.readiness, Readiness::Ready);
        assert_eq!(ready.open_label, "Change still");
        let lead = first_look::lead();
        assert!(ready.status.starts_with(&format!("photo.jpg · {} × {} cells · Blocks · Shaded", lead.cols, app.rows)), "{}", ready.status);
        assert!(ready.has_still && ready.look == 1);
    }

    #[test]
    fn export_description_reads_the_encoded_file() {
        let (app, _) = loaded();
        let png = crate::io::encode(ExportKind::Png, app.cols, app.rows, &app.grid, app.settings.mark).unwrap();
        let (w, h) = image::load_from_memory(&png).unwrap().into_rgba8().dimensions();
        assert!(describe(ExportKind::Png, &png, app.cols, app.rows).starts_with(&format!("{w} × {h} px, ")));
        assert_eq!(describe(ExportKind::Txt, &[0; 10], 4, 3), "4 × 3 characters, 10 B");
        assert_eq!(describe(ExportKind::Svg, &[0; 2048], 4, 3), "4 × 3 cells, vector, 2 KB");
    }

    #[test]
    fn file_names_are_escaped() {
        assert_eq!(escape("<a href=\"x\">&"), "&lt;a href=&quot;x&quot;&gt;&amp;");
    }
}
