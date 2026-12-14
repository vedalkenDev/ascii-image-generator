//! Mounts the controls into the page and keeps them in step with the app.
//! Controls post commands into the app's job inbox; after each frame `sync`
//! writes back whatever the app now says, so the page never holds state.
//! The markup is written once. `sync` only changes attributes, values and
//! text, so a focused control is never replaced under the keyboard.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::Sender;

use eframe::egui;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, Event, HtmlElement, HtmlInputElement};

use super::{
    dial_step, escape, format_note, format_short, head_markup, panel_markup, parse, Dial, Feedback, Readiness, Tune, View,
    EDGE, FOCUS, STOPS, TUNES,
};
use crate::ascii::{ColorKind, Dither, GlyphRamp, COLUMNS};
use crate::{App, Job};

struct Proof {
    cells: std::sync::Weak<Vec<crate::Cell>>,
    cols: u32,
    rows: u32,
    mark: crate::Mark,
    format: crate::io::ExportKind,
    size: crate::io::ExportSize,
    transparent: bool,
}

#[wasm_bindgen::prelude::wasm_bindgen]
pub fn preview_file() -> Result<Vec<u8>, wasm_bindgen::JsValue> {
    PROOF.with(|slot| {
        let binding = slot.borrow();
        let p = binding.as_ref().ok_or("Load an image first.")?;
        let cells = p.cells.upgrade().ok_or("The image changed. Try again.")?;
        crate::io::encode_at(p.format, p.cols, p.rows, &cells, p.mark, p.size, p.transparent)
            .map_err(wasm_bindgen::JsValue::from)
    })
}

