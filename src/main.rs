#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ascii;
mod edits;
mod inspection;
mod transit;
#[cfg(target_arch = "wasm32")]
mod studio;
mod design_system;
mod inbox;
mod io;
mod panel;
mod results;
mod specimen;
mod style;

use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::thread;

use ascii::{Cell, ColorKind, Mark, Settings};
use style::Style;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{JsCast, JsValue};
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use eframe::emath::Align;
use image::RgbaImage;

use design_system::color::{
    ACCENT as TEAL, ERROR as CORAL, SURFACE as GROUND, SURFACE_RAISED as CHARCOAL,
    TEXT as CREAM, TEXT_SUBTLE as SAGE, VALUE as AMBER,
};
use design_system::size::ACTION_HEIGHT as HIT;
use design_system::space;
#[cfg(not(target_arch = "wasm32"))]
const OPEN_FILTERS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff", "svg",
];

#[allow(dead_code)]
enum Job {
    Loaded { name: String, img: RgbaImage },
    Failed(String),
    Idle,
    Saved(String),
    /// The clipboard accepted a copy. The web build sends it once the
    /// browser's write resolves, never before.
    Copied(panel::Copied),
    Busy(&'static str),
    /// A choice made on the page's semantic controls.
    Command(panel::Command),
    #[cfg(target_arch = "wasm32")]
    Studio(Style, Settings, String, Option<(String, RgbaImage)>),
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 680.0])
            .with_min_inner_size([720.0, 480.0])
            .with_title("Cosmic Archive - Ascii"),
        ..Default::default()
    };
    eframe::run_native(
        "Cosmic Archive - Ascii",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    console_error_panic_hook::set_once();
    if web_sys::window().is_none() { return; }
    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window()
            .expect("window")
            .document()
            .expect("document");
        let canvas = document
            .get_element_by_id("the_canvas_id")
            .expect("the_canvas_id")
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .expect("canvas");
        eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(App::new(cc)))),
            )
            .await
            .expect("web start");
    });
}

/// Thumbnails sample this many columns, whatever the detail setting.
/// Look and preset cards render the fixed specimen at this width, coarse
/// enough that each mark stays legible at card size.
const THUMB_COLS: u32 = 22;
/// Characters need more room than cells to read as characters, so their
/// cards use fewer columns and clear `MIN_THUMB_GLYPH_W` on every card.
const THUMB_CHAR_COLS: u32 = 16;

fn thumb_cols(mark: Mark) -> u32 {
    if mark == Mark::Chars { THUMB_CHAR_COLS } else { THUMB_COLS }
}

/// Glyphs narrower than this blur into the ground, so a thumbnail that small
/// shows each cell's colour instead.
const MIN_THUMB_GLYPH_W: f32 = 3.0;

/// Cards are a few hundred points across, so a card's texture stays
/// sharp on a 2x screen at this side without an export-sized upload.
const THUMB_TEXTURE_SIDE: usize = 1024;

#[derive(Clone)]
struct Thumb {
    cols: u32,
    rows: u32,
    mark: Mark,
    grid: Vec<Cell>,
    /// One texel per cell, uploaded once instead of hundreds of rects per frame.
    mosaic: egui::TextureHandle,
}

impl Thumb {
    fn new(ctx: &egui::Context, samples: &ascii::Samples, s: &Settings) -> Self {
        let (cols, rows, grid) = ascii::convert_samples(samples, s);
        let mosaic = mosaic_texture(ctx, "thumb", cols, rows, &grid, THUMB_TEXTURE_SIDE);
        Self { cols, rows, mark: s.mark, grid, mosaic }
    }

    /// Fills `rect` at the still's own proportions, cropping at most half of
    /// either side, so a portrait in a wide card keeps its face instead of a
    /// sliver; whatever it cannot fill shows the mosaic's ground.
    fn paint(&self, ui: &egui::Ui, rect: Rect) {
        let aspect = self.cols as f32 * self.mark.aspect() / self.rows.max(1) as f32;
        let (cover_h, contain_h) = (rect.height().max(rect.width() / aspect), rect.height().min(rect.width() / aspect));
        let h = cover_h.min(contain_h * 2.0);
        let cover = Rect::from_center_size(rect.center(), Vec2::new(h * aspect, h));
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, GROUND);
        if self.mark == Mark::Chars && cover.width() / self.cols as f32 >= MIN_THUMB_GLYPH_W {
            // Rebuilt every frame (thumbnails are small), so atlas UVs stay fresh.
            painter.add(glyph_mesh(ui, cover, self.cols, self.rows, &self.grid));
        } else {
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            painter.image(self.mosaic.id(), cover, uv, Color32::WHITE);
        }
    }
}

struct App {
    recipes: [Option<Settings>; Style::ALL.len()],
    edits: edits::Edits,
    inspection: inspection::Inspection,
    demo: bool,
    settings: Settings,
    /// The chosen style. Tuning keeps it chosen and marks it custom.
    style: Style,
    advanced_open: bool,
    /// The format Export writes.
    format: io::ExportKind,
    side: u32,
    transparent: bool,
    /// Web export encodes on the frame after the click, so Exporting… shows.
    pending_export: bool,
    source: Option<Arc<RgbaImage>>,
    source_name: String,
    /// The result on screen, which exports write.
    grid: results::Converted,
    /// Results shown before this one, for switching back.
    recent: results::Recent,
    dirty: bool,
    transient: bool,
    error: Option<String>,
    reduced_motion: bool,
    motion_checked_at: f64,
    jobs_tx: Sender<Job>,
    jobs_rx: Receiver<Job>,
    busy: Option<&'static str>,
    source_gen: u64,
    /// One per style, in `Style::ALL` order, from the fixed specimen, for
    /// the native style cards. Built once.
    style_thumbs: Option<Arc<Vec<Thumb>>>,
    samples: Option<(u64, u32, Mark, ascii::Samples)>,
    notice: Option<panel::Notice>,
    /// The web build's last saved file, kept downloadable from the panel.
    last_export: Option<panel::Export>,
}

