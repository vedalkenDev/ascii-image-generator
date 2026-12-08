#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ascii;
mod design_system;
mod first_look;
mod inbox;
mod io;
mod panel;
mod specimen;

use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::thread;

use ascii::{Cell, ColorKind, Look, Mark, Preset, Settings};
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
    Busy(&'static str),
    /// A choice made on the page's semantic controls.
    Command(panel::Command),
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

/// What a cached Chars mesh depends on. Glyph UVs point into egui's font
/// atlas, which grows as new sizes rasterize and is rebuilt (fill drops) when
/// nearly full or when the display scale changes.
#[derive(Clone, Copy, PartialEq)]
struct PreviewKey {
    grid_gen: u64,
    rect: Rect,
    ppp: f32,
    atlas_size: [usize; 2],
    atlas_fill: f32,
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

/// Alternative cards under the preview are larger, so they sample finer.
const ALT_COLS: u32 = 64;
/// Characters on an alternative card stay legible at this width.
const ALT_CHAR_COLS: u32 = 30;

fn alt_cols(mark: Mark) -> u32 {
    if mark == Mark::Chars { ALT_CHAR_COLS } else { ALT_COLS }
}

/// Room under the preview for the alternatives row.
const ALT_STRIP_H: f32 = 84.0;

/// Glyphs narrower than this blur into the ground, so a thumbnail that small
/// shows each cell's colour instead.
const MIN_THUMB_GLYPH_W: f32 = 3.0;

/// Cards are a few hundred points across, so a paper card's texture stays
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
    settings: Settings,
    tune_open: bool,
    look: Look,
    source: Option<RgbaImage>,
    source_name: String,
    grid: Vec<Cell>,
    cols: u32,
    rows: u32,
    dirty: bool,
    error: Option<String>,
    reduced_motion: bool,
    motion_checked_at: f64,
    jobs_tx: Sender<Job>,
    jobs_rx: Receiver<Job>,
    busy: Option<&'static str>,
    grid_gen: u64,
    source_gen: u64,
    preview: Option<(PreviewKey, Arc<egui::Mesh>)>,
    /// Keyed by grid and the device pixels it was drawn at.
    mosaic: Option<(u64, [usize; 2], egui::TextureHandle)>,
    /// One per look, in `Look::ALL` order, drawn from the fixed specimen so
    /// they exist before any upload and never depend on what was uploaded.
    thumbs: Option<(Settings, Arc<Vec<Thumb>>)>,
    /// One per preset, in `Preset::ALL` order, also from the specimen. Built
    /// once.
    preset_thumbs: Option<Arc<Vec<Thumb>>>,
    /// One per `first_look::alternatives()` card under the preview.
    alt_thumbs: Option<(u64, Arc<Vec<Thumb>>)>,
    samples: Option<(u64, u32, Mark, ascii::Samples)>,
    /// Specimen samples depend on the mark and Ink's finer sampling.
    thumb_samples: Option<(Mark, bool, ascii::Samples)>,
    notice: Option<String>,
    /// The web build's last saved file, kept downloadable from the panel.
    last_export: Option<panel::Export>,
}

/// The test still every look and preset card shows, built once.
fn specimen() -> &'static RgbaImage {
    static STILL: std::sync::OnceLock<RgbaImage> = std::sync::OnceLock::new();
    STILL.get_or_init(specimen::still)
}