thread_local! {
    static PROOF: RefCell<Option<Proof>> = const { RefCell::new(None) };
    /// The view last written to the page.
    static SHOWN: RefCell<Option<View>> = const { RefCell::new(None) };
    /// Fields the person just committed, rewritten even if the app did not
    /// change, so a rejected or clamped entry shows the value in force.
    static EDITED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn document() -> Option<Document> {
    web_sys::window()?.document()
}

fn listen(target: &Element, event: &str, handler: impl Fn(Event) + 'static) {
    let closure = Closure::<dyn Fn(Event)>::new(handler);
    let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
    closure.forget();
}

fn set_flag(el: &Element, attr: &str, on: bool) {
    if el.has_attribute(attr) == on {
        return;
    }
    if on {
        let _ = el.set_attribute(attr, "");
    } else {
        let _ = el.remove_attribute(attr);
    }
}

fn set_text(el: &Element, text: &str) {
    if el.text_content().as_deref() != Some(text) {
        el.set_text_content(Some(text));
    }
}

fn set_attr(el: &Element, attr: &str, value: &str) {
    if el.get_attribute(attr).as_deref() != Some(value) {
        let _ = el.set_attribute(attr, value);
    }
}

// Read only the last swatch requested before this frame. No edit is queued.
pub fn preview_settings(current: super::Settings) -> Option<super::Settings> {
    let panel = document()?.get_element_by_id("ca-panel")?;
    let request = panel.get_attribute("data-colour-preview")?;
    let (name, value) = request.split_once(':')?;
    let mut next = current;
    match parse(name, value)? {
        super::Command::Colour(kind) => next.color_kind = kind,
        super::Command::Gradient(stops) if current.color_kind == ColorKind::Gradient => next.gradient = stops,
        _ => return None,
    }
    (next != current).then_some(next)
}

/// Builds the controls and wires their events. Does nothing on a page
/// without a panel.
pub fn install(tx: Sender<Job>, ctx: egui::Context) {
    let Some(doc) = document() else { return };
    let Some(panel) = doc.get_element_by_id("ca-panel") else { return };
    panel.set_inner_html(&panel_markup());
    let _ = panel.remove_attribute("aria-busy");
    if let Some(head) = doc.get_element_by_id("ca-head") {
        head.set_inner_html(&head_markup());
    }
    // One set of listeners hears the header's actions and the panel's.
    let root = doc.get_element_by_id("ca-app").unwrap_or_else(|| panel.clone());

    let preview = ctx.clone();
    listen(&panel, "colour-preview", move |_| preview.request_repaint());
    let repaint = ctx.clone();
    let send = Rc::new(move |name: &str, value: &str| {
        if let Some(command) = parse(name, value) {
            let _ = tx.send(Job::Command(command));
        }
        ctx.request_repaint();
    });

    // Keep text selection, clipboard shortcuts and typing in the browser.
    if let Some(field) = doc.get_element_by_id("ca-ramp") {
        for event in ["keydown", "keyup", "copy", "cut", "paste"] {
            listen(&field, event, |e| e.stop_propagation());
        }
    }
    // A resize while typing defers the fitted value until the field loses focus.
    if let Some(field) = doc.get_element_by_id("ca-columns-number") {
        listen(&field, "blur", move |_| {
            EDITED.with(|e| e.borrow_mut().push("columns".into()));
            repaint.request_repaint();
        });
    }
    // Ranges post as they move; typed numbers wait for `change`, so a
    // half-typed value is not clamped while the person is still typing.
    let post = send.clone();
    let hint = doc.get_element_by_id("ca-columns-hint");
    let error = doc.get_element_by_id("ca-ramp-error");
    listen(&root, "input", move |event| {
        let Some(input) = event.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok()) else { return };
        if matches!(input.name().as_str(), "export-width" | "export-height") {
            post(&input.name(), &input.value());
        } else if input.name() == "ramp" {
            let value = input.value();
            let invalid = !value.is_empty() && GlyphRamp::parse(&value).is_none();
            set_attr(&input, "aria-invalid", if invalid { "true" } else { "false" });
            if let Some(error) = &error {
                set_text(error, if invalid {
                    "Use 2 to 95 printable ASCII characters with at least two different symbols. The last valid set stays in use."
                } else { "" });
            }
            if !invalid { post("ramp", &value); }
        } else if matches!(input.type_().as_str(), "range" | "color") {
            if let (Some(hint), "columns") = (&hint, input.name().as_str()) {
                set_text(hint, "");
            }
            post(&input.name(), &input.value());
        }
    });

    let post = send.clone();
    let hint = doc.get_element_by_id("ca-columns-hint");
    listen(&root, "change", move |event| {
        let Some(input) = event.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok()) else { return };
        let name = input.name();
        if input.type_() == "range" && name == "columns" {
            EDITED.with(|e| e.borrow_mut().push(name));
            return;
        }
        let value = if input.type_() == "checkbox" { input.checked().to_string() } else { input.value() };
        if matches!(input.type_().as_str(), "number" | "range") {
            EDITED.with(|e| e.borrow_mut().push(name.clone()));
        }
        if let (Some(hint), "columns") = (&hint, name.as_str()) {
            set_text(hint, &columns_hint(&value));
        }
        post(&name, &value);
    });

    let post = send.clone();
    let ramp = doc.get_element_by_id("ca-ramp").and_then(|e| e.dyn_into::<HtmlInputElement>().ok());
    let ramp_error = doc.get_element_by_id("ca-ramp-error");
    listen(&root, "click", move |event| {
        let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else { return };
        // A checked radio fires click but no change when chosen again.
        if let Some(input) = target.dyn_ref::<HtmlInputElement>() {
            if input.name() == "style" && input.checked()
                && panel.get_attribute("data-style") == Some(input.value())
            {
                post("style", &input.value());
            }
            return;
        }
        let Ok(Some(button)) = target.closest("button[name]") else { return };
        // Reset stays focusable while there is nothing to reset, so it says
        // so with `aria-disabled` instead of leaving the keyboard stranded.
        if button.has_attribute("disabled") || button.get_attribute("aria-disabled").as_deref() == Some("true") {
            return;
        }
        let name = button.get_attribute("name").unwrap_or_default();
        if name == "ramp" {
            // A reset or reselect can leave settings unchanged after invalid input.
            if let Some(field) = &ramp {
                field.set_value(&button.get_attribute("value").unwrap_or_default());
                set_attr(field, "aria-invalid", "false");
                if let Some(error) = &ramp_error { set_text(error, ""); }
            }
        }
        if name == "open" {
            // Opened here, inside the click, or the browser blocks the picker.
            crate::click_still_input();
        } else {
            post(&name, &button.get_attribute("value").unwrap_or_default());
        }
    });

    if let Some(details) = doc.get_element_by_id("ca-advanced") {
        let post = send.clone();
        let el = details.clone();
        // `toggle` does not bubble, so it is heard on the element itself.
        listen(&details, "toggle", move |_| post("advanced", &el.has_attribute("open").to_string()));
    }
}

/// Says where a typed Columns value outside the range landed.
fn columns_hint(value: &str) -> String {
    let (lo, hi) = (*COLUMNS.start(), *COLUMNS.end());
    match value.trim().parse::<f32>() {
        Ok(v) if v.round() > hi as f32 => format!("Set to {hi}, the most"),
        Ok(v) if v.round() < lo as f32 => format!("Set to {lo}, the least"),
        _ => String::new(),
    }
}