/// The test still every look and preset card shows, built once.
fn specimen() -> &'static RgbaImage {
    static STILL: std::sync::OnceLock<RgbaImage> = std::sync::OnceLock::new();
    STILL.get_or_init(specimen::still)
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx);
        let mut app = Self::blank(reduced_motion(&cc.egui_ctx));
        app.set_source(transit::still(), "Transit.png".into(), &cc.egui_ctx);
        app.demo = true;
        #[cfg(target_arch = "wasm32")]
        {
            install_web_still_hooks(app.jobs_tx.clone(), cc.egui_ctx.clone());
            studio::install(app.jobs_tx.clone(), cc.egui_ctx.clone());
            panel::web::install(app.jobs_tx.clone(), cc.egui_ctx.clone());
        }
        app
    }

    fn blank(reduced_motion: bool) -> Self {
        let (jobs_tx, jobs_rx) = mpsc::channel();
        // Every still opens in the lead unless something was chosen first;
        // a later still keeps whatever is chosen then.
        Self {
            recipes: panel::recipe::load(),
            edits: edits::Edits::default(),
            inspection: inspection::Inspection::default(),
            demo: false,
            settings: Style::lead(),
            style: Style::LEAD,
            advanced_open: false,
            format: io::ExportKind::Png,
            side: 3200,
            transparent: false,
            pending_export: false,
            source: None,
            source_name: String::new(),
            grid: results::Converted::empty(),
            recent: results::Recent::new(results::BUDGET),
            dirty: false,
            transient: false,
            error: None,
            reduced_motion,
            motion_checked_at: 0.0,
            jobs_tx,
            jobs_rx,
            busy: None,
            source_gen: 0,
            style_thumbs: None,
            samples: None,
            notice: None,
            last_export: None,
        }
    }

    fn set_source(&mut self, img: RgbaImage, name: String, _ctx: &egui::Context) {
        self.demo = false;
        self.inspection = inspection::Inspection::default();
        self.edits = edits::Edits::default();
        let working = Arc::new(ascii::working_copy(img));
        #[cfg(target_arch = "wasm32")]
        studio::publish(working.clone());
        self.source = Some(working);
        self.source_name = name;
        self.error = None;
        self.notice = None;
        self.source_gen = self.source_gen.wrapping_add(1);
        self.recent.clear();
        self.dirty = true;
        // The last file came from the previous still, so it is no longer offered.
        if let Some(_previous) = self.last_export.take() {
            #[cfg(target_arch = "wasm32")]
            let _ = web_sys::Url::revoke_object_url(&_previous.url);
        }
    }

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn ensure_style_thumbs(&mut self, ctx: &egui::Context) {
        if self.style_thumbs.is_none() {
            let settings = Style::ALL.map(|style| {
                let s = style.settings(0);
                Settings { cols: thumb_cols(s.mark), ..s }
            });
            self.style_thumbs = Some(Arc::new(fixed_thumbs(ctx, specimen(), settings)));
        }
    }

    /// Shows the result for the current still and settings: the one on
    /// screen, a recent one, or a fresh conversion.
    fn rebuild(&mut self) {
        self.dirty = false;
        let Some(img) = &self.source else { return };
        if self.grid.is_of(self.source_gen, &self.settings) {
            return;
        }
        let next = match self.recent.take(self.source_gen, &self.settings) {
            Some(kept) => kept,
            None => {
                let key = (self.source_gen, ascii::sampling_cols(&self.settings), self.settings.mark);
                if !self.samples.as_ref().is_some_and(|(source, cols, mark, _)| {
                    (*source, *cols, *mark) == key
                }) {
                    self.samples = Some((key.0, key.1, key.2, ascii::sample_image(img, &self.settings)));
                }
                let (_, _, _, samples) = self.samples.as_ref().unwrap();
                let recoloured = (self.grid.source_gen == self.source_gen)
                    .then(|| ascii::recolour(samples, &self.grid.settings, &self.settings, &self.grid.cells))
                    .flatten();
                let (cols, rows, cells) = match recoloured {
                    Some(cells) => (samples.cols, samples.rows, cells),
                    None => ascii::convert_samples(samples, &self.settings),
                };
                results::Converted {
                    source_gen: self.source_gen,
                    settings: self.settings,
                    cols,
                    rows,
                    cells: Arc::new(cells),
                    preview: None,
                }
            }
        };
        let shown = std::mem::replace(&mut self.grid, next);
        if !self.transient && shown.source_gen == self.source_gen {
            self.recent.keep(shown);
        }
        self.transient = self.edits.intermediate();
    }

    fn poll_jobs(&mut self, ctx: &egui::Context) {
        while let Ok(job) = self.jobs_rx.try_recv() {
            match job {
                Job::Loaded { name, img } => {
                    self.set_source(img, name, ctx);
                    self.busy = None;
                }
                Job::Failed(e) => {
                    self.error = Some(e);
                    self.busy = None;
                }
                Job::Idle => {
                    self.busy = None;
                }
                Job::Saved(name) => {
                    self.busy = None;
                    self.notice = Some(panel::Notice::Saved(name));
                    self.error = None;
                }
                Job::Copied(what) => {
                    self.notice = Some(panel::Notice::Copied(what));
                    self.error = None;
                }
                Job::Busy(s) => {
                    self.busy = Some(s);
                    self.error = None;
                }
                #[cfg(target_arch = "wasm32")]
                Job::Studio(style, settings, layout, source) => {
                    if let Some((name, img)) = source {
                        self.set_source(img, name, ctx);
                        self.select(style, settings);
                        self.edits.layout = layout;
                    } else {
                        self.edit(|app| {
                            if app.style != style || app.settings != settings {
                                app.select(style, settings);
                            }
                            app.edits.layout = layout;
                        });
                    }
                }
                Job::Command(command) => self.run(command, ctx),
            }
        }
        if self.busy.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn poll_drops(&mut self, ctx: &egui::Context) {
        if self.busy.is_some() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let mut path: Option<PathBuf> = None;
        let mut bytes: Option<(String, Vec<u8>)> = None;
        ctx.input(|i| {
            for f in &i.raw.dropped_files {
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(p) = &f.path {
                    path = Some(p.clone());
                    break;
                }
                if let Some(b) = &f.bytes {
                    let name = if f.name.is_empty() {
                        "dropped".into()
                    } else {
                        f.name.clone()
                    };
                    bytes = Some((name, b.to_vec()));
                    break;
                }
            }
        });
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(p) = path {
            self.busy = Some("Decoding…");
            spawn_load_path(self.jobs_tx.clone(), p);
            return;
        }
        if let Some((name, b)) = bytes {
            self.busy = Some("Decoding…");
            ctx.request_repaint();
            spawn_load_bytes(self.jobs_tx.clone(), name, b);
        }
    }

    fn open_dialog(&mut self) {
        if self.busy.is_some() {
            return;
        }
        self.error = None;
        // Web: click the hidden <input> in this user-gesture. Do not flash
        // Opening… - that was the janky delay before the picker appeared.
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.busy = Some("Opening…");
        }
        spawn_pick(self.jobs_tx.clone());
    }

    /// Copies the grid as text. The web build reports the copy only once
    /// the browser accepts it, and says why when it does not.
    fn copy_txt(&mut self, ctx: &egui::Context) {
        use panel::Copied;
        if self.grid.cells.is_empty() {
            self.error = Some("Load a still first.".into());
            return;
        }
        if !clipboard_support().text {
            self.error = Some(no_clipboard(Copied::Text));
            return;
        }
        let text = io::to_txt(self.grid.cols, self.grid.rows, &self.grid.cells);
        self.error = None;
        #[cfg(target_arch = "wasm32")]
        {
            self.notice = None;
            web_copy_text(&text, self.jobs_tx.clone(), ctx.clone());
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            ctx.copy_text(text);
            self.notice = Some(panel::Notice::Copied(Copied::Text));
        }
    }

    fn export_grid(&self, _kind: io::ExportKind) -> (u32, u32, Arc<Vec<Cell>>, Mark) {
        (self.grid.cols, self.grid.rows, self.grid.cells.clone(), self.grid.settings.mark)
    }

    fn copy_image(&mut self, ctx: &egui::Context) {
        use panel::Copied;
        if self.grid.cells.is_empty() {
            self.error = Some("Load a still first.".into());
            return;
        }
        if !clipboard_support().image {
            self.error = Some(no_clipboard(Copied::Image));
            return;
        }
        let (cols, rows, grid, mark) = self.export_grid(io::ExportKind::Png);
        #[cfg(target_arch = "wasm32")]
        {
            match io::encode_at(io::ExportKind::Png, cols, rows, &grid, mark, self.side, self.transparent) {
                Ok(bytes) => match web_copy_png(&bytes, self.jobs_tx.clone(), ctx.clone()) {
                    Ok(()) => {
                        self.notice = None;
                        self.error = None;
                    }
                    Err(e) => self.error = Some(e),
                },
                Err(e) => self.error = Some(e),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            match native_copy_image(cols, rows, &grid, mark, self.side, self.transparent) {
                Ok(()) => {
                    self.notice = Some(panel::Notice::Copied(Copied::Image));
                    self.error = None;
                    ctx.request_repaint();
                }
                Err(e) => self.error = Some(e),
            }
        }
    }

    /// Writes the chosen format. Native asks where to save; the web build
    /// encodes on the next frame, after the panel has shown Exporting….
    fn export(&mut self, _ctx: &egui::Context) {
        if self.busy.is_some() {
            return;
        }
        if self.grid.cells.is_empty() {
            self.error = Some("Load a still first.".into());
            return;
        }
        self.error = None;
        self.busy = Some("Exporting…");
        #[cfg(target_arch = "wasm32")]
        {
            self.pending_export = true;
            _ctx.request_repaint();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let kind = self.format;
            let (cols, rows, grid, mark) = self.export_grid(kind);
            spawn_save(self.jobs_tx.clone(), kind, self.export_name(kind), cols, rows, grid, mark, self.side, self.transparent);
        }
    }

    fn export_name(&self, kind: io::ExportKind) -> String {
        let stem = Path::new(&self.source_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("ascii");
        format!("{stem}.{}", kind.ext())
    }

    /// Encodes and hands the browser a pending web export. Native saves on
    /// its own thread, so there is nothing to finish here.
    fn finish_export(&mut self) {
        if !std::mem::take(&mut self.pending_export) {
            return;
        }
        self.busy = None;
        #[cfg(target_arch = "wasm32")]
        {
            let kind = self.format;
            let name = self.export_name(kind);
            let (cols, rows, grid, mark) = self.export_grid(kind);
            let written = io::encode_at(kind, cols, rows, &grid, mark, self.side, self.transparent)
                .and_then(|bytes| web_download(&name, kind.mime(), &bytes).map(|url| (bytes, url)));
            match written {
                Ok((bytes, url)) => {
                    self.notice = Some(panel::Notice::Saved(name.clone()));
                    self.error = None;
                    let detail = panel::describe(kind, &bytes, cols, rows);
                    if let Some(previous) = self.last_export.replace(panel::Export { name, detail, url }) {
                        let _ = web_sys::Url::revoke_object_url(&previous.url);
                    }
                }
                Err(e) => self.error = Some(e),
            }
        }
    }

    /// The native sidebar: the same Style, Adjust and Export registry the
    /// web page builds its form from, painted with egui. Every change goes
    /// through `run`, so both surfaces share one set of rules.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn paint_controls(&mut self, ui: &mut egui::Ui, thumbs: Option<&[Thumb]>, reduced: bool) {
        use panel::{Command, Tune};
        let view = panel::View::of(self);
        let mut commands = Vec::new();
        ui.spacing_mut().item_spacing = Vec2::splat(space::ITEM);
        // Every control here sizes itself, so rows hug their content instead
        // of padding to the theme's 40pt minimum and hiding the rhythm.
        ui.spacing_mut().interact_size.y = 0.0;
        ui.add_space(4.0);
        archive_plate(ui, reduced, &self.source_name, self.grid.cols, self.grid.rows);
        if press_button(ui, view.open_label, reduced).clicked() {
            self.open_dialog();
        }
        if let Some(err) = &self.error {
            ui.label(RichText::new(err).color(CORAL).size(12.0));
        } else if !view.notice.is_empty() {
            ui.label(RichText::new(&view.notice).family(FontFamily::Monospace).color(SAGE).size(12.0));
        }

        let gap = space::ITEM;
        let full = ui.available_width();
        ui.horizontal(|ui| {
            let [undo, redo] = self.edits.available();
            for (label, enabled, command) in [("Undo", undo, Command::Undo), ("Redo", redo, Command::Redo),
                ("Pin", view.has_still, Command::Pin), ("Swap", view.reference.is_some(), Command::Compare)] {
                if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                    commands.push(command);
                }
            }
        });
        if press_button(ui, "Suggest a style", reduced).clicked() {
            commands.push(Command::Suggest);
        }
        section(ui, "Style", view.custom.then_some("Custom"));
        for (r, row) in Style::ALL.chunks(3).enumerate() {
            let w = (full - gap * (row.len() - 1) as f32) / row.len() as f32;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (i, style) in row.iter().enumerate() {
                    let thumb = thumbs.map(|cards| &cards[r * 3 + i]);
                    if style_card(ui, w, style.name(), view.style == *style, thumb, reduced).clicked() {
                        commands.push(Command::Style(*style));
                    }
                }
            });
        }
        help_line(ui, view.style.note());

        section(ui, "Adjust", None);
        // Always in place, so the control does not jump; enabled once tuned.
        ui.add_enabled_ui(view.custom, |ui| {
            let label = format!("Reset to {}", view.style.name());
            if chip(ui, ui.available_width(), &label, false, reduced).clicked() {
                commands.push(Command::Reset);
            }
        });
        let mut cols = self.settings.cols;
        if archive_dial_u32(ui, "Detail", &mut cols, ascii::COLUMNS) {
            commands.push(Command::Columns(cols));
        }
        help_line(ui, "Columns across the still. More columns, finer detail. Kept when you change style.");
        let look = self.settings.look;
        egui::ComboBox::from_id_salt("medium").selected_text(look.medium()).show_ui(ui, |ui| {
            for medium in ascii::Look::ALL {
                if ui.selectable_label(look == medium, medium.medium()).clicked() {
                    commands.push(Command::Medium(medium));
                }
            }
        });
        let tune = |ui: &mut egui::Ui, items: &[Tune], commands: &mut Vec<Command>| {
            let mut s = self.settings;
            let mut duo = Vec::new();
            for item in items {
                match *item {
                    Tune::Dial(dial) => {
                        let value = dial.value(&mut s);
                        if archive_dial_f32(ui, dial.label(look), value, dial.range(look), 2) {
                            commands.push(Command::Dial(dial, *value));
                        }
                        if let Some(help) = dial.help(look) {
                            help_line(ui, help);
                        }
                    }
                    Tune::Switch(switch) => {
                        let on = *switch.value(&mut s);
                        let text = if on { format!("{} on", switch.label()) } else { format!("{} off", switch.label()) };
                        if chip(ui, ui.available_width(), &text, on, reduced).clicked() {
                            commands.push(Command::Switch(switch, !on));
                        }
                        help_line(ui, switch.help());
                    }
                    Tune::Duo(side) => duo.push(side),
                }
            }
            if !duo.is_empty() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    let w = (ui.available_width() - gap) / 2.0;
                    for side in duo {
                        let rgb = side.value(&mut s);
                        if duo_picker(ui, w, side.label(), rgb, reduced) {
                            commands.push(Command::Duo(side, *rgb));
                        }
                    }
                });
            }
        };
        tune(ui, &view.adjust.tone, &mut commands);

        if let (Some(mark), Some(colour)) = (view.mark, view.colour) {
            // Mark and palette refine the style, so they sit apart from the dials.
            ui.add_space(space::CONTROL - space::ITEM);
            subhead(ui, "Mark");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let w = (ui.available_width() - gap * 2.0) / 3.0;
                let symbols = [MarkSymbol::Cells, MarkSymbol::Shaded, MarkSymbol::Chars];
                for (i, (choice, symbol)) in panel::MarkChoice::ALL.into_iter().zip(symbols).enumerate() {
                    if mark_chip(ui, w, choice.name(), symbol, mark == i, reduced).clicked() && mark != i {
                        commands.push(Command::Mark(choice));
                    }
                }
            });
            subhead(ui, &format!("Palette: {}", COLOURS[colour].name()));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let w = (ui.available_width() - 4.0 * (COLOURS.len() as f32 - 1.0)) / COLOURS.len() as f32;
                for (i, kind) in COLOURS.into_iter().enumerate() {
                    if swatch(ui, w, &self.settings, kind, colour == i, reduced).clicked() {
                        commands.push(Command::Colour(kind));
                    }
                }
            });
        }
        // The chosen palette's own controls follow the palette they belong to.
        tune(ui, &view.adjust.palette, &mut commands);

        ui.add_space(space::SUBGROUP);
        let label = match (view.advanced_open, view.advanced_changed) {
            (true, _) => "Hide advanced".to_string(),
            (false, 0) => "Advanced".to_string(),
            (false, n) => format!("Advanced ({n} changed)"),
        };
        if chip(ui, ui.available_width(), &label, view.advanced_open, reduced).clicked() {
            commands.push(Command::ShowAdvanced(!view.advanced_open));
        }
        if view.advanced_open {
            tune(ui, &view.adjust.advanced, &mut commands);
        }

        ui.horizontal(|ui| {
            if ui.button("Save for session").clicked() { commands.push(Command::SaveRecipe); }
            if ui.add_enabled(view.recipe.is_some(), egui::Button::new("Apply recipe")).clicked() {
                commands.push(Command::ApplyRecipe);
            }
        });
        section(ui, "Export", None);
        let mut format = view.format;
        egui::ComboBox::from_id_salt("format")
            .width(ui.available_width())
            .selected_text(panel::format_name(format))
            .show_ui(ui, |ui| {
                for kind in panel::FORMATS {
                    ui.selectable_value(&mut format, kind, panel::format_name(kind));
                }
            });
        if format != view.format {
            commands.push(Command::Format(format));
        }
        if view.image_format() {
            ui.horizontal(|ui| {
                for side in panel::SIDES {
                    if ui.selectable_label(side == self.side, format!("{side} px")).clicked() {
                        commands.push(Command::Size(side));
                    }
                }
            });
            let mut alpha = self.transparent;
            if view.supports_alpha() && ui.checkbox(&mut alpha, "Transparent background").changed() {
                commands.push(Command::Transparent(alpha));
            }
        }
        help_line(ui, panel::format_note(view.format));
        help_line(ui, view.output.as_deref().unwrap_or("Load a still to see the output size."));
        ui.add_enabled_ui(view.can_export(), |ui| {
            let label = if view.exporting { "Exporting…".to_string() } else { format!("Export {}", panel::format_short(view.format)) };
            if press_button(ui, &label, reduced).clicked() {
                commands.push(Command::Export);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let w = (ui.available_width() - gap) / 2.0;
                if chip(ui, w, "Copy text", false, reduced).clicked() {
                    commands.push(Command::CopyText);
                }
                if chip(ui, w, "Copy image", false, reduced).clicked() {
                    commands.push(Command::CopyImage);
                }
            });
        });
        let ctx = ui.ctx().clone();
        for command in commands {
            self.run(command, &ctx);
        }
    }
}