fn thumbnail_settings(current: &Settings, look: Look) -> Settings {
    let mut settings = *current;
    if settings.look != look {
        let colour = settings.color_kind;
        look.apply(&mut settings);
        if look != Look::InkPaper { settings.color_kind = colour; }
    }
    settings.cols = thumb_cols(settings.mark);
    settings
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx);
        let app = Self::blank(reduced_motion(&cc.egui_ctx));
        #[cfg(target_arch = "wasm32")]
        {
            install_web_still_hooks(app.jobs_tx.clone(), cc.egui_ctx.clone());
            panel::web::install(app.jobs_tx.clone(), cc.egui_ctx.clone());
        }
        app
    }

    fn blank(reduced_motion: bool) -> Self {
        let (jobs_tx, jobs_rx) = mpsc::channel();
        // Every still opens in the lead unless something was chosen first;
        // a later still keeps whatever is chosen then.
        let settings = first_look::lead();
        Self {
            settings,
            tune_open: false,
            look: settings.look,
            source: None,
            source_name: String::new(),
            grid: Vec::new(),
            cols: 0,
            rows: 0,
            dirty: false,
            error: None,
            reduced_motion,
            motion_checked_at: 0.0,
            jobs_tx,
            jobs_rx,
            busy: None,
            grid_gen: 0,
            source_gen: 0,
            preview: None,
            mosaic: None,
            thumbs: None,
            preset_thumbs: None,
            alt_thumbs: None,
            samples: None,
            thumb_samples: None,
            notice: None,
            last_export: None,
        }
    }

    fn set_source(&mut self, img: RgbaImage, name: String, _ctx: &egui::Context) {
        self.source = Some(ascii::working_copy(img));
        self.source_name = name;
        self.error = None;
        self.notice = None;
        self.source_gen = self.source_gen.wrapping_add(1);
        self.dirty = true;
    }

    fn apply_look(&mut self, look: Look) {
        if self.look == look {
            return;
        }
        let colour = self.settings.color_kind;
        self.look = look;
        look.apply(&mut self.settings);
        if look != Look::InkPaper { self.settings.color_kind = colour; }
        self.dirty = true;
    }

    /// Replaces every setting at once and keeps the still, so the result
    /// does not depend on what was set before, and every control stays live.
    fn apply_preset(&mut self, preset: Preset) {
        self.apply_settings(preset.settings());
    }

    fn apply_settings(&mut self, settings: Settings) {
        self.settings = settings;
        self.look = settings.look;
        self.dirty = true;
    }

    fn ensure_preset_thumbs(&mut self, ctx: &egui::Context) {
        if self.preset_thumbs.is_none() {
            let settings = Preset::ALL.map(|p| Settings { cols: thumb_cols(p.settings().mark), ..p.settings() });
            let cards = fixed_thumbs(ctx, specimen(), settings);
            self.preset_thumbs = Some(Arc::new(cards));
        }
    }

    /// Fixed treatments on the still itself, so only a new still rebuilds them.
    fn ensure_alt_thumbs(&mut self, ctx: &egui::Context) {
        if self.alt_thumbs.as_ref().is_some_and(|(g, _)| *g == self.source_gen) {
            return;
        }
        let Some(img) = &self.source else {
            self.alt_thumbs = None;
            return;
        };
        let cards = fixed_thumbs(ctx, img, first_look::alternatives().map(|(_, s)| Settings { cols: alt_cols(s.mark), ..s }));
        self.alt_thumbs = Some((self.source_gen, Arc::new(cards)));
    }

    fn ensure_thumbs(&mut self, ctx: &egui::Context) {
        let mut state = self.settings;
        state.cols = thumb_cols(state.mark);
        if self.thumbs.as_ref().is_some_and(|(k, _)| *k == state) {
            return;
        }
        let img = specimen();
        let skey = (state.mark, state.look == Look::InkPaper);
        if !self.thumb_samples.as_ref().is_some_and(|(m, ink, _)| (*m, *ink) == skey) {
            self.thumb_samples = Some((skey.0, skey.1, ascii::sample_image(img, &state)));
        }
        let samples = &self.thumb_samples.as_ref().unwrap().2;
        let cards = Look::ALL
            .iter()
            .map(|look| {
                let settings = thumbnail_settings(&state, *look);
                if (settings.mark, settings.look == Look::InkPaper) != skey {
                    Thumb::new(ctx, &ascii::sample_image(img, &settings), &settings)
                } else {
                    Thumb::new(ctx, samples, &settings)
                }
            })
            .collect();
        self.thumbs = Some((state, Arc::new(cards)));
    }

    fn rebuild(&mut self) {
        if let Some(img) = &self.source {
            let key = (self.source_gen, ascii::sampling_cols(&self.settings), self.settings.mark);
            if !self.samples.as_ref().is_some_and(|(source, cols, mark, _)| {
                (*source, *cols, *mark) == key
            }) {
                self.samples = Some((key.0, key.1, key.2, ascii::sample_image(img, &self.settings)));
            }
            let (_, _, _, samples) = self.samples.as_ref().unwrap();
            let (cols, rows, grid) = ascii::convert_samples(samples, &self.settings);
            self.cols = cols;
            self.rows = rows;
            self.grid = grid;
            self.grid_gen = self.grid_gen.wrapping_add(1);
            self.preview = None;
        }
        self.dirty = false;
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
                    self.notice = Some(format!("saved {name}"));
                    self.error = None;
                }
                Job::Busy(s) => {
                    self.busy = Some(s);
                    self.error = None;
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

    fn copy_txt(&mut self, ctx: &egui::Context) {
        if self.grid.is_empty() {
            self.error = Some("Load a still first.".into());
            return;
        }
        ctx.copy_text(io::to_txt(self.cols, self.rows, &self.grid));
        self.notice = Some("copied text".into());
        self.error = None;
    }

    fn export_grid(&self, _kind: io::ExportKind) -> (u32, u32, Vec<Cell>) {
        (self.cols, self.rows, self.grid.clone())
    }

    fn copy_image(&mut self, ctx: &egui::Context) {
        if self.grid.is_empty() {
            self.error = Some("Load a still first.".into());
            return;
        }
        let mark = self.settings.mark;
        #[cfg(target_arch = "wasm32")]
        {
            match io::to_png(self.cols, self.rows, &self.grid, mark) {
                Ok(bytes) => match web_copy_png(&bytes, self.jobs_tx.clone()) {
                    Ok(()) => {
                        self.notice = Some("copied image".into());
                        self.error = None;
                        ctx.request_repaint();
                        ctx.request_repaint_after(std::time::Duration::from_millis(250));
                    }
                    Err(e) => self.error = Some(e),
                },
                Err(e) => self.error = Some(e),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            match native_copy_image(self.cols, self.rows, &self.grid, mark) {
                Ok(()) => {
                    self.notice = Some("copied image".into());
                    self.error = None;
                    ctx.request_repaint();
                }
                Err(e) => self.error = Some(e),
            }
        }
    }

    fn save_export(&mut self, kind: io::ExportKind) {
        if self.busy.is_some() {
            return;
        }
        if self.grid.is_empty() {
            self.error = Some("Load a still first.".into());
            return;
        }
        let stem = Path::new(&self.source_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("ascii")
            .to_string();
        let name = format!("{stem}.{}", kind.ext());
        let (cols, rows, grid) = self.export_grid(kind);
        let mark = self.settings.mark;
        #[cfg(target_arch = "wasm32")]
        {
            match io::encode(kind, cols, rows, &grid, mark) {
                Ok(bytes) => match web_download(&name, kind.mime(), &bytes) {
                    Ok(url) => {
                        self.notice = Some(format!("saved {name}"));
                        self.error = None;
                        let detail = panel::describe(kind, &bytes, cols, rows);
                        let previous = self.last_export.replace(panel::Export { name, detail, url });
                        if let Some(previous) = previous {
                            let _ = web_sys::Url::revoke_object_url(&previous.url);
                        }
                    }
                    Err(e) => self.error = Some(e),
                },
                Err(e) => self.error = Some(e),
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.busy = Some("Exporting…");
            spawn_save(
                self.jobs_tx.clone(),
                kind,
                name,
                cols,
                rows,
                grid,
                mark,
            );
        }
    }

    fn paint_controls(
        &mut self,
        ui: &mut egui::Ui,
        thumbs: Option<&[Thumb]>,
        preset_thumbs: Option<&[Thumb]>,
        reduced: bool,
        busy: Option<&'static str>,
    ) {
        ui.spacing_mut().item_spacing = Vec2::splat(space::ITEM);
        // Every control here sizes itself, so rows hug their content instead
        // of padding to the theme's 40pt minimum and hiding the rhythm.
        ui.spacing_mut().interact_size.y = 0.0;
        ui.add_space(4.0);
        archive_plate(
            ui,
            reduced,
            &self.source_name,
            self.cols,
            self.rows,
        );
        let open_label = match busy {
            Some("Opening…") => "Opening…",
            Some("Decoding…") => "Decoding…",
            Some("Fetching…") => "Fetching…",
            _ => {
                if self.source.is_none() {
                    "Choose still"
                } else {
                    "Change still"
                }
            }
        };
        if press_button(ui, open_label, reduced).clicked() {
            self.open_dialog();
        }
        if let Some(err) = &self.error {
            ui.label(RichText::new(err).color(CORAL).size(12.0));
        } else if let Some(note) = &self.notice {
            ui.label(
                RichText::new(note)
                    .family(FontFamily::Monospace)
                    .color(SAGE)
                    .size(12.0),
            );
        }

        let gap = space::ITEM;
        let full = ui.available_width();
        // The preset that matches the settings exactly is the selected one,
        // so a tweak afterwards clears the highlight instead of going stale.
        let active = Preset::matching(&self.settings);
        section(ui, "Preset", active.map(Preset::name));
        // Two across; a lone last card spans the row, as in the Look grid.
        for (r, row) in Preset::ALL.chunks(2).enumerate() {
            let w = (full - gap * (row.len() - 1) as f32) / row.len() as f32;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (j, preset) in row.iter().enumerate() {
                    let thumb = preset_thumbs.map(|cards| &cards[r * 2 + j]);
                    if preset_chip(ui, w, *preset, active == Some(*preset), thumb, reduced).clicked() {
                        self.apply_preset(*preset);
                    }
                }
            });
        }

        section(ui, "Look", None);
        let mut first = 0;
        for row in Look::ALL.chunks(3) {
            // A short last row splits the full width so the grid keeps its edges.
            let w = (full - gap * (row.len() - 1) as f32) / row.len() as f32;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (i, look) in row.iter().enumerate() {
                    let thumb = thumbs.map(|cards| &cards[first + i]);
                    if look_card(ui, w, *look, self.look == *look, thumb, reduced).clicked() {
                        self.apply_look(*look);
                    }
                }
            });
            first += row.len();
        }
        if self.look != Look::InkPaper {
            // Mark refines the look, so it sits apart from the card grid.
            ui.add_space(space::CONTROL - space::ITEM);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let w = (ui.available_width() - gap * 2.0) / 3.0;
                let marks = [
                    ("Cells", MarkSymbol::Cells, Mark::Cells, false),
                    ("Shaded", MarkSymbol::Shaded, Mark::Cells, true),
                    ("Chars", MarkSymbol::Chars, Mark::Chars, false),
                ];
                for (label, symbol, mark, shaded) in marks {
                    let on = self.settings.mark == mark
                        && (mark == Mark::Chars || self.settings.shade_cells == shaded);
                    if mark_chip(ui, w, label, symbol, on, reduced).clicked() && !on {
                        self.settings.mark = mark;
                        if mark == Mark::Cells {
                            self.settings.shade_cells = shaded;
                        }
                        self.thumbs = None;
                        self.dirty = true;
                    }
                }
            });

            section(ui, "Colour", Some(self.settings.color_kind.name()));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let w = (ui.available_width() - 4.0 * (COLOURS.len() as f32 - 1.0)) / COLOURS.len() as f32;
                for kind in COLOURS {
                    if swatch(ui, w, &self.settings, kind, self.settings.color_kind == kind, reduced)
                        .on_hover_text(kind.name())
                        .clicked()
                    {
                        self.settings.color_kind = kind;
                        self.dirty = true;
                    }
                }
            });

        }
        section(ui, "Detail", None);
        if archive_dial_u32(ui, "columns", &mut self.settings.cols, ascii::COLUMNS) {
            self.dirty = true;
        }

        section(ui, "Tune", None);
        if chip(
            ui,
            ui.available_width(),
            if self.tune_open { "Hide tuning" } else { "Show tuning" },
            self.tune_open,
            reduced,
        )
        .clicked()
        {
            self.tune_open = !self.tune_open;
        }
        if self.tune_open {
            ui.scope(|ui| self.paint_tuning(ui, reduced));
        }

        section(ui, "Save", None);
        for row in [
            [io::ExportKind::Png, io::ExportKind::Svg, io::ExportKind::Txt],
            [io::ExportKind::Jpeg, io::ExportKind::Webp, io::ExportKind::Ansi],
        ] {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let w = (ui.available_width() - gap * 2.0) / 3.0;
                for kind in row {
                    if chip(ui, w, kind.label(), false, reduced).clicked() {
                        self.save_export(kind);
                    }
                }
            });
        }
        // Clipboard actions are a separate destination from file formats.
        ui.add_space(space::CONTROL - space::ITEM);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let w = (ui.available_width() - gap) / 2.0;
            if chip(ui, w, "Copy text", false, reduced).clicked() {
                self.copy_txt(ui.ctx());
            }
            if chip(ui, w, "Copy image", false, reduced).clicked() {
                self.copy_image(ui.ctx());
            }
        });
    }

    /// The still in each contrasting treatment, one click from the preview,
    /// and the save that most visits end with.
    fn paint_alternatives(&mut self, ui: &mut egui::Ui, strip: Rect, reduced: bool) {
        let alts = first_look::alternatives();
        let cards = self.alt_thumbs.as_ref().map(|(_, cards)| cards.clone());
        let gap = space::ITEM;
        let save_w = 112.0_f32.min(strip.width() * 0.25);
        let card_w = ((strip.width() - save_w - gap * alts.len() as f32) / alts.len() as f32).min(150.0);
        for (i, (name, settings)) in alts.iter().enumerate() {
            let rect = Rect::from_min_size(
                strip.min + Vec2::new(i as f32 * (card_w + gap), 0.0),
                Vec2::new(card_w, strip.height()),
            );
            let thumb = cards.as_ref().map(|cards| &cards[i]);
            if alternative_card(ui, rect, name, self.settings == *settings, thumb, reduced).clicked() {
                self.apply_settings(*settings);
            }
        }
        let save = Rect::from_min_size(
            Pos2::new(strip.max.x - save_w, strip.min.y + (strip.height() - HIT) * 0.5),
            Vec2::new(save_w, HIT),
        );
        let saving = ui
            .scope_builder(egui::UiBuilder::new().max_rect(save), |ui| press_button(ui, "Save PNG", reduced))
            .inner;
        if saving.clicked() {
            self.save_export(io::ExportKind::Png);
        }
    }

    /// Everything that refines a result rather than choosing it.
    fn paint_tuning(&mut self, ui: &mut egui::Ui, reduced: bool) {
        let mut changed = false;
        ui.spacing_mut().item_spacing.y = space::CONTROL;
        let look = self.look;
        for group in panel::tuning(&self.settings) {
            subhead(ui, group.heading);
            let mut duo = Vec::new();
            for item in group.items {
                match item {
                    panel::Tune::Dial(dial) => {
                        let value = dial.value(&mut self.settings);
                        changed |= archive_dial_f32(ui, dial.label(look), value, dial.range(look), 2);
                    }
                    panel::Tune::Switch(switch) => {
                        let value = switch.value(&mut self.settings);
                        changed |= toggle_with_help(ui, switch.label(), value, switch.help(), reduced);
                    }
                    panel::Tune::Duo(side) => duo.push(side),
                }
            }
            if !duo.is_empty() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::ITEM;
                    let w = (ui.available_width() - space::ITEM) / 2.0;
                    for side in duo {
                        changed |= duo_picker(ui, w, side.label(), side.value(&mut self.settings), reduced);
                    }
                });
            }
        }

        ui.add_space(space::SUBGROUP);
        if chip(ui, ui.available_width(), "Reset tuning", false, reduced).clicked() {
            reset_tuning(&mut self.settings);
            changed = true;
        }
        if changed {
            self.dirty = true;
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

/// Returns tuning to the look's own defaults. Look, mark, palette, density
/// and Duo colours are choices, not tuning, so they stay.
fn reset_tuning(s: &mut Settings) {
    let fresh = Settings::default();
    let (look, colour, mark, shade, cols) = (s.look, s.color_kind, s.mark, s.shade_cells, s.cols);
    let (ink, paper) = (s.duo_ink, s.duo_paper);
    look.apply(s);
    s.color_kind = colour;
    s.mark = mark;
    s.shade_cells = shade;
    s.cols = cols;
    s.duo_ink = ink;
    s.duo_paper = paper;
    s.visor_texture = fresh.visor_texture;
    s.invert = fresh.invert;
    s.filter_strength = fresh.filter_strength;
    s.spectrum_shift = fresh.spectrum_shift;
    s.spectrum_range = fresh.spectrum_range;
    s.spectrum_mix = fresh.spectrum_mix;
    // Every starting point the app offers stretches levels except Ink, so a
    // reset lands on what that look opened with rather than a darker raw still.
    s.auto_levels = look != Look::InkPaper;
    s.tone_brightness = fresh.tone_brightness;
    s.tone_contrast = fresh.tone_contrast;
    s.tone_gamma = fresh.tone_gamma;
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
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
        let reduced = self.reduced_motion;
        let busy = self.busy;
        let narrow = ctx.screen_rect().width() < 760.0;
        self.ensure_thumbs(ctx);
        self.ensure_preset_thumbs(ctx);
        self.ensure_alt_thumbs(ctx);
        let thumbs = self.thumbs.as_ref().map(|(_, cards)| cards.clone());
        let preset_thumbs = self.preset_thumbs.clone();
        let chrome = Frame::new()
            .fill(GROUND)
            .inner_margin(Margin::same(14))
            .stroke(Stroke::NONE);

        if narrow {
            let h = (ctx.screen_rect().height() * 0.50).clamp(260.0, 430.0);
            egui::TopBottomPanel::bottom("controls")
                .resizable(false)
                .exact_height(h)
                .show_separator_line(false)
                .frame(chrome)
                .show(ctx, |ui| {
                    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            self.paint_controls(
                                ui,
                                thumbs.as_deref().map(Vec::as_slice),
                                preset_thumbs.as_deref().map(Vec::as_slice),
                                reduced,
                                busy,
                            );
                        });
                });
        } else {
            egui::SidePanel::right("controls")
                .resizable(false)
                .exact_width(320.0)
                .show_separator_line(false)
                .frame(chrome)
                .show(ctx, |ui| {
                    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            self.paint_controls(
                                ui,
                                thumbs.as_deref().map(Vec::as_slice),
                                preset_thumbs.as_deref().map(Vec::as_slice),
                                reduced,
                                busy,
                            );
                        });
                });
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(GROUND).inner_margin(Margin::same(16)))
            .show(ctx, |ui| {
                let avail = ui.available_rect_before_wrap();
                if self.source.is_none() {
                    let (resp, painter) = ui.allocate_painter(avail.size(), Sense::click());
                    painter.rect_filled(
                        resp.rect,
                        CornerRadius::same(4),
                        Color32::from_rgb(0x10, 0x11, 0x14),
                    );
                    painter.rect_stroke(
                        resp.rect.shrink(10.0),
                        CornerRadius::ZERO,
                        Stroke::new(1.0_f32, CREAM.gamma_multiply(0.35)),
                        egui::StrokeKind::Inside,
                    );
                    let c = resp.rect.center();
                    let (title, sub) = if busy.is_some() {
                        ("Reading still", "the archive is decoding")
                    } else {
                        ("No still loaded", "drop a photo here, or click to choose")
                    };
                    painter.text(
                        c - Vec2::new(0.0, 14.0),
                        egui::Align2::CENTER_CENTER,
                        title,
                        FontId::monospace(16.0),
                        CREAM,
                    );
                    painter.text(
                        c + Vec2::new(0.0, 12.0),
                        egui::Align2::CENTER_CENTER,
                        sub,
                        FontId::monospace(13.0),
                        CREAM.gamma_multiply(0.55),
                    );
                    if resp.clicked() {
                        self.open_dialog();
                    }
                    return;
                }

                let img = self.source.as_ref().unwrap();
                let (image_area, strip) = avail.split_top_bottom_at_y(avail.max.y - ALT_STRIP_H);
                let fit = fit_rect(image_area, img.width() as f32, img.height() as f32);
                ui.allocate_rect(avail, Sense::hover());
                paint_preview(ui, fit, self);
                self.paint_alternatives(ui, strip.with_min_y(strip.min.y + 12.0), reduced);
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
    grid: Vec<Cell>,
    mark: Mark,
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
        match io::encode(kind, cols, rows, &grid, mark) {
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
fn native_copy_image(cols: u32, rows: u32, grid: &[Cell], mark: Mark) -> Result<(), String> {
    let img = io::mosaic_rgba(cols, rows, grid, mark);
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
fn web_copy_png(bytes: &[u8], tx: Sender<Job>) -> Result<(), String> {
    let window = web_sys::window().ok_or_else(|| "Could not copy image.".to_string())?;
    let clipboard = window.navigator().clipboard();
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
    let write = clipboard.write(&JsValue::from(items));
    wasm_bindgen_futures::spawn_local(async move {
        if wasm_bindgen_futures::JsFuture::from(write).await.is_err() {
            let _ = tx.send(Job::Failed(
                "Could not copy image. Allow clipboard access.".into(),
            ));
        }
    });
    Ok(())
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
    let mut sampled: Vec<((u32, Mark, bool), ascii::Samples)> = Vec::new();
    settings
        .into_iter()
        .map(|s| {
            let key = (s.cols, s.mark, s.look == Look::InkPaper);
            if !sampled.iter().any(|(k, _)| *k == key) {
                sampled.push((key, ascii::sample_image(img, &s)));
            }
            let (_, samples) = sampled.iter().find(|(k, _)| *k == key).unwrap();
            Thumb::new(ctx, samples, &s)
        })
        .collect()
}

/// A treatment under the preview: the still in it, edge to edge, then its name.
fn alternative_card(
    ui: &mut egui::Ui,
    rect: Rect,
    name: &str,
    on: bool,
    thumb: Option<&Thumb>,
    reduced: bool,
) -> egui::Response {
    let resp = ui.interact(rect, ui.id().with(("alternative", name)), Sense::click());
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
    let label_h = 18.0;
    let preview = Rect::from_min_max(r.min, Pos2::new(r.max.x, r.max.y - label_h));
    ui.painter().rect_filled(preview, 0, Color32::from_rgb(0x08, 0x09, 0x0c));
    if let Some(thumb) = thumb {
        thumb.paint(ui, preview);
    }
    ui.painter().rect_stroke(
        preview,
        CornerRadius::same(2),
        Stroke::new(1.0 + 0.6 * on_t, lerp_c32(CREAM.gamma_multiply(0.22), CREAM, on_t.max(hover_t * 0.6))),
        egui::StrokeKind::Outside,
    );
    // Narrow strips leave cards thinner than their names: shrink the label to
    // fit, then clip, so neighbouring names never run into one another.
    let color = lerp_c32(SAGE, CREAM, on_t.max(hover_t));
    // A few pixels short of the card, so adjacent names keep a visible gap.
    let room = r.width() - 6.0;
    // Glyphs snap to the pixel grid, so measure each size rather than scale.
    let width = |size: f32| ui.painter().layout_no_wrap(name.to_owned(), FontId::monospace(size), color).size().x;
    let mut size = 11.0;
    while size > 7.0 && width(size) > room {
        size -= 0.5;
    }
    ui.painter().with_clip_rect(r.with_max_x(r.min.x + room)).text(
        Pos2::new(preview.min.x, r.max.y - 7.0),
        egui::Align2::LEFT_CENTER,
        name,
        FontId::monospace(size),
        color,
    );
    focus_ring(ui, &resp, r);
    resp
}

fn look_card(
    ui: &mut egui::Ui,
    width: f32,
    look: Look,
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
            look.name(),
            FontId::monospace(11.0),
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
        look.name(),
        FontId::monospace(11.0),
        lerp_c32(SAGE, CREAM, on_t),
    );
    focus_ring(ui, &resp, r);
    resp
}

fn paint_preview(ui: &egui::Ui, rect: Rect, app: &mut App) {
    ui.painter_at(rect).rect_filled(rect, 0, GROUND);
    if app.cols == 0 || app.rows == 0 {
        return;
    }
    if app.settings.mark == Mark::Cells {
        // Drawn at the device pixels it covers, so the GPU shows it 1:1.
        let ppp = ui.ctx().pixels_per_point();
        let snap = |p: Pos2| Pos2::new((p.x * ppp).round() / ppp, (p.y * ppp).round() / ppp);
        let rect = Rect::from_min_max(snap(rect.min), snap(rect.max));
        let size = [(rect.width() * ppp).round().max(1.0) as usize, (rect.height() * ppp).round().max(1.0) as usize];
        if !app.mosaic.as_ref().is_some_and(|(gen, s, _)| (*gen, *s) == (app.grid_gen, size)) {
            let tex = preview_texture(ui.ctx(), app.cols, app.rows, &app.grid, size);
            app.mosaic = Some((app.grid_gen, size, tex));
        }
        if let Some((_, _, tex)) = &app.mosaic {
            paint_texture(ui, rect, tex);
        }
        return;
    }
    let ctx = ui.ctx();
    let (atlas_size, atlas_fill) = ctx.fonts(|f| (f.font_image_size(), f.font_atlas_fill_ratio()));
    let key = PreviewKey {
        grid_gen: app.grid_gen,
        rect,
        ppp: ctx.pixels_per_point(),
        atlas_size,
        atlas_fill,
    };
    let hit = app.preview.as_ref().is_some_and(|(k, _)| {
        k.grid_gen == key.grid_gen
            && k.ppp == key.ppp
            && k.atlas_size == key.atlas_size
            && key.atlas_fill >= k.atlas_fill
            && (k.rect.min - rect.min).length() < 0.5
            && (k.rect.size() - rect.size()).length() < 0.5
    });
    if !hit {
        let mesh = glyph_mesh(ui, rect, app.cols, app.rows, &app.grid);
        app.preview = Some((key, Arc::new(mesh)));
        // New glyphs may grow the atlas later this frame; one more frame
        // re-checks the key and rebuilds if the UVs went stale.
        ctx.request_repaint();
    }
    if let Some((_, mesh)) = &app.preview {
        ui.painter_at(rect).add(egui::Shape::Mesh(mesh.clone()));
    }
}

/// The Cells preview at `w` x `h` device pixels. Ink draws its own dots at
/// that size and flat cells blend by area, so neither beats against the
/// pixel grid. Past the GPU's texture limit it is drawn smaller and filtered up.
fn preview_texture(ctx: &egui::Context, cols: u32, rows: u32, grid: &[Cell], [w, h]: [usize; 2]) -> egui::TextureHandle {
    if grid.first().is_some_and(|c| c.ink.is_some()) {
        return mosaic_texture(ctx, "preview", cols, rows, grid, w.max(h));
    }
    let fit = (ctx.input(|i| i.max_texture_side) as f32 / w.max(h) as f32).min(1.0);
    let side = |v: usize| ((v as f32 * fit).round() as u32).max(1);
    let img = io::cells_rgba_at(cols, rows, grid, side(w), side(h));
    let filter = if fit < 1.0 { egui::TextureOptions::LINEAR } else { egui::TextureOptions::NEAREST };
    let size = [img.width() as usize, img.height() as usize];
    ctx.load_texture("preview", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), filter)
}

/// One texel per cell; nearest filtering keeps hard cell edges at any zoom.
/// A grid with stipple dots gets 3x3 texels per cell so each dot keeps the
/// gutter the exports draw, unless that would pass the GPU's texture limit.
/// Ink on paper uploads the export's antialiased dots instead, drawn
/// `max_side` pixels across, within the GPU's texture limit.
fn mosaic_texture(ctx: &egui::Context, name: &str, cols: u32, rows: u32, grid: &[Cell], max_side: usize) -> egui::TextureHandle {
    let max_side = max_side.min(ctx.input(|i| i.max_texture_side));
    if grid.first().is_some_and(|c| c.ink.is_some()) {
        let img = io::paper_rgba_fit(cols, rows, grid, max_side as u32);
        return ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize], img.as_raw()), egui::TextureOptions::LINEAR);
    }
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