/// Room the canvas keeps clear for the controls floating over it, so the
/// artwork never sits under the strip or the dock. Nothing on a phone,
/// where they sit below the canvas, or with the controls hidden.
pub fn insets() -> egui::Margin {
    let side = 16;
    let none = egui::Margin { left: side, right: side, top: side, bottom: side };
    let Some(doc) = document() else { return none };
    if doc.get_element_by_id("ca-app").is_some_and(|a| a.has_attribute("data-immersive") || a.get_attribute("data-interacting").is_some_and(|v| !v.is_empty())) {
        return none;
    }
    let get = |selector: &str| doc.query_selector(selector).ok().flatten()?.dyn_into::<HtmlElement>().ok();
    let (Some(canvas), Some(tune), Some(dock)) = (get("#the_canvas_id"), get(".ca-tune"), get(".ca-dock")) else {
        return none;
    };
    let (top, bottom) = (canvas.offset_top(), canvas.offset_top() + canvas.offset_height());
    let gap = 12;
    let clear = |n: i32| n.clamp(side as i32, i8::MAX as i32) as i8;
    let over = |el: &HtmlElement| el.offset_height() > 0 && el.offset_top() < bottom && el.offset_top() + el.offset_height() > top;
    egui::Margin {
        top: if over(&tune) { clear(tune.offset_top() + tune.offset_height() + gap - top) } else { side },
        bottom: if over(&dock) { clear(bottom - dock.offset_top() + gap) } else { side },
        ..none
    }
}

/// The canvas can grow under the phone controls during a pan or pinch.
pub fn interaction_area(mut avail: egui::Rect) -> egui::Rect {
    if let Some(height) = document().and_then(|doc| doc.get_element_by_id("ca-app"))
        .and_then(|app| app.get_attribute("data-interacting"))
        .and_then(|value| value.parse::<f32>().ok())
    {
        avail.max.y = avail.max.y.min(height - avail.min.y);
    }
    avail
}

pub fn interacting() -> bool {
    document().and_then(|doc| doc.get_element_by_id("ca-app")).is_some_and(|app| app.has_attribute("data-interacting"))
}

pub fn adjusting() -> bool {
    document().and_then(|doc| doc.query_selector("#ca-options:popover-open, #studio:not([hidden]), #ca-app[data-interacting]").ok().flatten()).is_some()
}

pub fn artwork_bounds(image: egui::Rect, visible: egui::Rect) {
    if let Some(field) = document().and_then(|doc| doc.get_element_by_id("ca-place-focus")) {
        set_attr(&field, "data-bounds", &format!("{},{},{},{},{},{},{},{}",
            image.left(), image.top(), image.width(), image.height(),
            visible.left(), visible.top(), visible.width(), visible.height()));
    }
}

pub fn show_history(app: &App) {
    use std::fmt::Write;
    let Some(strip) = document().and_then(|doc| doc.get_element_by_id("history-strip")) else { return };
    let mut html = String::new();
    let current = app.history_position();
    let mut previous = None;
    for (i, (style, settings, crop)) in app.history_entries().enumerate() {
        let state = match i.cmp(&current) {
            std::cmp::Ordering::Less => "Undo",
            std::cmp::Ordering::Equal => "Current",
            std::cmp::Ordering::Greater => "Redo",
        };
        let rect = crop.map(|c| format!("{},{},{},{}", c.x, c.y, c.w, c.h)).unwrap_or_default();
        // Similar thumbnails need a caption that distinguishes nearby edits.
        let caption = match previous {
            Some((_, _, old_crop)) if crop != old_crop =>
                if crop.is_some() { "Crop" } else { "Full frame" }.to_owned(),
            Some((old_style, old, _)) if old_style == style => history_change(old, settings),
            _ => style.name().to_owned(),
        };
        previous = Some((style, settings, crop));
        write!(html, "<button type=\"button\" name=\"history-jump\" value=\"{},{}\" \
            aria-current=\"{}\" data-recipe=\"{}\" data-crop=\"{}\">\
            <img alt=\"\"><strong>{} · {}</strong><span>{}</span></button>",
            app.picture_gen, i, i == current, escape(&super::recipe::encode(style, settings)),
            rect, i + 1, state, escape(&caption)).unwrap();
    }
    strip.set_inner_html(&html);
}

fn history_change(old: super::Settings, next: super::Settings) -> String {
    if old.cols != next.cols { return format!("{} columns", next.cols); }
    if old.focus.brush != next.focus.brush {
        return if next.focus.brush.is_some() { "Paint focus" } else { "Clear brush" }.to_owned();
    }
    if old.focus != next.focus { return "Focus".to_owned(); }
    if old.color_kind != next.color_kind { return next.color_kind.name().to_owned(); }
    if old == next { return "Layout".to_owned(); }
    for tune in TUNES {
        if let Tune::Dial(dial) = tune {
            if tune.value(&old) != tune.value(&next) {
                return format!("{} {}", dial.label(next.look), tune.value(&next));
            }
        }
    }
    "Adjust".to_owned()
}