/// Palettes in the order they appear: image colour, then ramps, then custom.
const COLOURS: [ColorKind; 8] = [
    ColorKind::Source,
    ColorKind::Visor,
    ColorKind::Amber,
    ColorKind::Sage,
    ColorKind::Cream,
    ColorKind::Teal,
    ColorKind::Coral,
    ColorKind::Duo,
];

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.finish_export();
        self.poll_jobs(ctx);
        self.poll_drops(ctx);
        // wasm drop-decode is sync, so a second drain picks up Loaded this frame.
        self.poll_jobs(ctx);
        // The OS setting rarely changes; poll it once a second, not every frame.
        let now = ctx.input(|i| i.time);
        if now - self.motion_checked_at > 1.0 {
            self.reduced_motion = reduced_motion(ctx);
            self.motion_checked_at = now;
        }
        if self.dirty {
            self.rebuild();
        }
        let busy = self.busy;
        // The web page draws its controls as a real form beside the canvas,
        // so the canvas there holds only the artwork.
        #[cfg(not(target_arch = "wasm32"))]
        {
            // A native dial emits one edit per frame. Include the release
            // frame so the final value belongs to the same undo step.
            let (pressed, down) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
            if pressed { self.run(panel::Command::Gesture(true), ctx); }
            let reduced = self.reduced_motion;
            self.ensure_style_thumbs(ctx);
            let thumbs = self.style_thumbs.clone();
            let chrome = Frame::new()
                .fill(GROUND)
                .inner_margin(Margin::same(14))
                .stroke(Stroke::NONE);
            let mut paint = |ui: &mut egui::Ui| {
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.paint_controls(ui, thumbs.as_deref().map(Vec::as_slice), reduced));
            };
            if ctx.screen_rect().width() < 760.0 {
                let h = (ctx.screen_rect().height() * 0.50).clamp(260.0, 430.0);
                egui::TopBottomPanel::bottom("controls")
                    .resizable(false)
                    .exact_height(h)
                    .show_separator_line(false)
                    .frame(chrome)
                    .show(ctx, |ui| paint(ui));
            } else {
                egui::SidePanel::right("controls")
                    .resizable(false)
                    .exact_width(320.0)
                    .show_separator_line(false)
                    .frame(chrome)
                    .show(ctx, |ui| paint(ui));
            }
            if !down { self.run(panel::Command::Gesture(false), ctx); }
        }

        // On the web the controls float over the stage, so the artwork keeps
        // clear of them; the stage is a shade darker than the artwork's ground.
        #[cfg(target_arch = "wasm32")]
        let (stage, margin): (Color32, Margin) = (Color32::from_rgb(0x0a, 0x0b, 0x0a), panel::web::insets());
        #[cfg(not(target_arch = "wasm32"))]
        let (stage, margin) = (GROUND, Margin::same(16));
        egui::CentralPanel::default()
            .frame(Frame::new().fill(stage).inner_margin(margin))
            .show(ctx, |ui| {
                let avail = ui.available_rect_before_wrap();
                if self.source.is_none() {
                    let (resp, painter) = ui.allocate_painter(avail.size(), Sense::click());
                    // A dashed drop zone, at most 640 × 360, centred.
                    let zone = egui::Rect::from_center_size(
                        resp.rect.center(),
                        resp.rect.size().min(Vec2::new(640.0, 360.0)),
                    );
                    let dash = Stroke::new(1.0_f32, Color32::from_rgb(0x2b, 0x2e, 0x2a));
                    let corners = [zone.left_top(), zone.right_top(), zone.right_bottom(), zone.left_bottom(), zone.left_top()];
                    painter.extend(egui::Shape::dashed_line(&corners, dash, 4.0, 4.0));
                    let c = zone.center();
                    let (title, sub) = if busy.is_some() {
                        ("Reading image", "decoding in your browser")
                    } else {
                        ("Drop an image to begin", "or click to choose · paste with ⌘V")
                    };
                    painter.text(
                        c - Vec2::new(0.0, 14.0),
                        egui::Align2::CENTER_CENTER,
                        title,
                        FontId::monospace(18.0),
                        Color32::from_rgb(0xec, 0xe4, 0xcf),
                    );
                    painter.text(
                        c + Vec2::new(0.0, 12.0),
                        egui::Align2::CENTER_CENTER,
                        sub,
                        FontId::monospace(12.0),
                        Color32::from_rgb(0x8f, 0x9d, 0x86),
                    );
                    if resp.clicked() {
                        self.open_dialog();
                    }
                    return;
                }

                let img = self.source.as_ref().unwrap();
                let fit = fit_rect(avail, img.width() as f32, img.height() as f32);
                self.inspect(ui, fit, avail);
            });
        #[cfg(target_arch = "wasm32")]
        panel::web::sync(self);
    }
}

