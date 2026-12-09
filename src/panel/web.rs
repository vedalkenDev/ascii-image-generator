//! Mounts the sidebar into the page and keeps it in step with the app.
//! Controls post commands into the app's job inbox; after each frame `sync`
//! writes back whatever the app now says, so the sidebar never holds state.
//! The markup is written once. `sync` only changes attributes, values and
//! text, so a focused control is never replaced under the keyboard.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::Sender;

use eframe::egui;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, Event, HtmlInputElement, HtmlSelectElement};

use super::{dial_step, escape, format_note, format_short, markup, parse, Feedback, Readiness, Tune, View, TUNES};
use crate::{App, Job};

thread_local! {
    /// The view last written to the page.
    static SHOWN: RefCell<Option<View>> = const { RefCell::new(None) };
    /// Fields the person just committed, rewritten even if the app did not
    /// change, so a rejected or clamped entry shows the value in force.
    static EDITED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn document() -> Option<Document> {
    web_sys::window()?.document()
}

fn listen(target: &Element, event: &str, handler: impl FnMut(Event) + 'static) {
    let closure = Closure::<dyn FnMut(Event)>::new(handler);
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

/// Builds the sidebar and wires its events. Does nothing on a page without one.
pub fn install(tx: Sender<Job>, ctx: egui::Context) {
    let Some(doc) = document() else { return };
    let Some(panel) = doc.get_element_by_id("ca-panel") else { return };
    load_font(&doc);
    panel.set_inner_html(&markup());
    let _ = panel.remove_attribute("aria-busy");

    let send = Rc::new(move |name: &str, value: &str| {
        if let Some(command) = parse(name, value) {
            let _ = tx.send(Job::Command(command));
        }
        ctx.request_repaint();
    });

    // Ranges post as they move; typed numbers wait for `change`, so a
    // half-typed value is not clamped while the person is still typing.
    let post = send.clone();
    listen(&panel, "input", move |event| {
        let Some(input) = event.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok()) else { return };
        if input.type_() == "range" {
            post(&input.name(), &input.value());
        }
    });

    let post = send.clone();
    listen(&panel, "change", move |event| {
        let Some(target) = event.target() else { return };
        if let Some(select) = target.dyn_ref::<HtmlSelectElement>() {
            post(&select.name(), &select.value());
            return;
        }
        let Some(input) = target.dyn_ref::<HtmlInputElement>() else { return };
        let name = input.name();
        let value = if input.type_() == "checkbox" { input.checked().to_string() } else { input.value() };
        if matches!(input.type_().as_str(), "number" | "range") {
            EDITED.with(|e| e.borrow_mut().push(name.clone()));
        }
        post(&name, &value);
    });

    let post = send.clone();
    listen(&panel, "click", move |event| {
        let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else { return };
        let Ok(Some(button)) = target.closest("button[name]") else { return };
        // Reset stays focusable while there is nothing to reset, so it says
        // so with `aria-disabled` instead of leaving the keyboard stranded.
        if button.has_attribute("disabled") || button.get_attribute("aria-disabled").as_deref() == Some("true") {
            return;
        }
        let name = button.get_attribute("name").unwrap_or_default();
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

/// Lets the sidebar's CSS use the app's own face from the bytes already
/// compiled in, instead of a second download.
fn load_font(doc: &Document) {
    let Some(bytes) = crate::io::mono_font_bytes() else { return };
    let array = js_sys::Uint8Array::from(bytes.as_slice());
    let props = web_sys::BlobPropertyBag::new();
    props.set_type("font/ttf");
    let Ok(blob) = web_sys::Blob::new_with_u8_array_sequence_and_options(&js_sys::Array::of1(&array), &props) else {
        return;
    };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else { return };
    let (Ok(style), Ok(Some(head))) = (doc.create_element("style"), doc.query_selector("head")) else { return };
    style.set_text_content(Some(&format!(
        "@font-face{{font-family:\"Archive Mono\";src:url({url}) format(\"truetype\");font-display:swap}}"
    )));
    let _ = head.append_child(&style);
}

/// Writes the app's current state into the page when it changed.
pub fn sync(app: &App) {
    let view = View::of(app);
    let edited = EDITED.with(|e| std::mem::take(&mut *e.borrow_mut()));
    let unchanged = SHOWN.with(|s| s.borrow().as_ref() == Some(&view));
    if unchanged && edited.is_empty() {
        return;
    }
    let Some(doc) = document() else { return };
    if doc.get_element_by_id("ca-export").is_none() {
        return;
    }
    SHOWN.with(|s| write(&doc, s.borrow().as_ref(), &view, &edited));
    SHOWN.with(|s| *s.borrow_mut() = Some(view));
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
    }
    if let Some(el) = by_id("ca-notice") {
        set_text(&el, &view.notice);
    }
    if let Some(panel) = by_id("ca-panel") {
        set_attr(&panel, "data-state", if view.has_still { "ready" } else { "empty" });
    }
    if let Some(open) = by_id("ca-open") {
        set_text(&open, view.open_label);
        set_flag(&open, "disabled", view.readiness == Readiness::Busy);
    }

    // Style: the base style stays chosen; tuning away marks it custom.
    let style = view.style.index().to_string();
    for radio in all("input[name=\"style\"]").into_iter().filter_map(|e| e.dyn_into::<HtmlInputElement>().ok()) {
        radio.set_checked(radio.value() == style);
    }
    if let Some(el) = by_id("ca-style-state") {
        set_text(&el, if view.custom { "Custom" } else { "" });
    }
    if let Some(el) = by_id("ca-style-note") {
        let note = if view.custom {
            format!("{}. Tuned by hand; Reset returns to {}, keeping detail.", view.style.note(), view.style.name())
        } else {
            format!("{}.", view.style.note())
        };
        set_text(&el, &note);
    }
    if let Some(reset) = by_id("ca-reset") {
        set_text(&reset, &format!("Reset to {}", view.style.name()));
        set_attr(&reset, "aria-disabled", if view.custom { "false" } else { "true" });
    }

    for (name, chosen) in [("mark", view.mark), ("colour", view.colour)] {
        for radio in all(&format!("input[name=\"{name}\"]")).into_iter().filter_map(|e| e.dyn_into::<HtmlInputElement>().ok()) {
            radio.set_checked(chosen.is_some_and(|c| radio.value() == c.to_string()));
        }
    }
    for el in all("[data-when=\"choosing\"]") {
        set_flag(&el, "hidden", view.mark.is_none());
    }

    let cols = view.settings.cols.to_string();
    let cols_changed = old.is_none_or(|o| o.settings.cols != view.settings.cols);
    for field in all("input[name=\"columns\"]").into_iter().filter_map(|e| e.dyn_into::<HtmlInputElement>().ok()) {
        if writes(&field, "columns", cols_changed) {
            field.set_value(&cols);
        }
    }

    let look = view.settings.look;
    let look_changed = old.is_none_or(|o| o.settings.look != look);
    for item in TUNES {
        let key = item.key();
        if let Some(block) = doc.query_selector(&format!("[data-tune=\"{key}\"]")).ok().flatten() {
            set_flag(&block, "hidden", !view.adjust.offers(item));
        }
        let value = item.value(&view.settings);
        let changed = old.is_none_or(|o| item.value(&o.settings) != value) || look_changed;
        // A dial has a slider and an exact number field under one name.
        let fields = all(&format!("input[name=\"{key}\"]")).into_iter().filter_map(|e| e.dyn_into::<HtmlInputElement>().ok());
        for field in fields {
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

    // Export: one action for the chosen format, with what it will measure.
    if let Some(select) = by_id("ca-format").and_then(|e| e.dyn_into::<HtmlSelectElement>().ok()) {
        if select.value() != view.format.ext() {
            select.set_value(view.format.ext());
        }
    }
    if let Some(el) = by_id("ca-format-note") {
        set_text(&el, format_note(view.format));
    }
    if let Some(el) = by_id("ca-output") {
        let text = match &view.output {
            Some(size) => format!("Output {size}"),
            None => "Load a still to see the output size.".to_string(),
        };
        set_text(&el, &text);
    }
    let can = view.can_export();
    if let Some(export) = by_id("ca-export") {
        let label = if view.exporting { "Exporting…".to_string() } else { format!("Export {}", format_short(view.format)) };
        set_text(&export, &label);
        set_flag(&export, "disabled", !can);
        set_attr(&export, "aria-busy", if view.exporting { "true" } else { "false" });
    }
    // A copy this browser cannot make stays visible but off, with the reason.
    for copy in all("button[name=\"copy\"]") {
        let allowed = match copy.get_attribute("value").as_deref() {
            Some("image") => view.clipboard.image,
            _ => view.clipboard.text,
        };
        set_flag(&copy, "disabled", !can || !allowed);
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
    // What the last copy or failure did, beside the action that caused it.
    if let Some(el) = by_id("ca-feedback") {
        let tone = match &view.feedback {
            Some(Feedback::Error(_)) => "error",
            _ => "done",
        };
        set_attr(&el, "data-tone", tone);
        set_text(&el, &view.feedback.as_ref().map(Feedback::text).unwrap_or_default());
        set_flag(&el, "hidden", view.feedback.is_none());
    }
    if old.is_none_or(|o| o.export != view.export) {
        if let Some(artifact) = by_id("ca-artifact") {
            match &view.export {
                Some(export) => {
                    let name = escape(&export.name);
                    artifact.set_inner_html(&format!(
                        "Saved <a href=\"{}\" download=\"{name}\">{name}</a> <span>{}</span>",
                        escape(&export.url),
                        escape(&export.detail)
                    ));
                    set_flag(&artifact, "hidden", false);
                }
                None => set_flag(&artifact, "hidden", true),
            }
        }
    }
}