fn help_icon(ui: &mut egui::Ui, help: &str) {
    ui.add(
        egui::Label::new(RichText::new("(?)").family(FontFamily::Monospace).size(11.0).color(SAGE.gamma_multiply(0.7)))
            .sense(Sense::hover()),
    )
    .on_hover_ui(|ui| {
        ui.set_max_width(240.0);
        Frame::new()
            .fill(CHARCOAL)
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.label(RichText::new(help).family(FontFamily::Monospace).size(12.0).color(CREAM));
            });
    });
}

fn section_help(name: &str) -> Option<&'static str> {
    match name {
        "Preset" => Some("A complete starting point for a photo: look, mark, palette, detail and tuning. Change anything afterwards."),
        "Look" => Some("Pick the pattern. Cells are square tiles, Shaded tiles show density, Chars use text glyphs."),
        "Colour" => Some("Pick a palette. It stays when you change look. Hover a swatch for its name."),
        "Detail" => Some("More columns add detail and make a larger grid."),
        "Tune" => Some("Fine adjustments for the current look, palette and source image. Reset tuning undoes them all."),
        "Save" => Some("Download the result, or copy it to the clipboard."),
        _ => None,
    }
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

fn toggle_with_help(ui: &mut egui::Ui, label: &str, value: &mut bool, help: &str, reduced: bool) -> bool {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 30.0).max(1.0);
        let text = if *value { format!("{label} on") } else { label.to_owned() };
        let clicked = chip(ui, width, &text, *value, reduced).clicked();
        if clicked {
            *value = !*value;
        }
        help_icon(ui, help);
        clicked
    })
    .inner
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
        if let Some(help) = section_help(name) { help_icon(ui, help); }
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