fn finish_bytes(tx: &Sender<Job>, name: String, bytes: &[u8]) {
    match io::load_bytes(bytes) {
        Ok(img) => {
            let _ = tx.send(Job::Loaded { name, img });
        }
        Err(e) => {
            let _ = tx.send(Job::Failed(e));
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_pick(tx: Sender<Job>) {
    thread::spawn(move || {
        let picked = rfd::FileDialog::new()
            .add_filter("Image", OPEN_FILTERS)
            .pick_file();
        match picked {
            None => {
                let _ = tx.send(Job::Idle);
            }
            Some(p) => match io::load_path(&p) {
                Ok(img) => {
                    let _ = tx.send(Job::Loaded {
                        name: file_stem(&p),
                        img,
                    });
                }
                Err(e) => {
                    let _ = tx.send(Job::Failed(e));
                }
            },
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn spawn_pick(_tx: Sender<Job>) {
    click_still_input();
}

#[cfg(target_arch = "wasm32")]
fn click_still_input() {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Some(el) = document.get_element_by_id("still-input") else {
        return;
    };
    let Ok(input) = el.dyn_into::<web_sys::HtmlInputElement>() else {
        return;
    };
    input.set_value("");
    let _ = input.click();
}

#[cfg(target_arch = "wasm32")]
fn read_web_file(tx: Sender<Job>, ctx: egui::Context, file: web_sys::File) {
    let name = file.name();
    let promise = file.array_buffer();
    wasm_bindgen_futures::spawn_local(async move {
        match wasm_bindgen_futures::JsFuture::from(promise).await {
            Ok(buf) => {
                let arr = js_sys::Uint8Array::new(&buf);
                let mut bytes = vec![0u8; arr.length() as usize];
                arr.copy_to(&mut bytes);
                finish_bytes(&tx, name, &bytes);
            }
            Err(_) => {
                let _ = tx.send(Job::Failed("Could not read that file.".into()));
            }
        }
        ctx.request_repaint();
    });
}

#[cfg(target_arch = "wasm32")]
fn install_web_still_hooks(tx: Sender<Job>, ctx: egui::Context) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use wasm_bindgen::closure::Closure;
    use web_sys::{ClipboardEvent, HtmlInputElement};

    static ONCE: AtomicBool = AtomicBool::new(false);
    if ONCE.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    inbox::listen(tx.clone(), ctx.clone());

    if let Some(el) = document.get_element_by_id("still-input") {
        if let Ok(input) = el.dyn_into::<HtmlInputElement>() {
            let tx_in = tx.clone();
            let ctx_in = ctx.clone();
            let on_change = Closure::wrap(Box::new(move |event: web_sys::Event| {
                let Ok(target) = event
                    .target()
                    .ok_or(())
                    .and_then(|t| t.dyn_into::<HtmlInputElement>().map_err(|_| ()))
                else {
                    return;
                };
                let Some(files) = target.files() else {
                    return;
                };
                let Some(file) = files.get(0) else {
                    return;
                };
                let _ = tx_in.send(Job::Busy("Decoding…"));
                ctx_in.request_repaint();
                read_web_file(tx_in.clone(), ctx_in.clone(), file);
            }) as Box<dyn FnMut(_)>);
            let _ = input.add_event_listener_with_callback("change", on_change.as_ref().unchecked_ref());
            on_change.forget();
        }
    }

    let capture = {
        let o = web_sys::AddEventListenerOptions::new();
        o.set_capture(true);
        o
    };

    let on_over = Closure::wrap(Box::new(move |event: web_sys::DragEvent| {
        event.prevent_default();
        if let Some(dt) = event.data_transfer() {
            let _ = dt.set_drop_effect("copy");
        }
    }) as Box<dyn FnMut(_)>);
    let _ = window.add_event_listener_with_callback_and_add_event_listener_options(
        "dragover",
        on_over.as_ref().unchecked_ref(),
        &capture,
    );
    let _ = window.add_event_listener_with_callback_and_add_event_listener_options(
        "dragenter",
        on_over.as_ref().unchecked_ref(),
        &capture,
    );
    on_over.forget();

    let tx_drop = tx.clone();
    let ctx_drop = ctx.clone();
    let on_drop = Closure::wrap(Box::new(move |event: web_sys::DragEvent| {
        event.prevent_default();
        event.stop_propagation();
        let Some(dt) = event.data_transfer() else {
            return;
        };
        if let Some(file) = first_drag_file(&dt) {
            let _ = tx_drop.send(Job::Busy("Decoding…"));
            ctx_drop.request_repaint();
            read_web_file(tx_drop.clone(), ctx_drop.clone(), file);
            return;
        }
        let urls = drag_urls(&dt);
        if !urls.is_empty() {
            let _ = tx_drop.send(Job::Busy("Fetching…"));
            ctx_drop.request_repaint();
            fetch_web_still(tx_drop.clone(), ctx_drop.clone(), urls);
            return;
        }
        let _ = tx_drop.send(Job::Failed(
            "Could not read that drop. Right-click the photo, Copy Image, then paste here.".into(),
        ));
        ctx_drop.request_repaint();
    }) as Box<dyn FnMut(_)>);
    let _ = window.add_event_listener_with_callback_and_add_event_listener_options(
        "drop",
        on_drop.as_ref().unchecked_ref(),
        &capture,
    );
    on_drop.forget();

    let tx_paste = tx;
    let ctx_paste = ctx;
    let on_paste = Closure::wrap(Box::new(move |event: ClipboardEvent| {
        let Some(dt) = event.clipboard_data() else {
            return;
        };
        if let Some(file) = first_drag_file(&dt) {
            event.prevent_default();
            let _ = tx_paste.send(Job::Busy("Decoding…"));
            ctx_paste.request_repaint();
            read_web_file(tx_paste.clone(), ctx_paste.clone(), file);
            return;
        }
        let urls = drag_urls(&dt);
        if !urls.is_empty() {
            event.prevent_default();
            let _ = tx_paste.send(Job::Busy("Fetching…"));
            ctx_paste.request_repaint();
            fetch_web_still(tx_paste.clone(), ctx_paste.clone(), urls);
        }
    }) as Box<dyn FnMut(_)>);
    let _ = window.add_event_listener_with_callback("paste", on_paste.as_ref().unchecked_ref());
    on_paste.forget();
}

#[cfg(target_arch = "wasm32")]
fn first_drag_file(dt: &web_sys::DataTransfer) -> Option<web_sys::File> {
    if let Some(files) = dt.files() {
        if let Some(file) = files.get(0) {
            return Some(file);
        }
    }
    let items = dt.items();
    for i in 0..items.length() {
        if let Some(item) = items.get(i) {
            if item.kind() == "file" {
                if let Ok(Some(file)) = item.get_as_file() {
                    return Some(file);
                }
            }
        }
    }
    None
}

#[cfg(target_arch = "wasm32")]
fn drag_urls(dt: &web_sys::DataTransfer) -> Vec<String> {
    let mut urls = Vec::new();
    for kind in ["text/uri-list", "text/x-moz-url", "text/plain", "text/html"] {
        if let Ok(raw) = dt.get_data(kind) {
            urls.extend(urls_from_payload(kind, &raw));
        }
    }
    rank_drop_urls(urls)
}

#[cfg(target_arch = "wasm32")]
fn fetch_web_still(tx: Sender<Job>, ctx: egui::Context, urls: Vec<String>) {
    wasm_bindgen_futures::spawn_local(async move {
        let mut last = BLOCKED_FETCH.to_string();
        for (url, source) in fetch_candidates(&urls) {
            match fetch_bytes(&url).await {
                Ok(bytes) => {
                    finish_bytes(&tx, still_name_from_url(&source), &bytes);
                    ctx.request_repaint();
                    return;
                }
                Err(e) => last = e,
            }
        }
        let _ = tx.send(Job::Failed(last));
        ctx.request_repaint();
    });
}

#[cfg(target_arch = "wasm32")]
const BLOCKED_FETCH: &str =
    "That site blocks the archive from fetching the photo. Right-click it, Copy Image, then paste here.";

/// Sites like Pinterest serve images without CORS headers, so a direct fetch
/// from the page fails. Each dropped URL is tried direct first, then through a
/// public CORS image proxy; Pinterest originals also fall back to the 736x
/// size, since not every pin has an original at the same extension.
/// Returns `(url to fetch, url it stands for)` so proxied stills keep a name.
fn fetch_candidates(urls: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for url in urls.iter().take(3) {
        let mut variants = vec![url.clone()];
        if url.contains("pinimg.com") && url.contains("/originals/") {
            variants.push(url.replace("/originals/", "/736x/"));
        }
        for v in variants {
            let web = v.starts_with("https://") || v.starts_with("http://");
            if web {
                out.push((v.clone(), v.clone()));
                out.push((cors_proxy_url(&v), v));
            } else {
                out.push((v.clone(), v));
            }
        }
    }
    out.dedup();
    out
}

fn cors_proxy_url(url: &str) -> String {
    let mut enc = String::with_capacity(url.len() * 3);
    for b in url.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            enc.push(b as char);
        } else {
            enc.push_str(&format!("%{b:02X}"));
        }
    }
    format!("https://wsrv.nl/?url={enc}")
}

#[cfg(target_arch = "wasm32")]
async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    let window = web_sys::window().ok_or_else(|| "no window".to_string())?;
    let opts = web_sys::RequestInit::new();
    opts.set_method("GET");
    opts.set_mode(web_sys::RequestMode::Cors);
    opts.set_credentials(web_sys::RequestCredentials::Omit);
    let promise = window.fetch_with_str_and_init(url, &opts);
    let resp_val = wasm_bindgen_futures::JsFuture::from(promise)
        .await
        .map_err(|_| BLOCKED_FETCH.to_string())?;
    let resp: web_sys::Response = resp_val.dyn_into().map_err(|_| "bad response".to_string())?;
    if !resp.ok() {
        return Err(BLOCKED_FETCH.into());
    }
    let buf = wasm_bindgen_futures::JsFuture::from(
        resp.array_buffer().map_err(|_| "empty body".to_string())?,
    )
    .await
    .map_err(|_| "empty body".to_string())?;
    let arr = js_sys::Uint8Array::new(&buf);
    if arr.length() == 0 {
        return Err("empty photo".into());
    }
    let mut bytes = vec![0u8; arr.length() as usize];
    arr.copy_to(&mut bytes);
    if looks_like_html_page(&bytes) {
        return Err(
            "That drop was a page, not a photo. Drag the image itself, or save it and choose it."
                .into(),
        );
    }
    Ok(bytes)
}

fn still_name_from_url(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.rsplit('/')
        .find(|s| !s.is_empty())
        .unwrap_or("web-still")
        .to_string()
}

fn looks_like_html_page(bytes: &[u8]) -> bool {
    let n = bytes.len().min(64);
    let s = String::from_utf8_lossy(&bytes[..n]).to_ascii_lowercase();
    s.contains("<!doctype html") || s.contains("<html")
}

fn rank_drop_urls(mut urls: Vec<String>) -> Vec<String> {
    urls.sort_by_key(|u| std::cmp::Reverse(pinterest_rank(u)));
    urls.dedup();
    urls
}

fn urls_from_payload(kind: &str, raw: &str) -> Vec<String> {
    if kind == "text/html" {
        return urls_from_html(raw);
    }
    let mut out = Vec::new();
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let first = line.split('\t').next().unwrap_or(line);
        if let Some(u) = normalize_drop_url(first) {
            out.push(u);
        }
    }
    out
}

fn urls_from_html(raw: &str) -> Vec<String> {
    let lower = raw.to_ascii_lowercase();
    let mut out = Vec::new();
    for attr in ["srcset=", "data-pin-media=", "data-src=", "src="] {
        for value in html_attr_values(&lower, raw, attr) {
            if attr == "srcset=" {
                for part in value.split(',') {
                    let tok = part.trim().split_whitespace().next().unwrap_or("");
                    if let Some(u) = normalize_drop_url(&unescape_html(tok)) {
                        out.push(u);
                    }
                }
            } else if let Some(u) = normalize_drop_url(&unescape_html(&value)) {
                out.push(u);
            }
        }
    }
    out
}

fn html_attr_values(lower: &str, raw: &str, attr: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(rel) = lower.get(pos..).and_then(|s| s.find(attr)) {
        let abs = pos + rel;
        if attr == "src=" && abs >= 3 && lower.get(abs - 3..abs) == Some("set") {
            pos = abs + attr.len();
            continue;
        }
        let start = abs + attr.len();
        let rest = raw.get(start..).unwrap_or("");
        let trimmed = rest.trim_start();
        let skip = rest.len() - trimmed.len();
        let (value, adv) = if trimmed.starts_with('"') || trimmed.starts_with('\'') {
            let q = trimmed.as_bytes()[0] as char;
            match trimmed[1..].find(q) {
                Some(i) => (trimmed[1..1 + i].to_string(), skip + i + 2),
                None => break,
            }
        } else {
            let tok = trimmed
                .split(|c: char| c.is_whitespace() || c == '>')
                .next()
                .unwrap_or("");
            (tok.to_string(), skip + tok.len())
        };
        out.push(value);
        pos = start + adv;
        if pos <= start {
            pos = start + 1;
        }
    }
    out
}

fn unescape_html(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn normalize_drop_url(url: &str) -> Option<String> {
    let url = url.trim();
    if url.is_empty() {
        return None;
    }
    let mut u = url.to_string();
    if u.starts_with("//") {
        u = format!("https:{u}");
    }
    if !(u.starts_with("https://")
        || u.starts_with("http://")
        || u.starts_with("data:image/")
        || u.starts_with("blob:"))
    {
        return None;
    }
    if u.contains("pinimg.com") {
        for size in ["/236x/", "/474x/", "/564x/", "/736x/", "/1200x/"] {
            if u.contains(size) {
                u = u.replace(size, "/originals/");
                break;
            }
        }
    }
    Some(u)
}

fn pinterest_rank(url: &str) -> u32 {
    let u = url.to_ascii_lowercase();
    let mut n = url.len() as u32;
    if u.contains("pinimg.com") {
        n += 1000;
    }
    if u.contains("/originals/") {
        n += 500;
    } else if u.contains("/736x/") {
        n += 300;
    }
    if u.ends_with(".jpg") || u.ends_with(".jpeg") || u.ends_with(".png") || u.ends_with(".webp") {
        n += 200;
    }
    n
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_load_path(tx: Sender<Job>, path: PathBuf) {
    thread::spawn(move || {
        let _ = tx.send(Job::Busy("Decoding…"));
        match io::load_path(&path) {
            Ok(img) => {
                let _ = tx.send(Job::Loaded {
                    name: file_stem(&path),
                    img,
                });
            }
            Err(e) => {
                let _ = tx.send(Job::Failed(e));
            }
        }
    });
}

fn spawn_load_bytes(tx: Sender<Job>, name: String, bytes: Vec<u8>) {
    #[cfg(not(target_arch = "wasm32"))]
    thread::spawn(move || finish_bytes(&tx, name, &bytes));
    #[cfg(target_arch = "wasm32")]
    finish_bytes(&tx, name, &bytes);
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_save(
    tx: Sender<Job>,
    kind: io::ExportKind,
    name: String,
    cols: u32,
    rows: u32,
    grid: Arc<Vec<Cell>>,
    mark: Mark,
    side: u32,
    transparent: bool,
) {
    thread::spawn(move || {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(kind.label(), &[kind.ext()])
            .set_file_name(&name)
            .save_file()
        else {
            let _ = tx.send(Job::Idle);
            return;
        };
        match io::encode_at(kind, cols, rows, &grid, mark, side, transparent) {
            Ok(bytes) => {
                if let Err(e) = std::fs::write(&path, bytes) {
                    let _ = tx.send(Job::Failed(format!("Could not write file: {e}")));
                } else {
                    let _ = tx.send(Job::Saved(name));
                }
            }
            Err(e) => {
                let _ = tx.send(Job::Failed(e));
            }
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn native_copy_image(cols: u32, rows: u32, grid: &[Cell], mark: Mark, side: u32, transparent: bool) -> Result<(), String> {
    let bytes = io::encode_at(io::ExportKind::Png, cols, rows, grid, mark, side, transparent)?;
    let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?.into_rgba8();
    let mut clip =
        arboard::Clipboard::new().map_err(|e| format!("Could not copy image: {e}"))?;
    clip.set_image(arboard::ImageData {
        width: img.width() as usize,
        height: img.height() as usize,
        bytes: std::borrow::Cow::Borrowed(img.as_raw()),
    })
    .map_err(|e| format!("Could not copy image: {e}"))
}

#[cfg(target_arch = "wasm32")]
fn web_copy_png(bytes: &[u8], tx: Sender<Job>, ctx: egui::Context) -> Result<(), String> {
    let clipboard = web_clipboard().ok_or_else(|| no_clipboard(panel::Copied::Image))?;
    let array = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::of1(&array);
    let props = web_sys::BlobPropertyBag::new();
    props.set_type("image/png");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &props)
        .map_err(|_| "Could not copy image.".to_string())?;
    let blob_js = JsValue::from(blob);
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        let _ = resolve.call1(&JsValue::NULL, &blob_js);
    });
    let map = js_sys::Object::new();
    js_sys::Reflect::set(&map, &JsValue::from_str("image/png"), &promise)
        .map_err(|_| "Could not copy image.".to_string())?;
    let item = web_sys::ClipboardItem::new_with_record_from_str_to_blob_promise(&map)
        .map_err(|_| "Could not copy image.".to_string())?;
    let items = js_sys::Array::of1(&item);
    report_copy(clipboard.write(&JsValue::from(items)), panel::Copied::Image, tx, ctx);
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn web_copy_text(text: &str, tx: Sender<Job>, ctx: egui::Context) {
    match web_clipboard() {
        Some(clipboard) => report_copy(clipboard.write_text(text), panel::Copied::Text, tx, ctx),
        None => {
            let _ = tx.send(Job::Failed(no_clipboard(panel::Copied::Text)));
            ctx.request_repaint();
        }
    }
}

/// Waits for the browser's clipboard write and reports what happened.
#[cfg(target_arch = "wasm32")]
fn report_copy(write: js_sys::Promise, what: panel::Copied, tx: Sender<Job>, ctx: egui::Context) {
    wasm_bindgen_futures::spawn_local(async move {
        let job = match wasm_bindgen_futures::JsFuture::from(write).await {
            Ok(_) => Job::Copied(what),
            Err(_) => Job::Failed(format!(
                "Could not copy {}. Allow clipboard access, or use Export.",
                what.noun()
            )),
        };
        let _ = tx.send(job);
        ctx.request_repaint();
    });
}

/// The page's clipboard, absent outside secure contexts and in some browsers.
#[cfg(target_arch = "wasm32")]
fn web_clipboard() -> Option<web_sys::Clipboard> {
    let navigator = web_sys::window()?.navigator();
    let clipboard = js_sys::Reflect::get(&navigator, &JsValue::from_str("clipboard")).ok()?;
    (!clipboard.is_undefined() && !clipboard.is_null()).then(|| clipboard.unchecked_into())
}

/// What this browser lets the page copy, checked once.
fn clipboard_support() -> panel::Clipboard {
    #[cfg(target_arch = "wasm32")]
    {
        static SUPPORT: std::sync::OnceLock<panel::Clipboard> = std::sync::OnceLock::new();
        *SUPPORT.get_or_init(|| {
            let has = |target: &JsValue, name: &str| js_sys::Reflect::has(target, &JsValue::from_str(name)).unwrap_or(false);
            let clipboard = web_clipboard().map(JsValue::from);
            panel::Clipboard {
                text: clipboard.as_ref().is_some_and(|c| has(c, "writeText")),
                image: clipboard.as_ref().is_some_and(|c| has(c, "write")) && has(&js_sys::global(), "ClipboardItem"),
            }
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    panel::Clipboard { text: true, image: true }
}

fn no_clipboard(what: panel::Copied) -> String {
    match what {
        panel::Copied::Text => "This browser does not let the page copy text. Export plain text instead.".into(),
        panel::Copied::Image => "This browser does not let the page copy images. Export a PNG instead.".into(),
    }
}

#[cfg(target_arch = "wasm32")]
/// Starts the download and returns the file's address, which stays valid so
/// the controls panel can offer the same file again.
fn web_download(name: &str, mime: &str, bytes: &[u8]) -> Result<String, String> {
    let window = web_sys::window().ok_or_else(|| "no window".to_string())?;
    let document = window.document().ok_or_else(|| "no document".to_string())?;
    let array = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::of1(&array);
    let props = web_sys::BlobPropertyBag::new();
    props.set_type(mime);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &props)
        .map_err(|_| "Could not prepare the download.".to_string())?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)
        .map_err(|_| "Could not prepare the download.".to_string())?;
    let a = document
        .create_element("a")
        .map_err(|_| "Could not start the download.".to_string())?
        .dyn_into::<web_sys::HtmlAnchorElement>()
        .map_err(|_| "Could not start the download.".to_string())?;
    a.set_href(&url);
    a.set_download(name);
    a.click();
    Ok(url)
}

fn archive_plate(
    ui: &mut egui::Ui,
    reduced: bool,
    name: &str,
    cols: u32,
    rows: u32,
) {
    let h = if name.is_empty() { 52.0 } else { 68.0 };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    p.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, CREAM.gamma_multiply(0.38)),
        egui::StrokeKind::Inside,
    );
    let tick = 9.0;
    let stroke = Stroke::new(1.6_f32, CREAM);
    p.line_segment([rect.left_top(), rect.left_top() + Vec2::new(tick, 0.0)], stroke);
    p.line_segment([rect.left_top(), rect.left_top() + Vec2::new(0.0, tick)], stroke);
    p.line_segment([rect.right_top(), rect.right_top() + Vec2::new(-tick, 0.0)], stroke);
    p.line_segment([rect.right_top(), rect.right_top() + Vec2::new(0.0, tick)], stroke);
    p.line_segment(
        [rect.left_bottom(), rect.left_bottom() + Vec2::new(tick, 0.0)],
        stroke,
    );
    p.line_segment(
        [rect.left_bottom(), rect.left_bottom() + Vec2::new(0.0, -tick)],
        stroke,
    );
    p.line_segment(
        [rect.right_bottom(), rect.right_bottom() + Vec2::new(-tick, 0.0)],
        stroke,
    );
    p.line_segment(
        [rect.right_bottom(), rect.right_bottom() + Vec2::new(0.0, -tick)],
        stroke,
    );

    let font = FontId::monospace(11.0);
    let job = |color: Color32| {
        let mut job = egui::text::LayoutJob::default();
        job.append(
            "Cosmic Archive",
            0.0,
            egui::TextFormat {
                font_id: font.clone(),
                color,
                extra_letter_spacing: 2.2,
                ..Default::default()
            },
        );
        job
    };
    let pos = rect.min + Vec2::new(10.0, 8.0);
    if !reduced {
        p.galley(
            pos + Vec2::new(1.0, 0.0),
            p.layout_job(job(CORAL.gamma_multiply(0.75))),
            CORAL,
        );
        p.galley(
            pos + Vec2::new(-1.0, 0.0),
            p.layout_job(job(TEAL.gamma_multiply(0.75))),
            TEAL,
        );
    }
    p.galley(pos, p.layout_job(job(CREAM)), CREAM);

    let meta = if cols > 0 {
        format!("{cols}×{rows} cells")
    } else {
        "no still".to_owned()
    };
    p.text(
        rect.min + Vec2::new(10.0, 28.0),
        egui::Align2::LEFT_TOP,
        meta,
        FontId::monospace(12.0),
        AMBER,
    );
    if !name.is_empty() {
        p.text(
            rect.min + Vec2::new(10.0, 46.0),
            egui::Align2::LEFT_TOP,
            name,
            FontId::monospace(12.0),
            SAGE,
        );
    }
}

/// One card per settings at `cols`, sampling the still once per mark.
/// One card per settings, each at its own `cols`, sharing samples where
/// the sampling matches.
fn fixed_thumbs<const N: usize>(ctx: &egui::Context, img: &RgbaImage, settings: [Settings; N]) -> Vec<Thumb> {
    let mut sampled: Vec<((u32, Mark), ascii::Samples)> = Vec::new();
    settings
        .into_iter()
        .map(|s| {
            let key = (s.cols, s.mark);
            if !sampled.iter().any(|(k, _)| *k == key) {
                sampled.push((key, ascii::sample_image(img, &s)));
            }
            let (_, samples) = sampled.iter().find(|(k, _)| *k == key).unwrap();
            Thumb::new(ctx, samples, &s)
        })
        .collect()
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn style_card(
    ui: &mut egui::Ui,
    width: f32,
    name: &str,
    on: bool,
    thumb: Option<&Thumb>,
    reduced: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 70.0), Sense::click());
    let s = press_scale(ui, resp.id, resp.is_pointer_button_down_on(), reduced);
    let on_t = anim_bool(ui, resp.id.with("on"), on, 0.18, reduced, ease_out_ui);
    let hover_t = anim_bool(
        ui,
        resp.id.with("hover"),
        resp.hovered() && !resp.is_pointer_button_down_on(),
        0.12,
        reduced,
        ease_color,
    );
    let r = Rect::from_center_size(rect.center(), rect.size() * s);
    let fill = lerp_c32(CHARCOAL, Color32::from_rgb(0x2e, 0x34, 0x3a), hover_t * (1.0 - on_t));
    ui.painter().rect_filled(r, CornerRadius::same(2), fill);
    ui.painter().rect_stroke(
        r,
        CornerRadius::same(2),
        Stroke::new(1.0 + 0.6 * on_t, lerp_c32(CREAM.gamma_multiply(0.22), CREAM, on_t)),
        egui::StrokeKind::Middle,
    );
    let label_h = 16.0;
    let preview = Rect::from_min_max(
        r.min + Vec2::new(6.0, 6.0),
        Pos2::new(r.max.x - 6.0, r.max.y - label_h - 4.0),
    );
    ui.painter()
        .rect_filled(preview, 0, Color32::from_rgb(0x08, 0x09, 0x0c));
    if let Some(thumb) = thumb {
        thumb.paint(ui, preview);
    } else {
        ui.painter().text(
            preview.center(),
            egui::Align2::CENTER_CENTER,
            name,
            FontId::monospace(12.0),
            SAGE,
        );
    }
    if on_t < 0.99 {
        ui.painter().rect_filled(
            preview,
            0,
            Color32::from_rgba_unmultiplied(5, 5, 8, (110.0 * (1.0 - on_t)) as u8),
        );
    }
    ui.painter().text(
        Pos2::new(r.center().x, r.max.y - 10.0),
        egui::Align2::CENTER_CENTER,
        name,
        FontId::monospace(12.0),
        lerp_c32(SAGE, CREAM, on_t),
    );
    focus_ring(ui, &resp, r);
    resp
}

fn paint_preview(ui: &egui::Ui, rect: Rect, app: &mut App) {
    use results::Preview;
    ui.painter_at(rect).rect_filled(rect, 0, GROUND);
    let grid = &mut app.grid;
    if grid.cols == 0 || grid.rows == 0 {
        return;
    }
    if grid.settings.mark == Mark::Cells || rect.width() * ui.ctx().pixels_per_point() < 2.5 * grid.cols as f32 {
        // Drawn at the device pixels it covers, so the GPU shows it 1:1.
        let ppp = ui.ctx().pixels_per_point();
        let snap = |p: Pos2| Pos2::new((p.x * ppp).round() / ppp, (p.y * ppp).round() / ppp);
        let rect = Rect::from_min_max(snap(rect.min), snap(rect.max));
        let size = [(rect.width() * ppp).round().max(1.0) as usize, (rect.height() * ppp).round().max(1.0) as usize];
        if !matches!(&grid.preview, Some(Preview::Texture(s, _)) if *s == size) {
            let tex = render_texture(ui.ctx(), grid.cols, grid.rows, &grid.cells, size, grid.settings.mark);
            grid.preview = Some(Preview::Texture(size, tex));
        }
        if let Some(Preview::Texture(_, tex)) = &grid.preview {
            paint_texture(ui, rect, tex);
        }
        return;
    }
    let ctx = ui.ctx();
    let (atlas_size, atlas_fill) = ctx.fonts(|f| (f.font_image_size(), f.font_atlas_fill_ratio()));
    let key = results::MeshKey { rect, ppp: ctx.pixels_per_point(), atlas_size, atlas_fill };
    if !matches!(&grid.preview, Some(Preview::Mesh(k, _)) if k.fits(&key)) {
        let mesh = glyph_mesh(ui, rect, grid.cols, grid.rows, &grid.cells);
        grid.preview = Some(Preview::Mesh(key, Arc::new(mesh)));
        // New glyphs may grow the atlas later this frame; one more frame
        // re-checks the key and rebuilds if the UVs went stale.
        ctx.request_repaint();
    }
    if let Some(Preview::Mesh(_, mesh)) = &grid.preview {
        ui.painter_at(rect).add(egui::Shape::Mesh(mesh.clone()));
    }
}

/// Rasterize cells at the viewport resolution for fidelity tests.
#[cfg(test)]
fn preview_texture(ctx: &egui::Context, cols: u32, rows: u32, grid: &[Cell], size: [usize; 2]) -> egui::TextureHandle {
    render_texture(ctx, cols, rows, grid, size, Mark::Cells)
}

fn render_texture(ctx: &egui::Context, cols: u32, rows: u32, grid: &[Cell], [w, h]: [usize; 2], mark: Mark) -> egui::TextureHandle {
    // Magnification must never allocate a full 4x Retina framebuffer.
    let fit = (ctx.input(|i| i.max_texture_side) as f32 / w.max(h) as f32)
        .min((8_000_000.0 / (w as f32 * h as f32)).sqrt()).min(1.0);
    let side = |v: usize| ((v as f32 * fit).round() as u32).max(1);
    let render = if mark == Mark::Chars { io::small_chars } else { io::cells_rgba_at };
    let img = render(cols, rows, grid, side(w), side(h));
    let filter = if fit < 1.0 { egui::TextureOptions::LINEAR } else { egui::TextureOptions::NEAREST };
    let size = [img.width() as usize, img.height() as usize];
    ctx.load_texture("preview", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), filter)
}

/// One texel per cell; nearest filtering keeps hard cell edges at any zoom.
/// A grid with stipple dots gets 3x3 texels per cell so each dot keeps the
/// gutter the exports draw, unless that would pass the GPU's texture limit.
fn mosaic_texture(ctx: &egui::Context, name: &str, cols: u32, rows: u32, grid: &[Cell], max_side: usize) -> egui::TextureHandle {
    let max_side = max_side.min(ctx.input(|i| i.max_texture_side));
    let dotted = grid.iter().any(|cell| cell.ch == ascii::STIPPLE_DOT);
    let (cols, rows) = (cols.max(1) as usize, rows.max(1) as usize);
    let k = if dotted && cols.max(rows) * 3 <= max_side { 3 } else { 1 };
    let (w, h) = (cols * k, rows * k);
    let mut pixels = vec![GROUND; w * h];
    for (i, cell) in grid.iter().enumerate() {
        if cell.ch == ' ' {
            continue;
        }
        let color = Color32::from_rgb(cell.color[0], cell.color[1], cell.color[2]);
        let (iw, ih) = ascii::inked_px(cell.ch, k as u32, k as u32);
        let (x0, y0) = (i % cols * k, i / cols * k);
        for dy in 0..ih as usize {
            let start = (y0 + dy) * w + x0;
            pixels[start..start + iw as usize].fill(color);
        }
    }
    ctx.load_texture(
        name,
        egui::ColorImage::new([w, h], pixels),
        egui::TextureOptions::NEAREST,
    )
}

fn paint_texture(ui: &egui::Ui, rect: Rect, tex: &egui::TextureHandle) {
    ui.painter_at(rect).image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}

/// Chars mode as one mesh. The font is monospace, so each ramp glyph is laid
/// out once and its quad stamped per cell: no text shaping of the whole grid.
fn glyph_mesh(ui: &egui::Ui, rect: Rect, cols: u32, rows: u32, grid: &[Cell]) -> egui::Mesh {
    let painter = ui.painter();
    let ppp = ui.ctx().pixels_per_point();
    let snap = |v: f32| (v * ppp).round() / ppp;
    let gw = rect.width() / cols as f32;
    let gh = rect.height() / rows as f32;
    let mut font_size = gh;
    let probe = painter.layout_no_wrap("█".to_owned(), FontId::monospace(font_size), Color32::WHITE);
    if probe.size().x > gw && probe.size().x > 0.0 {
        font_size *= gw / probe.size().x;
    }
    let font = FontId::monospace(font_size);
    // Stretch each glyph box to its cell so the art fills `rect` whatever its
    // aspect (a wide thumbnail would otherwise squeeze glyphs to the left).
    let natural = painter.layout_no_wrap("█".to_owned(), font.clone(), Color32::WHITE).size();
    // Each cell spans from its snapped edge to the next one, so cells abut
    // on device pixels with no sliver of ground between them.
    let edges = |start: f32, step: f32, n: u32| (0..=n).map(|i| snap(start + i as f32 * step)).collect::<Vec<_>>();
    let (xs, ys) = (edges(rect.left(), gw, cols), edges(rect.top(), gh, rows));
    let per = |v: f32| if v > 0.0 { 1.0 / v } else { 1.0 };
    let unit = Vec2::new(per(natural.x), per(natural.y));
    // Per glyph: its mesh relative to the cell origin, laid out once.
    let mut stamps: Vec<(char, egui::Mesh)> = Vec::new();
    let mut mesh = egui::Mesh::default();
    for y in 0..rows {
        let (top, cell_h) = (ys[y as usize], ys[y as usize + 1] - ys[y as usize]);
        let row = (y * cols) as usize;
        for x in 0..cols as usize {
            let Some(cell) = grid.get(row + x) else { break };
            if cell.ch == ' ' {
                continue;
            }
            let i = match stamps.iter().position(|(c, _)| *c == cell.ch) {
                Some(i) => i,
                None => {
                    let g = painter.layout_no_wrap(cell.ch.to_string(), font.clone(), Color32::WHITE);
                    let mut stamp = egui::Mesh::default();
                    for placed in &g.rows {
                        let mut m = placed.row.visuals.mesh.clone();
                        m.translate(placed.pos.to_vec2());
                        stamp.append(m);
                    }
                    stamps.push((cell.ch, stamp));
                    stamps.len() - 1
                }
            };
            let stamp = &stamps[i].1;
            if stamp.vertices.is_empty() {
                continue;
            }
            mesh.texture_id = stamp.texture_id;
            let origin = Vec2::new(xs[x], top);
            let scale = Vec2::new((xs[x + 1] - xs[x]) * unit.x, cell_h * unit.y);
            let color = Color32::from_rgb(cell.color[0], cell.color[1], cell.color[2]);
            let base = mesh.vertices.len() as u32;
            mesh.vertices.extend(stamp.vertices.iter().map(|v| egui::epaint::Vertex {
                pos: Pos2::new(v.pos.x * scale.x, v.pos.y * scale.y) + origin,
                color,
                uv: v.uv,
            }));
            mesh.indices.extend(stamp.indices.iter().map(|i| base + i));
        }
    }
    // Galley meshes keep UVs in atlas texels; the tessellator normalizes text
    // but not raw meshes, so do it here.
    let [aw, ah] = ui.ctx().fonts(|f| f.font_image_size());
    let norm = Vec2::new(1.0 / aw as f32, 1.0 / ah as f32);
    for v in &mut mesh.vertices {
        v.uv = Pos2::new(v.uv.x * norm.x, v.uv.y * norm.y);
    }
    mesh
}

/// What a control does, said in the open rather than behind a hover.
fn help_line(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).family(FontFamily::Monospace).size(12.0).color(SAGE)).wrap());
}

fn subhead(ui: &mut egui::Ui, name: &str) {
    ui.add_space(space::SUBGROUP);
    ui.label(
        RichText::new(name)
            .family(FontFamily::Monospace)
            .size(11.0)
            .color(CREAM.gamma_multiply(0.7)),
    );
}

fn swatch(ui: &mut egui::Ui, width: f32, s: &Settings, kind: ColorKind, on: bool, reduced: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
    let scale = press_scale(ui, resp.id, resp.is_pointer_button_down_on(), reduced);
    let on_t = anim_bool(ui, resp.id.with("on"), on, 0.16, reduced, ease_out_ui);
    let hover_t = anim_bool(ui, resp.id.with("hover"), resp.hovered(), 0.12, reduced, ease_color);
    let r = Rect::from_center_size(rect.center(), rect.size() * scale);
    let inner = r.shrink(3.0);
    let bands = 6;
    let band_w = inner.width() / bands as f32;
    for i in 0..bands {
        let t = (i as f32 + 0.5) / bands as f32;
        let [cr, cg, cb] = ascii::palette_swatch(s, kind, 0.1 + 0.9 * t);
        let x0 = inner.min.x + band_w * i as f32;
        ui.painter().rect_filled(
            Rect::from_min_max(Pos2::new(x0, inner.min.y), Pos2::new(x0 + band_w + 0.5, inner.max.y)),
            0,
            Color32::from_rgb(cr, cg, cb),
        );
    }
    let stroke = lerp_c32(CREAM.gamma_multiply(0.22), CREAM, on_t.max(hover_t * 0.5));
    ui.painter().rect_stroke(
        r,
        CornerRadius::same(2),
        Stroke::new(1.0 + 0.6 * on_t, stroke),
        egui::StrokeKind::Inside,
    );
    focus_ring(ui, &resp, r);
    resp
}

/// A section heading; `value` names the current choice at the right edge,
/// matching the dials' label and value row.
fn section(ui: &mut egui::Ui, name: &str, value: Option<&str>) {
    ui.add_space(space::SECTION);
    ui.horizontal(|ui| {
        // The rule mark stays sage; the name sits a step above the sage
        // labels on the cards beneath it.
        ui.spacing_mut().item_spacing.x = 7.0;
        ui.label(RichText::new("::").family(FontFamily::Monospace).size(11.0).color(SAGE));
        ui.label(
            RichText::new(name)
                .family(FontFamily::Monospace)
                .size(11.0)
                .color(CREAM.gamma_multiply(0.86))
                .extra_letter_spacing(1.4),
        );
        if let Some(value) = value {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(value).family(FontFamily::Monospace).size(12.0).color(AMBER));
            });
        }
    });
}