/// Writes the app's current state into the page when it changed.
pub fn sync(app: &App) {
    let view = View::of(app);
    let edited = EDITED.with(|e| std::mem::take(&mut *e.borrow_mut()));
    let unchanged = SHOWN.with(|s| s.borrow().as_ref() == Some(&view));
    // A drag can change the recipe before the full grid is ready.
    let proof_ready = view.can_export() && !app.dirty;
    if unchanged && edited.is_empty() && PROOF.with(|slot| {
        match slot.borrow().as_ref() {
            Some(p) => proof_ready && p.cells.as_ptr() == std::sync::Arc::as_ptr(&app.grid.cells),
            None => !proof_ready,
        }
    }) {
        return;
    }
    let Some(doc) = document() else { return };
    if doc.get_element_by_id("ca-export").is_none() {
        return;
    }
    if let (Some(el), Some(img)) = (doc.get_element_by_id("ca-studio"), app.source.as_ref()) {
        let original = app.original.as_ref().unwrap();
        set_attr(&el, "data-picture", &app.picture_gen.to_string());
        set_attr(&el, "data-full-width", &original.width().to_string());
        set_attr(&el, "data-full-height", &original.height().to_string());
        let crop = app.edits.crop.map(|c| format!("{},{},{},{}", c.x, c.y, c.w, c.h)).unwrap_or_default();
        set_attr(&el, "data-crop", &crop);
        if let Some(button) = doc.get_element_by_id("ca-crop") {
            set_flag(&button, "disabled", app.busy.is_some());
            set_flag(&button, "data-active", app.edits.crop.is_some());
        }
        for id in ["ca-history", "ca-motion"] {
            if let Some(button) = doc.get_element_by_id(id) {
                set_flag(&button, "disabled", app.busy.is_some());
            }
        }
        set_attr(&el, "data-layout", &view.layout);
        set_attr(&el, "data-source", &view.source_gen.to_string());
        set_attr(&el, "data-name", &app.source_name);
        set_attr(&el, "data-width", &img.width().to_string());
        set_attr(&el, "data-height", &img.height().to_string());
        set_attr(&el, "data-recipe", &super::recipe::encode(app.style, app.settings));
        set_flag(&el, "disabled", app.busy.is_some());
    }
    if let Some(el) = doc.get_element_by_id("ca-proof") {
        set_flag(&el, "disabled", !proof_ready);
        set_attr(&el, "data-name", &app.export_name(view.format));
        set_attr(&el, "data-mime", view.format.mime());
        PROOF.with(|slot| {
            *slot.borrow_mut() = proof_ready.then(|| Proof {
                cells: std::sync::Arc::downgrade(&app.grid.cells),
                cols: app.grid.cols, rows: app.grid.rows, mark: app.grid.settings.mark,
                format: view.format, size: view.sizing.size(), transparent: view.transparent,
            });
        });
    }
    SHOWN.with(|s| write(&doc, s.borrow().as_ref(), &view, &edited));
    SHOWN.with(|s| *s.borrow_mut() = Some(view));
}