/// A preset row: the still in that preset, or its palette before a still is
/// loaded, then the preset's name.
fn preset_chip(
    ui: &mut egui::Ui,
    width: f32,
    preset: Preset,
    on: bool,
    thumb: Option<&Thumb>,
    reduced: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::click());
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
        Stroke::new(1.0 + 0.6 * on_t, stroke),
        egui::StrokeKind::Middle,
    );
    // A little narrower than the specimen, which keeps its sphere and its
    // ramp and leaves the name room for a whole word per line.
    let preview = Rect::from_min_size(r.min + Vec2::splat(4.0), Vec2::new(1.6 * (r.height() - 8.0), r.height() - 8.0));
    ui.painter().rect_filled(preview, 0, GROUND);
    if let Some(thumb) = thumb {
        thumb.paint(ui, preview);
    }
    // Long names wrap to a second line rather than run past the card.
    let wrap = r.max.x - preview.max.x - 14.0;
    let name = ui.painter().layout(preset.name().to_owned(), FontId::monospace(11.0), lerp_c32(SAGE, CREAM, on_t), wrap);
    ui.painter().galley(
        Pos2::new(preview.max.x + 8.0, r.center().y - name.size().y / 2.0),
        name,
        CREAM,
    );
    focus_ring(ui, &resp, r);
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
        let help = match label {
            "cols" => Some("Sets how many cells or characters fit across the image."),
            "weight" => Some("Adjusts contrast before the look maps tones to marks."),
            "glow" => Some("Brightens or darkens the image before marks are chosen."),
            "chroma" => Some("Controls how much source colour is retained."),
            "ink density" => Some("Controls how much ink the irregular dots deposit. Highlights stay bare paper."),
            "shadow" => Some("Sets the tone below which Stipple places no dots. Raise it for deeper blacks."),
            "strength" => Some("Increases the selected filter; zero keeps its original appearance."),
            "brightness" => Some("Lightens or darkens source tones across all looks."),
            "contrast" => Some("Widens or narrows the difference between light and dark tones."),
            "gamma" => Some("Adjusts midtones while keeping black and white at their endpoints."),
            "texture" => Some("Adds an ordered stipple to the Visor look. Zero keeps the original marks."),
            "spectrum shift" => Some("Moves tones through the Visor spectrum without changing the marks."),
            "spectrum range" => Some("Controls how much of the Visor spectrum is used."),
            "image mix" => Some("Blends adjusted image colours into the spectrum. Some looks desaturate the image."),
            _ => None,
        };
        if let Some(help) = help { help_icon(ui, help); }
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
    fn thumbnails_use_current_colour_and_mark_and_preserve_selected_look_settings() {
        let mut settings = Settings::default();
        settings.mark = Mark::Chars;
        settings.color_kind = ColorKind::Teal;
        settings.visor_texture = 0.8;
        settings.contrast = 1.7;
        let selected = thumbnail_settings(&settings, Look::Visor);
        assert!(selected.mark == Mark::Chars);
        assert!(selected.color_kind == ColorKind::Teal);
        assert_eq!(selected.visor_texture, 0.8);
        assert_eq!(selected.contrast, 1.7);
        let other = thumbnail_settings(&settings, Look::Crt);
        assert!(other.color_kind == ColorKind::Teal);
        assert!(other.mark == Mark::Chars);
        assert_eq!(other.contrast, 1.0);
        assert_eq!(other.cols, THUMB_CHAR_COLS, "characters get fewer, larger columns");
    }

    #[test]
    fn reset_tuning_keeps_choices_and_restores_adjustments() {
        let mut s = Settings::default();
        Look::Crt.apply(&mut s);
        s.color_kind = ColorKind::Duo;
        s.duo_ink = [1, 2, 3];
        s.mark = Mark::Chars;
        s.cols = 200;
        s.brightness = 0.4;
        s.invert = true;
        s.tone_gamma = 2.0;
        s.auto_levels = true;
        s.spectrum_mix = 0.5;
        reset_tuning(&mut s);
        assert!(s.look == Look::Crt && s.color_kind == ColorKind::Duo && s.mark == Mark::Chars);
        assert_eq!((s.cols, s.duo_ink), (200, [1, 2, 3]));
        assert_eq!((s.brightness, s.tone_gamma, s.spectrum_mix), (0.0, 1.0, 0.0));
        assert!(!s.invert && s.auto_levels);
        Look::InkPaper.apply(&mut s);
        s.auto_levels = true;
        reset_tuning(&mut s);
        assert!(!s.auto_levels, "Ink opens without levels, so its reset does too");
    }

    #[test]
    fn first_still_opens_in_the_lead_and_a_replacement_keeps_what_was_chosen() {
        let ctx = egui::Context::default();
        let mut app = App::blank(true);
        app.set_source(RgbaImage::from_pixel(60, 40, image::Rgba([90, 60, 40, 255])), "a".into(), &ctx);
        app.rebuild();
        assert!(app.settings == first_look::lead() && app.look == app.settings.look);
        assert_eq!(app.cols, first_look::lead().cols);

        let (_, stipple) = first_look::alternatives()[2];
        app.apply_settings(stipple);
        app.settings.cols = 200;
        let chosen = app.settings;
        app.set_source(RgbaImage::from_pixel(30, 50, image::Rgba([10, 10, 10, 255])), "b".into(), &ctx);
        app.rebuild();
        assert!(app.settings == chosen && app.look == Look::Stipple);
        assert_eq!(app.cols, 200);
    }

    #[test]
    fn look_and_preset_cards_show_the_specimen_before_and_after_an_upload() {
        let ctx = egui::Context::default();
        let mut app = App::blank(true);
        app.ensure_thumbs(&ctx);
        app.ensure_preset_thumbs(&ctx);
        let looks = app.thumbs.as_ref().unwrap().1.clone();
        let presets = app.preset_thumbs.clone().unwrap();
        assert_eq!((looks.len(), presets.len()), (Look::ALL.len(), Preset::ALL.len()));
        let print = |t: &Thumb| t.grid.iter().map(|c| (c.ch, c.color, c.ink.is_some())).collect::<Vec<_>>();
        for (i, a) in looks.iter().enumerate() {
            for b in &looks[i + 1..] {
                assert!(print(a) != print(b), "every look card differs from the others");
            }
        }

        app.set_source(RgbaImage::from_pixel(60, 40, image::Rgba([200, 30, 30, 255])), "red".into(), &ctx);
        app.ensure_thumbs(&ctx);
        app.ensure_preset_thumbs(&ctx);
        assert!(Arc::ptr_eq(&looks, &app.thumbs.as_ref().unwrap().1), "an upload leaves look cards alone");
        assert!(Arc::ptr_eq(&presets, app.preset_thumbs.as_ref().unwrap()));
    }

    #[test]
    fn alternative_cards_render_once_per_still_from_the_still_itself() {
        let ctx = egui::Context::default();
        let mut app = App::blank(true);
        app.ensure_alt_thumbs(&ctx);
        assert!(app.alt_thumbs.is_none(), "no still, no cards");
        let half = RgbaImage::from_fn(64, 48, |x, _| image::Rgba(if x < 32 { [250, 250, 250, 255] } else { [0, 0, 0, 255] }));
        app.set_source(half, "half".into(), &ctx);
        app.ensure_alt_thumbs(&ctx);
        let first = app.alt_thumbs.as_ref().unwrap().1.clone();
        assert_eq!(first.len(), first_look::alternatives().len());
        // Changing settings is not a new still: the same cards stay.
        app.apply_settings(first_look::alternatives()[3].1);
        app.ensure_alt_thumbs(&ctx);
        assert!(Arc::ptr_eq(&first, &app.alt_thumbs.as_ref().unwrap().1));
        for (card, (_, s)) in first.iter().zip(first_look::alternatives()) {
            assert_eq!(card.cols, alt_cols(s.mark));
            // The light half of the still inks; the dark half stays darker.
            let row = &card.grid[..card.cols as usize];
            let lum = |c: &Cell| c.color.iter().map(|&v| v as u32).sum::<u32>() * (c.ch != ' ') as u32;
            assert!(lum(&row[2]) > lum(&row[card.cols as usize - 3]));
        }
        app.set_source(RgbaImage::new(8, 8), "next".into(), &ctx);
        app.ensure_alt_thumbs(&ctx);
        assert!(!Arc::ptr_eq(&first, &app.alt_thumbs.as_ref().unwrap().1));
    }

    #[test]
    fn preset_gives_the_same_settings_from_any_prior_and_keeps_the_still() {
        let mut scrambled = Settings::default();
        Look::Hatch.apply(&mut scrambled);
        scrambled.mark = Mark::Chars;
        scrambled.shade_cells = true;
        scrambled.cols = 333;
        scrambled.color_kind = ColorKind::Coral;
        scrambled.duo_ink = [1, 2, 3];
        scrambled.invert = true;
        scrambled.tone_gamma = 2.2;
        scrambled.visor_texture = 0.1;
        scrambled.spectrum_mix = 0.9;
        scrambled.filter_strength = 0.7;
        scrambled.stipple_shadow = 0.55;
        let priors = [Settings::default(), scrambled]
            .into_iter()
            .chain(Preset::ALL.map(Preset::settings));
        for prior in priors {
            for preset in Preset::ALL {
                let mut app = App::blank(true);
                app.source = Some(RgbaImage::new(40, 30));
                app.source_gen = 7;
                app.settings = prior;
                app.look = prior.look;
                app.apply_preset(preset);
                assert!(app.settings == preset.settings(), "{}", preset.name());
                assert!(app.look == app.settings.look && app.dirty);
                assert!(app.source.is_some() && app.source_gen == 7);
                assert_eq!(Preset::matching(&app.settings), Some(preset));
            }
        }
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
mod first_upload_survey {
    use super::*;
    use image::imageops;

    /// Opens every still in `SURVEY_SOURCES` the way an upload does and writes
    /// into `SURVEY_OUT/<still>/`: what Save PNG gives untouched (`0-lead`),
    /// each alternative card cropped as the strip paints it at `card_w` x 54
    /// (`card-N`), each alternative applied (`alt-N`), Ink on paper, and the lead
    /// after Reset tuning.
    #[test]
    #[ignore]
    fn write_first_upload_survey() {
        let (Ok(src), Ok(out)) = (std::env::var("SURVEY_SOURCES"), std::env::var("SURVEY_OUT")) else {
            return;
        };
        let card_w: f32 = std::env::var("SURVEY_CARD_W").ok().and_then(|v| v.parse().ok()).unwrap_or(150.0);
        let ctx = egui::Context::default();
        let mut paths: Vec<_> = std::fs::read_dir(&src).unwrap().flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
            let dir = Path::new(&out).join(&stem);
            std::fs::create_dir_all(&dir).unwrap();
            let save = |app: &App, name: &str| {
                std::fs::write(dir.join(format!("{name}.png")), io::to_png(app.cols, app.rows, &app.grid, app.settings.mark).unwrap()).unwrap();
            };
            let mut app = App::blank(true);
            app.set_source(io::load_path(&path).unwrap(), stem.clone(), &ctx);
            app.rebuild();
            assert!(app.settings == first_look::lead());
            app.source.as_ref().unwrap().save(dir.join("source.png")).unwrap();
            save(&app, "0-lead");
            app.ensure_alt_thumbs(&ctx);
            for (i, card) in app.alt_thumbs.as_ref().unwrap().1.iter().enumerate() {
                // Mirrors Thumb::paint at 2x: between contain and cover, centred on the ground.
                let m = io::mosaic_cells(card.cols, card.rows, &card.grid, card.mark);
                let (cw, ch) = (card_w * 2.0, 108.0_f32);
                let (sx, sy) = (cw / m.width() as f32, ch / m.height() as f32);
                let scale = sx.max(sy).min(sx.min(sy) * 2.0);
                let (w, h) = ((m.width() as f32 * scale) as u32, (m.height() as f32 * scale) as u32);
                let scaled = imageops::resize(&m, w, h, imageops::FilterType::Nearest);
                let mut out = RgbaImage::from_pixel(cw as u32, ch as u32, image::Rgba(GROUND.to_array()));
                imageops::overlay(&mut out, &scaled, (cw as i64 - w as i64) / 2, (ch as i64 - h as i64) / 2);
                out.save(dir.join(format!("card-{i}.png"))).unwrap();
            }
            for (i, (_, s)) in first_look::alternatives().iter().enumerate().skip(1) {
                app.apply_settings(*s);
                app.rebuild();
                save(&app, &format!("alt-{i}"));
            }
            app.apply_preset(Preset::InkPaper);
            app.rebuild();
            save(&app, "ink");
            app.apply_settings(first_look::lead());
            reset_tuning(&mut app.settings);
            app.dirty = true;
            app.rebuild();
            save(&app, "lead-reset");
        }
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
                Look::Visor.apply(&mut s);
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

    fn same_pixels(actual: &egui::ColorImage, expected: &RgbaImage) -> bool {
        actual.size == [expected.width() as usize, expected.height() as usize]
            && actual.pixels.iter().zip(expected.pixels()).all(|(a, b)| a.to_array() == b.0)
    }

    #[test]
    fn paper_preview_is_drawn_at_the_requested_size_within_the_texture_limit() {
        let mut s = Preset::InkPaper.settings();
        s.cols = 320;
        let input = image::RgbaImage::from_fn(480, 320, |x, _| image::Rgba([(x / 2) as u8; 4]));
        let (c, r, grid) = ascii::convert(&input, &s);
        let ctx = egui::Context::default();

        // The preview asks for its on-screen size and gets exactly that.
        let view = uploaded(&ctx, egui::RawInput::default(), |ctx| mosaic_texture(ctx, "paper", c, r, &grid, 1500));
        assert_eq!(view.size[0].max(view.size[1]), 1500);
        assert!(same_pixels(&view, &io::paper_rgba_fit(c, r, &grid, 1500)));

        // A larger request is capped by egui's default 2048 limit.
        let big = uploaded(&ctx, egui::RawInput::default(), |ctx| mosaic_texture(ctx, "paper", c, r, &grid, 6000));
        assert_eq!(big.size[0].max(big.size[1]), 2048, "paper texture {:?} passes the limit", big.size);

        // Cards ask for less than the GPU allows.
        let card = uploaded(&ctx, egui::RawInput::default(), |ctx| mosaic_texture(ctx, "card", c, r, &grid, THUMB_TEXTURE_SIDE));
        assert!(card.size[0].max(card.size[1]) <= THUMB_TEXTURE_SIDE);
    }

    #[test]
    fn every_card_texture_stays_card_sized() {
        let ctx = egui::Context::default();
        let mut app = App::blank(true);
        app.ensure_thumbs(&ctx);
        app.ensure_preset_thumbs(&ctx);
        let looks = app.thumbs.as_ref().unwrap().1.clone();
        for t in looks.iter().chain(app.preset_thumbs.as_ref().unwrap().iter()) {
            let [w, h] = t.mosaic.size();
            assert!(w.max(h) <= THUMB_TEXTURE_SIDE, "card texture {w}x{h}");
        }
    }

    #[test]
    fn stipple_preview_keeps_dot_gutters() {
        let ctx = egui::Context::default();
        let grid = [Cell { ink: None, ch: ascii::STIPPLE_DOT, color: [240, 230, 210] }];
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
            .map(|i| Cell { ink: None, ch: if i % 3 == 0 { ' ' } else { '█' }, color: [200, 10, 10] })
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