fn ease_out_ui(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(4)
}

fn ease_color(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn anim_bool(
    ui: &egui::Ui,
    id: impl std::hash::Hash,
    on: bool,
    secs: f32,
    reduced: bool,
    ease: fn(f32) -> f32,
) -> f32 {
    if reduced {
        return if on { 1.0 } else { 0.0 };
    }
    ui.ctx()
        .animate_bool_with_time_and_easing(ui.id().with(id), on, secs, ease)
}

fn lerp_c32(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8,
        (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t).round() as u8,
    )
}

fn press_scale(ui: &egui::Ui, id: egui::Id, pressed: bool, reduced: bool) -> f32 {
    if reduced {
        return 1.0;
    }
    let t = ui.ctx().animate_bool_with_time_and_easing(
        id.with("press"),
        pressed,
        0.11,
        ease_out_ui,
    );
    1.0 - 0.03 * t
}

fn press_button(ui: &mut egui::Ui, label: &str, reduced: bool) -> egui::Response {
    let size = Vec2::new(ui.available_width(), HIT);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let s = press_scale(ui, resp.id, resp.is_pointer_button_down_on(), reduced);
    let hover_t = anim_bool(
        ui,
        resp.id.with("hover"),
        resp.hovered() && !resp.is_pointer_button_down_on(),
        0.12,
        reduced,
        ease_color,
    );
    let r = Rect::from_center_size(rect.center(), rect.size() * s);
    let fill = lerp_c32(CHARCOAL, Color32::from_rgb(0x2e, 0x34, 0x3a), hover_t);
    ui.painter().rect_filled(r, CornerRadius::same(2), fill);
    ui.painter().rect_stroke(
        r,
        CornerRadius::same(2),
        Stroke::new(1.0_f32, lerp_c32(CREAM.gamma_multiply(0.55), CREAM, hover_t)),
        egui::StrokeKind::Middle,
    );
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::monospace(13.0),
        CREAM,
    );
    focus_ring(ui, &resp, r);
    resp
}