// The ZIP worker uses the full canvas. Finish renders the treatment first,
// bounded independently of the aspect ratio of a custom sheet.
fn png_settings(size: crate::io::ExportSize, transparent: bool) -> Result<String, String> {
    use crate::io::ExportSize;
    size.validate()?;
    let (dimensions, side) = match size {
        ExportSize::LongEdge(edge) => (format!(r#""edge":{edge}"#), edge),
        ExportSize::Exact(w, h) => (format!(r#""width":{w},"height":{h}"#), w.max(h)),
        ExportSize::Print(w, h) => (format!(r#""width":{w},"height":{h},"print":true"#), w.max(h)),
    };
    let render_side = side.clamp(super::SIDES[0], *super::SIDES.last().unwrap());
    Ok(format!(r#"{{{dimensions},"transparent":{transparent},"renderSide":{render_side}}}"#))
}

fn write(doc: &Document, old: Option<&View>, view: &View, edited: &[String]) {
    let by_id = |id: &str| doc.get_element_by_id(id);
    let all = |selector: &str| -> Vec<Element> {
        let Ok(list) = doc.query_selector_all(selector) else { return Vec::new() };
        (0..list.length()).filter_map(|i| list.item(i)?.dyn_into::<Element>().ok()).collect()
    };
    let active = doc.active_element();
    // A value is written when it changed, never into a number field being
    // typed in, and always after the person commits one, so a clamped entry
    // shows the value in force.
    let writes = |el: &Element, name: &str, changed: bool| {
        let typing = active.as_ref() == Some(el) && el.get_attribute("type").as_deref() == Some("number");
        edited.iter().any(|n| n == name) || (changed && !typing)
    };

    if let Some(status) = by_id("ca-status") {
        let state = match view.readiness {
            Readiness::Empty => "empty",
            Readiness::Busy => "busy",
            Readiness::Ready => "ready",
            Readiness::Error => "error",
        };
        set_attr(&status, "data-state", state);
    }
    // Same text is not rewritten, so the live region only speaks on change.
    if let Some(el) = by_id("ca-state") {
        set_text(&el, &view.status);
        set_attr(&el, "title", &view.status);
    }
    if let Some(el) = by_id("ca-notice") {
        set_text(&el, &view.notice);
    }
    if let Some(panel) = by_id("ca-panel") {
        set_flag(&panel, "data-demo", view.demo);
        set_attr(&panel, "data-state", if view.has_still { "ready" } else { "empty" });
    }
    if let Some(note) = by_id("ca-drop-treatment") {
        set_text(&note, if view.auto_style { "Choose a style automatically" } else { "Keep your style and settings" });
    }
    if let Some(open) = by_id("ca-open") {
        set_text(&open, view.open_label);
        set_flag(&open, "disabled", view.readiness == Readiness::Busy);
    }

    for (id, enabled) in [("ca-undo", view.history[0]), ("ca-redo", view.history[1])] {
        if let Some(button) = by_id(id) { set_flag(&button, "disabled", !enabled); }
    }
    if let Some(button) = by_id("ca-original") {
        set_attr(&button, "aria-pressed", if view.original { "true" } else { "false" });
    }
    if let Some(fit) = by_id("ca-fit") { set_text(&fit, &format!("{}%", view.zoom)); }
    // Style: the base style stays chosen; tuning away marks it custom.
    let style = view.style.index().to_string();
    if let Some(panel) = by_id("ca-panel") {
        set_attr(&panel, "data-style", &style);
    }
    for radio in all("input[name=\"style\"]").into_iter().filter_map(|e| e.dyn_into::<HtmlInputElement>().ok()) {
        radio.set_checked(radio.value() == style);
    }
    if let Some(el) = by_id("ca-style-state") {
        set_text(&el, if view.custom { "Edited" } else { "" });
    }
    if let Some(el) = by_id("ca-edited") {
        set_flag(&el, "data-custom", view.custom);
    }
    let options = format!("Adjust · {}", view.style.name());
    if let Some(el) = by_id("ca-options-label") {
        set_text(&el, if view.custom { "Options •" } else { "Options" });
    }
    if let Some(el) = by_id("ca-options-title") { set_text(&el, &options); }
    if let Some(el) = by_id("ca-style-note") {
        let note = if view.custom {
            format!("{} · {}. Reset keeps your detail.", view.settings.look.medium(), view.settings.color_kind.name())
        } else {
            format!("{}.", view.style.note())
        };
        set_text(&el, &note);
    }
    if let Some(reset) = by_id("ca-reset") {
        set_text(&reset, &format!("Reset to {}", view.style.name()));
        set_attr(&reset, "aria-disabled", if view.custom { "false" } else { "true" });
    }

    let medium = crate::ascii::Look::ALL.iter().position(|m| *m == view.settings.look);
    if let Some(help) = by_id("ca-dither-help") {
        let method = view.settings.dither;
        let note = match method {
            Dither::Default => "Use the texture of the selected medium.".into(),
            Dither::Off => "Keep tones smooth without a pattern.".into(),
            _ => format!("Algorithm: {}", method.name()),
        };
        set_text(&help, &note);
    }
    let dither = Dither::ALL.iter().position(|&m| m == view.settings.dither);
    for (name, chosen) in [("medium", medium), ("mark", view.mark), ("colour", view.colour), ("dither", dither)] {
        for radio in all(&format!("input[name=\"{name}\"]")).into_iter().filter_map(|e| e.dyn_into::<HtmlInputElement>().ok()) {
            radio.set_checked(chosen.is_some_and(|c| radio.value() == c.to_string()));
        }
    }
    for (label, kind) in all("input[name=colour] + span").into_iter().zip(super::web_colours()) {
        let stops = [0.0, 0.25, 0.5, 0.65, 0.75, 1.0].map(|t| {
            let rgb = crate::ascii::palette_swatch(true, &view.settings, kind, t);
            format!("{} {}%", super::hex(rgb), (t * 100.0).round())
        });
        set_attr(&label, "style", &format!(
            "background:linear-gradient(to right,{}) center bottom / 100% 3px no-repeat;padding:4px 0",
            stops.join(",")
        ));
    }
    let characters = view.settings.mark == crate::Mark::Chars
        && matches!(view.settings.look, crate::ascii::Look::Ansi | crate::ascii::Look::Crt);
    if let Some(section) = by_id("ca-placement") {
        set_flag(&section, "hidden", !characters);
    }
    if let Some(button) = by_id("ca-letters") {
        set_flag(&button, "hidden", characters);
    }
    if let Some(field) = by_id("ca-directional").and_then(|e| e.dyn_into::<HtmlInputElement>().ok()) {
        field.set_checked(view.settings.directional);
        if let Some(help) = by_id("ca-direction-help") {
            let missing = view.settings.custom_ramp.as_ref()
                .is_some_and(|r| !r.text().contains(['-', '|', '/', '\\']));
            set_text(&help, if missing {
                "This set has no line characters. Choose Lines to trace edges."
            } else {
                "Use Lines for all four directions, or add - | / and \\ to your own set."
            });
        }
    }
    if let Some(field) = by_id("ca-ramp").and_then(|e| e.dyn_into::<HtmlInputElement>().ok()) {
        let value = view.settings.custom_ramp.as_ref().map_or("", GlyphRamp::text);
        for button in all("button[name=ramp][aria-pressed]") {
            let selected = button.get_attribute("value").as_deref() == Some(value);
            set_attr(&button, "aria-pressed", if selected { "true" } else { "false" });
        }
        let changed = old.is_none_or(|o| o.settings != view.settings || o.style != view.style);
        if changed && active.as_ref() != Some(field.unchecked_ref::<Element>()) {
            if field.value() != value { field.set_value(value); }
            set_attr(&field, "aria-invalid", "false");
            if let Some(error) = by_id("ca-ramp-error") { set_text(&error, ""); }
        }
    }
    if let Some(el) = by_id("ca-gradient") {
        set_flag(&el, "hidden", view.settings.color_kind != ColorKind::Gradient);
        for (button, (_, stops)) in all("button[name=gradient]").into_iter().zip(super::GRADIENTS) {
            set_attr(&button, "aria-pressed", if view.settings.gradient == stops { "true" } else { "false" });
        }
        let colours = view.settings.gradient.map(super::hex);
        for (name, value) in STOPS.into_iter().zip(&colours) {
            if let Some(field) = el.query_selector(&format!("input[name={name}]")).ok().flatten()
                .and_then(|e| e.dyn_into::<HtmlInputElement>().ok()) {
                if field.value() != *value { field.set_value(value); }
            }
        }
        if let Some(strip) = by_id("ca-gradient-strip") {
            set_attr(&strip, "style", &format!("background:linear-gradient(to right,{})", colours.join(",")));
        }
    }

    let cols = view.settings.cols.to_string();
    let mut defaults = view.style.settings(crate::Settings::default().cols);
    view.settings.look.set_medium(&mut defaults);
    if let Some(button) = by_id("ca-auto-detail") {
        set_attr(&button, "aria-pressed", if view.auto_detail { "true" } else { "false" });
        if view.auto_detail {
            if let Some(hint) = by_id("ca-columns-hint") { set_text(&hint, ""); }
        }
    }
    let cols_changed = old.is_none_or(|o| o.settings.cols != view.settings.cols);
    for field in all("input[name=\"columns\"]").into_iter().filter_map(|e| e.dyn_into::<HtmlInputElement>().ok()) {
        if field.type_() == "range" {
            set_attr(field.unchecked_ref(), "data-reset", &defaults.cols.to_string());
        }
        if writes(&field, "columns", cols_changed) {
            field.set_value(&cols);
            if field.type_() == "range" {
                fill(&field);
            }
        }
    }

    let look = view.settings.look;
    let look_changed = old.is_none_or(|o| o.settings.look != look);
    for item in TUNES.into_iter().chain([EDGE]).chain(FOCUS.map(Tune::Dial)) {
        let key = item.key();
        if let Some(block) = doc.query_selector(&format!("[data-tune=\"{key}\"]")).ok().flatten() {
            let point_only = matches!(item, Tune::Dial(Dial::FocusX | Dial::FocusY));
            set_flag(&block, "hidden", !view.adjust.offers(item) || (point_only && view.settings.focus.brush.is_some()));
        }
        let value = item.value(&view.settings);
        let changed = old.is_none_or(|o| item.value(&o.settings) != value) || look_changed;
        // A dial has a slider and an exact number field under one name.
        let fields = all(&format!("input[name=\"{key}\"]")).into_iter().filter_map(|e| e.dyn_into::<HtmlInputElement>().ok());
        for field in fields {
            if field.type_() == "range" && (look_changed || old.is_none_or(|o| o.style != view.style)) {
                set_attr(field.unchecked_ref(), "data-reset", &item.value(&defaults));
            }
            if let (Tune::Dial(dial), true) = (item, look_changed) {
                // The knob moves a different field per look: name, range, help.
                let range = dial.range(look);
                field.set_min(&format!("{:.2}", range.start()));
                field.set_max(&format!("{:.2}", range.end()));
                field.set_step(&dial_step(dial).to_string());
                if field.type_() == "number" {
                    set_attr(field.unchecked_ref(), "aria-label", &format!("{} value", dial.label(look)));
                }
            }
            if !writes(field.unchecked_ref(), key, changed) {
                continue;
            }
            match item {
                Tune::Switch(_) => field.set_checked(value == "true"),
                _ => field.set_value(&value),
            }
            if field.type_() == "range" {
                fill(&field);
            }
        }
        if let (Tune::Dial(dial), true) = (item, look_changed) {
            if let Some(label) = doc.query_selector(&format!("label[for=\"ca-{key}\"]")).ok().flatten() {
                set_text(&label, dial.label(look));
            }
            if let (Some(help), Some(text)) = (by_id(&format!("ca-help-{key}")), dial.help(look)) {
                set_text(&help, text);
            }
        }
    }
    if let Some(el) = by_id("ca-focus-state") {
        let focus = &view.settings.focus;
        set_text(&el, if focus.strength == 0.0 { "" } else if focus.brush.is_some() { " · Painted" } else { " · On" });
    }
    if let Some(el) = by_id("ca-advanced-changed") {
        let text = match view.advanced_changed {
            0 => String::new(),
            n => format!("· {n} changed"),
        };
        set_text(&el, &text);
    }
    // Written only when the app's choice changes: the `toggle` event lands
    // after the click, so a frame in between must not undo the person's click.
    if old.is_none_or(|o| o.advanced_open != view.advanced_open) {
        if let Some(details) = by_id("ca-advanced") {
            set_flag(&details, "open", view.advanced_open);
        }
    }

    if let Some(el) = by_id("ca-size") {
        set_flag(&el, "hidden", !view.image_format());
        if old.is_none_or(|o| o.sizing != view.sizing || o.transparent != view.transparent) {
            match png_settings(view.sizing.size(), view.transparent) {
                Ok(setting) => {
                    let _ = el.remove_attribute("data-error");
                    set_attr(&el, "data-png", &setting);
                }
                Err(error) => {
                    set_attr(&el, "data-error", &error);
                    set_attr(&el, "data-png", "");
                }
            }
        }
    }
    if let Some(el) = by_id("ca-alpha") { set_flag(&el, "hidden", !view.supports_alpha()); }
    use super::{Paper, SizeMode};
    let sizing = view.sizing;
    let mode = match sizing.mode {
        SizeMode::Edge => "edge", SizeMode::Custom => "custom", SizeMode::Print => "print",
    };
    for (id, visible) in [("ca-size-edge", mode == "edge"), ("ca-custom", mode == "custom"),
        ("ca-print", mode == "print"), ("ca-padding", mode != "edge")] {
        if let Some(el) = by_id(id) {
            set_flag(&el, "hidden", !visible);
        }
    }
    let paper = match sizing.paper { Paper::A4 => "a4", Paper::A5 => "a5", Paper::Letter => "letter" };
    let orientation = if sizing.landscape { "landscape" } else { "portrait" };
    for input in all("#ca-size input[type=radio],input[name=transparent]").into_iter().filter_map(|e| e.dyn_into::<HtmlInputElement>().ok()) {
        let value = input.value();
        input.set_checked(match input.name().as_str() {
            "size-mode" => value == mode,
            "size" => value == sizing.side.to_string(),
            "export-paper" => value == paper,
            "orientation" => value == orientation,
            _ => view.transparent,
        });
    }
    // Export: one action for the chosen format, with what it will measure.
    for radio in all("input[name=\"format\"]").into_iter().filter_map(|e| e.dyn_into::<HtmlInputElement>().ok()) {
        radio.set_checked(radio.value() == view.format.ext());
    }
    if let Some(el) = by_id("ca-format-note") {
        let mut note = format_note(view.format).to_string();
        if !view.image_format() { note.push_str(" Uses the character grid. Pixel sizes do not apply."); }
        set_text(&el, &note);
    }
    if let Some(el) = by_id("ca-output") {
        set_flag(&el, "data-error", view.image_format() && view.size_error.is_some());
        let text = match (&view.size_error, &view.output) {
            (_, Some(size)) => format!("Output {size}"),
            (Some(error), _) => error.clone(),
            _ => "Load an image to see the output size.".to_string(),
        };
        set_text(&el, &text);
    }
    let can = view.can_export();
    let short = format_short(view.format);
    if old.is_none_or(|o| o.format != view.format || o.exporting != view.exporting) {
        if let Some(label) = by_id("ca-export-label") {
            label.set_inner_html(&if view.exporting {
                "Exporting…".to_string()
            } else {
                format!("<span aria-hidden=\"true\">↓ </span><span class=\"ca-wide\">Export </span>{short}")
            });
        }
    }
    if let Some(el) = by_id("ca-dims") {
        set_text(&el, view.output_short.as_deref().unwrap_or("—"));
    }
    if let Some(el) = by_id("ca-download") {
        set_text(&el, &if view.exporting { "Exporting…".to_string() } else { format!("Download {short}") });
    }
    for id in ["ca-export", "ca-download"] {
        if let Some(button) = by_id(id) {
            set_flag(&button, "disabled", !can);
            set_attr(&button, "aria-busy", if view.exporting { "true" } else { "false" });
        }
    }
    // A copy this browser cannot make stays visible but off, with the reason.
    for copy in all("button[name=\"copy\"]") {
        let allowed = match copy.get_attribute("value").as_deref() {
            Some("image") => view.clipboard.image && view.size_error.is_none(),
            _ => view.clipboard.text,
        };
        set_flag(&copy, "disabled", !view.has_still || view.readiness == Readiness::Busy || !allowed);
    }
    if let Some(el) = by_id("ca-copy-note") {
        let note = match (view.clipboard.text, view.clipboard.image) {
            (true, true) => "",
            (true, false) => "This browser cannot copy images. Export a PNG instead.",
            (false, true) => "This browser cannot copy text. Export plain text instead.",
            (false, false) => "This browser does not allow copying. Use Export instead.",
        };
        set_text(&el, note);
        set_flag(&el, "hidden", note.is_empty());
    }
    if old.is_none_or(|o| o.export != view.export) {
        if let Some(artifact) = by_id("ca-artifact") {
            match &view.export {
                Some(export) => {
                    artifact.set_inner_html(&format!("Last saved {}", saved_link(export)));
                    set_flag(&artifact, "hidden", false);
                }
                None => set_flag(&artifact, "hidden", true),
            }
        }
    }
    // The toast says what just finished. The page's script times it out;
    // a new key brings it back.
    let (key, toast) = toast(view);
    if old.is_none_or(|o| toast_key(o) != key) {
        if let (Some(el), Some(text)) = (by_id("ca-toast"), by_id("ca-toast-text")) {
            if let Some((tone, html)) = toast {
                text.set_inner_html(&html);
                set_attr(&el, "data-tone", tone);
                set_attr(&el, "data-key", &key);
            }
            set_flag(&el, "hidden", key.is_empty());
        }
    }
}

/// How far along its track a slider sits, for the CSS that colours the
/// travelled part of the track.
fn fill(range: &HtmlInputElement) {
    let num = |v: String| v.parse::<f64>().ok();
    let (Some(lo), Some(hi), Some(v)) = (num(range.min()), num(range.max()), num(range.value())) else { return };
    let share = if hi > lo { ((v - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.0 };
    set_attr(range, "style", &format!("--fill:{:.1}%", share * 100.0));
}

fn saved_link(export: &super::Export) -> String {
    let name = escape(&export.name);
    format!("<a href=\"{}\" download=\"{name}\">{name}</a> <span>{}</span>", escape(&export.url), escape(&export.detail))
}

fn toast_key(view: &View) -> String {
    toast(view).0
}

/// What the toast shows, keyed so the same news is not shown twice.
fn toast(view: &View) -> (String, Option<(&'static str, String)>) {
    match (&view.feedback, &view.export) {
        (Some(feedback @ Feedback::Error(_)), _) => (feedback.text(), Some(("error", escape(&feedback.text())))),
        (Some(feedback), _) => (feedback.text(), Some(("done", escape(&feedback.text())))),
        (None, Some(export)) if view.saved => (export.url.clone(), Some(("done", format!("Saved {}", saved_link(export))))),
        _ => (String::new(), None),
    }
}