fn chip(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    on: bool,
    reduced: bool,
) -> egui::Response {
    let (resp, r, ink) = chip_frame(ui, width, on, reduced);
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, FontId::monospace(11.0), ink);
    resp
}

/// The chip's box and its states; returns the drawn rect and the ink colour
/// for whatever sits inside.
fn chip_frame(ui: &mut egui::Ui, width: f32, on: bool, reduced: bool) -> (egui::Response, Rect, Color32) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
    let s = press_scale(ui, resp.id, resp.is_pointer_button_down_on(), reduced);
    let on_t = anim_bool(ui, resp.id.with("on"), on, 0.16, reduced, ease_out_ui);
    let hover_t = anim_bool(
        ui,
        resp.id.with("hover"),
        resp.hovered() && !resp.is_pointer_button_down_on(),
        0.12,
        reduced,
        ease_color,
    );
    let r = Rect::from_center_size(rect.center(), rect.size() * s);
    let idle = Color32::from_rgb(0x0c, 0x0d, 0x10);
    let hover = Color32::from_rgb(0x1b, 0x20, 0x25);
    let fill = lerp_c32(lerp_c32(idle, hover, hover_t), CHARCOAL, on_t);
    let stroke = lerp_c32(CREAM.gamma_multiply(0.28), CREAM, on_t.max(hover_t * 0.45));
    ui.painter().rect_filled(r, CornerRadius::same(2), fill);
    ui.painter().rect_stroke(
        r,
        CornerRadius::same(2),
        Stroke::new(1.0_f32, stroke),
        egui::StrokeKind::Middle,
    );
    focus_ring(ui, &resp, r);
    (resp, r, lerp_c32(SAGE, CREAM, on_t))
}

/// Keyboard focus draws a teal ring just outside the control, distinct from
/// the cream outline that marks the selected one.
fn focus_ring(ui: &egui::Ui, resp: &egui::Response, r: Rect) {
    if resp.has_focus() {
        ui.painter().rect_stroke(r.expand(3.0), CornerRadius::same(3), Stroke::new(1.5_f32, TEAL), egui::StrokeKind::Middle);
    }
}

#[derive(Clone, Copy)]
enum MarkSymbol {
    Cells,
    Shaded,
    Chars,
}

/// A mark chip: a symbol drawn on a 12 by 8 pixel grid, then the name, so
/// the three marks differ at a glance and not only by word.
fn mark_chip(ui: &mut egui::Ui, width: f32, label: &str, symbol: MarkSymbol, on: bool, reduced: bool) -> egui::Response {
    let (resp, r, ink) = chip_frame(ui, width, on, reduced);
    let name = ui.painter().layout_no_wrap(label.to_owned(), FontId::monospace(11.0), ink);
    let (sym_w, gap) = (12.0, 6.0);
    let left = (r.center().x - (sym_w + gap + name.size().x) / 2.0).round();
    let top = (r.center().y - 4.0).round();
    let painter = ui.painter();
    let px = |x: f32, y: f32, w: f32, h: f32, c: Color32| {
        painter.rect_filled(Rect::from_min_size(Pos2::new(left + x, top + y), Vec2::new(w, h)), 0, c);
    };
    match symbol {
        // Three solid cells over three, one pixel apart.
        MarkSymbol::Cells => {
            for (x, y) in [(0., 0.), (4., 0.), (8., 0.), (0., 4.), (4., 4.), (8., 4.)] {
                px(x, y, 3.0, 3.0, ink);
            }
        }
        // The same cells stepping from dim to full.
        MarkSymbol::Shaded => {
            for (i, x) in [0., 4., 8.].into_iter().enumerate() {
                let c = ink.gamma_multiply(0.3 + 0.35 * i as f32);
                px(x, 0.0, 3.0, 3.0, c);
                px(x, 4.0, 3.0, 3.0, c);
            }
        }
        // Two set lines of type, the second one short.
        MarkSymbol::Chars => {
            for (x, w) in [(0., 3.), (4., 2.), (7., 5.)] {
                px(x, 0.0, w, 3.0, ink);
            }
            for (x, w) in [(0., 4.), (5., 3.)] {
                px(x, 5.0, w, 3.0, ink);
            }
        }
    }
    painter.galley(Pos2::new(left + sym_w + gap, r.center().y - name.size().y / 2.0), name, ink);
    resp
}

fn duo_picker(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    rgb: &mut [u8; 3],
    reduced: bool,
) -> bool {
    ui.allocate_ui_with_layout(
        Vec2::new(width, HIT),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_width(width);
            ui.set_max_width(width);
            let rect = ui.max_rect();
            let hover = ui.rect_contains_pointer(rect);
            let hover_t = anim_bool(ui, ui.id().with(label), hover, 0.12, reduced, ease_color);
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(2),
                lerp_c32(
                    Color32::from_rgb(0x0c, 0x0d, 0x10),
                    Color32::from_rgb(0x1b, 0x20, 0x25),
                    hover_t,
                ),
            );
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(2),
                Stroke::new(1.0_f32, lerp_c32(CREAM.gamma_multiply(0.28), CREAM, hover_t)),
                egui::StrokeKind::Middle,
            );
            ui.add_space(10.0);
            ui.label(
                RichText::new(label)
                    .family(FontFamily::Monospace)
                    .size(11.0)
                    .color(CREAM),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.0);
                ui.spacing_mut().interact_size = Vec2::splat(24.0);
                ui.color_edit_button_srgb(rgb).changed()
            })
            .inner
        },
    )
    .inner
}

fn archive_dial(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    display: String,
) -> bool {
    // egui applies spacing as each item lands, so the label row takes the tight gap.
    let item_y = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = space::LABEL;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .family(FontFamily::Monospace)
                .size(12.0)
                .color(CREAM),
        );
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(display)
                    .family(FontFamily::Monospace)
                    .size(12.0)
                    .color(AMBER),
            );
        });
    });
    ui.spacing_mut().item_spacing.y = item_y;
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), Sense::click_and_drag());
    let min = *range.start();
    let max = *range.end();
    let span = (max - min).max(f32::EPSILON);
    let t = ((*value - min) / span).clamp(0.0, 1.0);
    let p = ui.painter();
    p.rect_filled(rect, 0, Color32::from_rgb(0x0c, 0x0d, 0x10));
    let dragging = resp.dragged();
    let hover = resp.hovered() && !dragging;
    let stroke_c = if dragging {
        CREAM
    } else if hover {
        CREAM.gamma_multiply(0.45)
    } else {
        CREAM.gamma_multiply(0.22)
    };
    p.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, stroke_c),
        egui::StrokeKind::Inside,
    );
    let fill = Rect::from_min_size(rect.min, Vec2::new((rect.width() * t).max(2.0), rect.height()));
    p.rect_filled(fill, 0, TEAL.gamma_multiply(if dragging { 0.48 } else { 0.32 }));
    let x = rect.left() + rect.width() * t;
    p.rect_filled(
        Rect::from_center_size(
            Pos2::new(x, rect.center().y),
            Vec2::new(if dragging { 3.0 } else { 2.0 }, rect.height() - 2.0),
        ),
        0,
        CREAM,
    );

    if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let nt = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
            let nv = min + nt * span;
            if (nv - *value).abs() > f32::EPSILON {
                *value = nv;
                return true;
            }
        }
    }
    false
}

fn archive_dial_f32(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    decimals: usize,
) -> bool {
    let display = format!("{value:.decimals$}");
    archive_dial(ui, label, value, range, display)
}

fn archive_dial_u32(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
) -> bool {
    let mut f = *value as f32;
    let lo = *range.start() as f32;
    let hi = *range.end() as f32;
    let display = format!("{}", *value);
    let dragged = archive_dial(ui, label, &mut f, lo..=hi, display);
    let nv = f.round().clamp(lo, hi) as u32;
    if nv != *value {
        *value = nv;
        true
    } else {
        dragged && false
    }
}

fn fit_rect(avail: Rect, img_w: f32, img_h: f32) -> Rect {
    let ia = img_w.max(1.0) / img_h.max(1.0);
    let aa = avail.width() / avail.height().max(1.0);
    let size = if ia > aa {
        Vec2::new(avail.width(), avail.width() / ia)
    } else {
        Vec2::new(avail.height() * ia, avail.height())
    };
    Rect::from_center_size(avail.center(), size)
}

#[cfg(not(target_arch = "wasm32"))]
fn file_stem(path: &Path) -> String {
    path.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("image")
        .to_string()
}

fn reduced_motion(_ctx: &egui::Context) -> bool {
    if let Ok(v) = std::env::var("PREFERS_REDUCED_MOTION") {
        let v = v.to_ascii_lowercase();
        if matches!(v.as_str(), "1" | "true" | "yes") {
            return true;
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(window) = web_sys::window() {
            if let Ok(Some(mql)) = window.match_media("(prefers-reduced-motion: reduce)") {
                return mql.matches();
            }
        }
    }
    false
}

fn apply_theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.dark_mode = true;
    v.panel_fill = GROUND;
    v.window_fill = GROUND;
    v.extreme_bg_color = GROUND;
    v.faint_bg_color = Color32::from_rgb(0x1b, 0x20, 0x25);
    v.override_text_color = Some(CREAM);
    v.hyperlink_color = TEAL;
    v.warn_fg_color = TEAL;
    v.error_fg_color = CORAL;
    v.selection.bg_fill = TEAL.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0_f32, TEAL);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, CREAM);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, CREAM);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, CREAM);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, CREAM);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, CREAM);
    v.widgets.inactive.bg_fill = Color32::from_rgb(0x1b, 0x20, 0x25);
    v.widgets.hovered.bg_fill = Color32::from_rgb(0x2e, 0x36, 0x3c);
    v.widgets.active.bg_fill = Color32::from_rgb(0x1a, 0x3a, 0x3a);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x3a, 0x42, 0x48));
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, TEAL);
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, TEAL);
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        s.spacing.interact_size = Vec2::new(40.0, HIT);
        s.spacing.slider_width = 240.0;
        s.spacing.button_padding = Vec2::new(12.0, 8.0);
        s.interaction.tooltip_delay = 0.0;
        s.interaction.tooltip_grace_time = 0.0;
        s.animation_time = 0.12;
    });
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(bytes) = std::fs::read("/usr/share/fonts/noto/NotoSans-Regular.ttf") {
        fonts.font_data.insert(
            "ui".into(),
            std::sync::Arc::new(FontData::from_owned(bytes)),
        );
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "ui".into());
    }
    let mono = crate::io::mono_font_bytes();
    if let Some(bytes) = mono {
        fonts.font_data.insert(
            "mono_blocks".into(),
            std::sync::Arc::new(FontData::from_owned(bytes)),
        );
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "mono_blocks".into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("mono_blocks".into());
    }
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod drop_url_tests {
    use super::*;

    #[test]
    fn first_still_opens_in_the_lead_and_a_replacement_keeps_what_was_chosen() {
        let ctx = egui::Context::default();
        let mut app = App::blank(true);
        app.set_source(RgbaImage::from_pixel(60, 40, image::Rgba([90, 60, 40, 255])), "a".into(), &ctx);
        app.rebuild();
        assert!(app.settings == Style::lead() && app.style == Style::LEAD);
        assert_eq!(app.grid.cols, 500);

        app.apply_style(Style::Stipple);
        app.settings.cols = 200;
        let chosen = app.settings;
        app.set_source(RgbaImage::from_pixel(30, 50, image::Rgba([10, 10, 10, 255])), "b".into(), &ctx);
        app.rebuild();
        assert!(app.settings == chosen && app.style == Style::Stipple);
        assert_eq!(app.grid.cols, 200);
    }

    /// The web sidebar's style cards are fixed PNGs drawn from the same
    /// specimen, so every style shows the same subject. `STYLE_SPECIMENS=write`
    /// redraws them after a style changes.
    #[test]
    fn web_style_specimens_exist_for_every_style() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/styles");
        let write = std::env::var("STYLE_SPECIMENS").as_deref() == Ok("write");
        for style in Style::ALL {
            let path = dir.join(format!("{}.png", style.slug()));
            if write {
                let s = style.settings(96);
                let samples = ascii::sample_image(specimen(), &s);
                let (cols, rows, grid) = ascii::convert_samples(&samples, &s);
                let png = io::encode(io::ExportKind::Png, cols, rows, &grid, s.mark).unwrap();
                let full = image::load_from_memory(&png).unwrap();
                let card = full.resize_to_fill(384, 192, image::imageops::FilterType::Triangle);
                std::fs::create_dir_all(&dir).unwrap();
                card.save(&path).unwrap();
            }
            let card = image::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert_eq!((card.width(), card.height()), (384, 192), "{}", style.slug());
        }
    }

    #[test]
    fn style_cards_render_once_from_the_specimen() {
        let ctx = egui::Context::default();
        let mut app = App::blank(true);
        app.ensure_style_thumbs(&ctx);
        let cards = app.style_thumbs.clone().unwrap();
        assert_eq!(cards.len(), Style::ALL.len());
        app.set_source(RgbaImage::from_pixel(60, 40, image::Rgba([200, 10, 10, 255])), "a".into(), &ctx);
        app.rebuild();
        app.apply_style(Style::Hatch);
        app.ensure_style_thumbs(&ctx);
        assert!(Arc::ptr_eq(&cards, app.style_thumbs.as_ref().unwrap()), "an upload or a choice leaves the cards alone");
    }

    #[test]
    fn html_img_src_upgrades_pinterest_thumb() {
        let html = r#"<img src="//i.pinimg.com/236x/ab/cd/ef.jpg" alt="pin">"#;
        let urls = rank_drop_urls(urls_from_payload("text/html", html));
        assert_eq!(
            urls,
            vec!["https://i.pinimg.com/originals/ab/cd/ef.jpg".to_string()]
        );
    }

    #[test]
    fn html_srcset_prefers_pinimg_over_pin_page() {
        let html = concat!(
            r#"<a href="https://www.pinterest.com/pin/123">"#,
            r#"<img srcset="https://i.pinimg.com/236x/aa/bb/cc.jpg 236w, https://i.pinimg.com/736x/aa/bb/cc.jpg 736w" "#,
            r#"src="https://i.pinimg.com/236x/aa/bb/cc.jpg">"#,
            "</a>"
        );
        let urls = rank_drop_urls(urls_from_payload("text/html", html));
        assert_eq!(urls[0], "https://i.pinimg.com/originals/aa/bb/cc.jpg");
        assert!(!urls.iter().any(|u| u.contains("pinterest.com/pin/")));
    }

    #[test]
    fn html_pin_media_attr_is_used() {
        let html = r#"<img data-pin-media="https://i.pinimg.com/236x/ab/cd/ef.jpg">"#;
        let urls = rank_drop_urls(urls_from_payload("text/html", html));
        assert_eq!(urls[0], "https://i.pinimg.com/originals/ab/cd/ef.jpg");
    }

    #[test]
    fn uri_list_skips_comments_and_pages() {
        let raw = "# comment\nhttps://i.pinimg.com/474x/de/ad/be.jpg\nhttps://www.pinterest.com/pin/99/\n";
        let urls = rank_drop_urls(urls_from_payload("text/uri-list", raw));
        assert_eq!(urls[0], "https://i.pinimg.com/originals/de/ad/be.jpg");
    }

    #[test]
    fn pinterest_candidates_try_proxy_and_smaller_size() {
        let c = fetch_candidates(&["https://i.pinimg.com/originals/ab/cd/ef.jpg".to_string()]);
        let orig = "https://i.pinimg.com/originals/ab/cd/ef.jpg";
        assert_eq!(c[0].0, orig);
        assert_eq!(
            c[1],
            (
                "https://wsrv.nl/?url=https%3A%2F%2Fi.pinimg.com%2Foriginals%2Fab%2Fcd%2Fef.jpg"
                    .to_string(),
                orig.to_string()
            )
        );
        assert_eq!(c[2].0, "https://i.pinimg.com/736x/ab/cd/ef.jpg");
        assert!(c[3].0.starts_with("https://wsrv.nl/?url=") && c[3].0.contains("736x"));
        assert_eq!(still_name_from_url(&c[1].1), "ef.jpg");
    }

    #[test]
    fn data_and_blob_urls_are_never_proxied() {
        let c = fetch_candidates(&["data:image/png;base64,AAAA".to_string(), "blob:x".to_string()]);
        assert_eq!(c.len(), 2);
        assert!(c.iter().all(|(u, _)| !u.contains("wsrv.nl")));
    }

    #[test]
    fn rejects_javascript_and_bare_paths() {
        assert!(normalize_drop_url("javascript:alert(1)").is_none());
        assert!(normalize_drop_url("/local/photo.jpg").is_none());
        assert!(normalize_drop_url("").is_none());
    }

    #[test]
    fn html_page_bytes_are_rejected() {
        assert!(looks_like_html_page(b"<!DOCTYPE html><html>"));
        assert!(!looks_like_html_page(b"\xff\xd8\xff\xe0"));
    }

    #[test]
    fn still_name_strips_query() {
        assert_eq!(
            still_name_from_url("https://i.pinimg.com/originals/ab/cd/ef.jpg?foo=1"),
            "ef.jpg"
        );
    }
}

#[cfg(test)]
mod perf_bench {
    use super::*;
    use std::time::Instant;

    fn photo(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            let n = (x.wrapping_mul(2654435761) ^ y.wrapping_mul(40503)) % 64;
            image::Rgba([((x * 255) / w) as u8, ((y * 255) / h) as u8, (n * 3) as u8, 255])
        })
    }

    fn frame_ms(ctx: &egui::Context, mut paint: impl FnMut(&egui::Ui, Rect)) -> f64 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 1000.0))),
            ..Default::default()
        };
        let t = Instant::now();
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let r = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(1200.0, 900.0));
                paint(ui, r);
            });
        });
        let _ = ctx.tessellate(out.shapes, out.pixels_per_point);
        t.elapsed().as_secs_f64() * 1000.0
    }

    #[test]
    #[ignore]
    fn bench_pipeline() {
        let img = ascii::working_copy(photo(4000, 3000));
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        for cols in [80u32, 150, 400, 700] {
            for mark in [Mark::Cells, Mark::Chars] {
                let mut s = Settings::default();
                ascii::Look::Visor.apply(&mut s);
                s.cols = cols;
                s.mark = mark;
                let t = Instant::now();
                let samples = ascii::sample_image(&img, &s);
                let sample_ms = t.elapsed().as_secs_f64() * 1000.0;
                let t = Instant::now();
                let (c, r, grid) = ascii::convert_samples(&samples, &s);
                let convert_ms = t.elapsed().as_secs_f64() * 1000.0;
                // first frame (layout) and steady frame (cached)
                let mut cache: Option<Arc<egui::Mesh>> = None;
                let mut tex: Option<egui::TextureHandle> = None;
                let mut draw = |ui: &egui::Ui, rect: Rect| {
                    if mark == Mark::Cells {
                        let size = [rect.width() as usize, rect.height() as usize];
                        let tex = tex.get_or_insert_with(|| preview_texture(ui.ctx(), c, r, &grid, size));
                        paint_texture(ui, rect, tex);
                    } else {
                        let m = cache.get_or_insert_with(|| Arc::new(glyph_mesh(ui, rect, c, r, &grid)));
                        ui.painter().add(egui::Shape::Mesh(m.clone()));
                    }
                };
                let first = frame_ms(&ctx, &mut draw);
                let steady = (0..5).map(|_| frame_ms(&ctx, &mut draw)).sum::<f64>() / 5.0;
                if mark == Mark::Cells {
                    // The same 1200x900 preview on a 2x display.
                    let t = Instant::now();
                    let _ = io::cells_rgba_at(c, r, &grid, 2400, 1800);
                    println!("cols {cols:>3} cells at 2400x1800: {:7.2}ms", t.elapsed().as_secs_f64() * 1000.0);
                }
                println!(
                    "cols {cols:>3} {:>5}: {}x{} sample {sample_ms:6.2}ms convert {convert_ms:6.2}ms frame1 {first:7.2}ms steady {steady:7.2}ms",
                    if mark == Mark::Cells { "cells" } else { "chars" }, c, r
                );
            }
        }
    }
}

#[cfg(test)]
mod export_fidelity_tests;

#[cfg(test)]
mod glyph_mesh_tests {
    use super::*;

    fn uploaded(ctx: &egui::Context, input: egui::RawInput, mut upload: impl FnMut(&egui::Context) -> egui::TextureHandle) -> egui::ColorImage {
        let mut texture = None;
        let frame = ctx.run(input, |ctx| texture = Some(upload(ctx)));
        let id = texture.unwrap().id();
        let (_, delta) = frame.textures_delta.set.iter().find(|(key, _)| *key == id).unwrap();
        let egui::ImageData::Color(image) = &delta.image;
        (**image).clone()
    }

    /// Draws the preview once and returns every texture it uploaded.
    fn preview_uploads(ctx: &egui::Context, app: &mut App, rect: Rect) -> Vec<egui::ColorImage> {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
            ..Default::default()
        };
        let frame = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| paint_preview(ui, rect, app));
        });
        frame.textures_delta.set.into_iter()
            .filter(|(id, _)| *id != egui::TextureId::default())
            .map(|(_, delta)| match delta.image { egui::ImageData::Color(image) => (*image).clone() })
            .collect()
    }

    #[test]
    fn going_back_to_a_style_redraws_nothing_and_a_new_one_draws_its_own_cells() {
        let ctx = egui::Context::default();
        let mut app = App::blank(true);
        let still = RgbaImage::from_fn(160, 120, |x, y| image::Rgba([(x * 255 / 160) as u8, (y * 2) as u8, ((x ^ y) * 5 % 256) as u8, 255]));
        app.set_source(still.clone(), "a.png".into(), &ctx);
        let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), egui::vec2(300.0, 225.0));
        let cells_styles: Vec<Style> = Style::ALL.iter().copied().filter(|s| s.settings(240).mark == Mark::Cells).collect();
        assert!(cells_styles.len() >= 3, "too few cell styles to switch between");

        // What a fresh conversion at these settings would put on screen.
        let fresh = |app: &App| {
            let (c, r, cells) = ascii::convert(&still, &app.settings);
            uploaded(&egui::Context::default(), egui::RawInput::default(), |ctx| preview_texture(ctx, c, r, &cells, [300, 225]))
        };
        let show = |app: &mut App, style: Style| {
            app.settings = style.settings(240);
            app.rebuild();
            preview_uploads(&ctx, app, rect)
        };
        for &style in &cells_styles[..3] {
            let up = show(&mut app, style);
            assert_eq!(up.len(), 1, "{} uploads", style.name());
            let want = fresh(&app);
            assert!(up[0] == want, "{} preview differs from a fresh conversion", style.name());
        }
        for &style in cells_styles[..3].iter().rev() {
            assert!(show(&mut app, style).is_empty(), "{} redrawn on return", style.name());
        }
        // A new setting after those returns gets a new result with its own pixels.
        app.settings.tone_gamma = 1.7;
        app.rebuild();
        let up = preview_uploads(&ctx, &mut app, rect);
        assert_eq!(up.len(), 1);
        let want = fresh(&app);
        assert!(up[0] == want, "new setting shows another result's preview");

        // Resizing redraws only the result on screen.
        let wider = Rect::from_min_size(rect.min, egui::vec2(360.0, 270.0));
        assert_eq!(preview_uploads(&ctx, &mut app, wider).len(), 1);
        assert!(preview_uploads(&ctx, &mut app, wider).is_empty());
    }

    #[test]
    fn every_card_texture_stays_card_sized() {
        let ctx = egui::Context::default();
        let mut app = App::blank(true);
        app.ensure_style_thumbs(&ctx);
        for t in app.style_thumbs.as_ref().unwrap().iter() {
            let [w, h] = t.mosaic.size();
            assert!(w.max(h) <= THUMB_TEXTURE_SIDE, "card texture {w}x{h}");
        }
    }

    #[test]
    fn stipple_preview_keeps_dot_gutters() {
        let ctx = egui::Context::default();
        let grid = [Cell { ch: ascii::STIPPLE_DOT, color: [240, 230, 210] }];
        let mut texture = None;
        let frame = ctx.run(egui::RawInput::default(), |ctx| {
            texture = Some(mosaic_texture(ctx, "stipple", 1, 1, &grid, usize::MAX));
        });
        let id = texture.unwrap().id();
        let (_, delta) = frame.textures_delta.set.iter().find(|(key, _)| *key == id).unwrap();
        let egui::ImageData::Color(image) = &delta.image;
        assert_eq!(image.size, [3, 3]);
        assert_eq!(image.pixels.iter().filter(|&&px| px != GROUND).count(), 4);
        assert_eq!(image.pixels[2], GROUND);
        assert_eq!(image.pixels[6], GROUND);
    }

    #[test]
    fn glyph_mesh_stamps_one_glyph_per_inked_cell() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        let grid: Vec<Cell> = (0..12)
            .map(|i| Cell { ch: if i % 3 == 0 { ' ' } else { '█' }, color: [200, 10, 10] })
            .collect();
        let mut info = None;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(240.0, 60.0));
                let m = glyph_mesh(ui, rect, 4, 3, &grid);
                let b = m.calc_bounds();
                assert!(m.vertices.iter().all(|v| (0.0..=1.0).contains(&v.uv.x) && (0.0..=1.0).contains(&v.uv.y)), "uvs normalized");
                info = Some((m.vertices.len(), m.indices.len(), m.is_valid(), b, m.vertices.first().map(|v| v.color)));
            });
        });
        let (v, i, valid, bounds, color) = info.unwrap();
        println!("verts {v} idx {i} valid {valid} bounds {bounds:?} color {color:?}");
        assert!(valid && v >= 8 * 4 && i >= 8 * 6);
        // Glyphs fill their 60x20 cells, so ink spans the whole 240x60 rect.
        assert!((bounds.right() - 250.0).abs() < 1.5, "right edge {bounds:?}");
        assert!((bounds.left() - 10.0).abs() < 1.5, "left edge {bounds:?}");
        assert!((bounds.height() - 60.0).abs() < 1.5, "height {bounds:?}");
        let uv_max = ctx.fonts(|f| f.font_image_size());
        assert!(uv_max[0] > 1, "atlas size {uv_max:?}");
        assert_eq!(color, Some(Color32::from_rgb(200, 10, 10)));
    }
}
