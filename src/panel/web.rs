//! Mounts the controls panel into the page and keeps it in step with the app.
//! Controls post commands into the app's job inbox; after each frame `sync`
//! writes back whatever the app now says, so the panel never holds state.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::Sender;

use eframe::egui;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, Event, HtmlElement, HtmlInputElement, KeyboardEvent};

use super::{escape, markup, parse, tune_name, tune_value, tuning_markup, Readiness, View};
use crate::{App, Job};

thread_local! {
    /// The view last written to the page.
    static SHOWN: RefCell<Option<View>> = const { RefCell::new(None) };
    /// Fields the person just edited, rewritten even if the app did not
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
    if on {
        let _ = el.set_attribute(attr, "");
    } else {
        let _ = el.remove_attribute(attr);
    }
}

fn set_open(doc: &Document, open: bool) {
    if let Some(toggle) = doc.get_element_by_id("ca-toggle") {
        let _ = toggle.set_attribute("aria-expanded", if open { "true" } else { "false" });
    }
    if let Some(panel) = doc.get_element_by_id("ca-panel") {
        set_flag(&panel, "hidden", !open);
    }
}

/// Builds the panel and wires its events. Does nothing on a page without one.
pub fn install(tx: Sender<Job>, ctx: egui::Context) {
    let Some(doc) = document() else { return };
    let (Some(panel), Some(toggle)) = (doc.get_element_by_id("ca-panel"), doc.get_element_by_id("ca-toggle")) else {
        return;
    };
    load_font(&doc);
    panel.set_inner_html(&markup());

    let send = Rc::new(move |name: &str, value: &str| {
        if let Some(command) = parse(name, value) {
            let _ = tx.send(Job::Command(command));
        }
        ctx.request_repaint();
    });

    let post = send.clone();
    listen(&panel, "change", move |event| {
        let Some(input) = event.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok()) else { return };
        let name = input.name();
        let value = if input.type_() == "checkbox" { input.checked().to_string() } else { input.value() };
        if input.type_() == "number" {
            EDITED.with(|e| e.borrow_mut().push(name.clone()));
        }
        post(&name, &value);
    });

    let post = send.clone();
    listen(&panel, "click", move |event| {
        let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else { return };
        let Ok(Some(button)) = target.closest("button[name]") else { return };
        let name = button.get_attribute("name").unwrap_or_default();
        if name == "open" {
            // Opened here, inside the click, or the browser blocks the picker.
            crate::click_still_input();
        } else {
            post(&name, &button.get_attribute("value").unwrap_or_default());
        }
    });

    if let Some(details) = doc.get_element_by_id("ca-tune") {
        let post = send.clone();
        let el = details.clone();
        // `toggle` does not bubble, so it is heard on the element itself.
        listen(&details, "toggle", move |_| post("tuning", &el.has_attribute("open").to_string()));
    }

    let page = doc.clone();
    listen(&panel, "keydown", move |event| {
        let Some(key) = event.dyn_ref::<KeyboardEvent>() else { return };
        if key.key() == "Escape" {
            set_open(&page, false);
            if let Some(toggle) = page.get_element_by_id("ca-toggle").and_then(|t| t.dyn_into::<HtmlElement>().ok()) {
                let _ = toggle.focus();
            }
        }
    });

    let page = doc.clone();
    listen(&toggle, "click", move |_| {
        let open = page
            .get_element_by_id("ca-toggle")
            .is_some_and(|t| t.get_attribute("aria-expanded").as_deref() == Some("true"));
        set_open(&page, !open);
    });
    set_flag(&toggle, "disabled", false);
}

/// Lets the panel's CSS use the app's own face from the bytes already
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
    if doc.get_element_by_id("ca-panel").is_none() {
        return;
    }
    SHOWN.with(|s| {
        let old = s.borrow();
        write(&doc, old.as_ref(), &view, &edited);
    });
    SHOWN.with(|s| *s.borrow_mut() = Some(view));
}

fn write(doc: &Document, old: Option<&View>, view: &View, edited: &[String]) {
    let by_id = |id: &str| doc.get_element_by_id(id);
    let input = |selector: &str| {
        doc.query_selector(selector)
            .ok()
            .flatten()
            .and_then(|el| el.dyn_into::<HtmlInputElement>().ok())
    };
    let differs = |pick: &dyn Fn(&View) -> String| old.is_none_or(|o| pick(o) != pick(view));

    if let Some(status) = by_id("ca-status") {
        let state = match view.readiness {
            Readiness::Empty => "empty",
            Readiness::Busy => "busy",
            Readiness::Ready => "ready",
            Readiness::Error => "error",
        };
        let _ = status.set_attribute("data-state", state);
    }
    for (id, text) in [("ca-state", view.status.as_str()), ("ca-notice", view.notice.as_str())] {
        // Same text is not rewritten, so the live region only speaks on change.
        if let Some(el) = by_id(id).filter(|el| el.text_content().as_deref() != Some(text)) {
            el.set_text_content(Some(text));
        }
    }
    if let Some(open) = by_id("ca-open") {
        open.set_text_content(Some(view.open_label));
        set_flag(&open, "disabled", view.readiness == Readiness::Busy);
    }

    for (name, chosen) in [("preset", view.preset), ("look", Some(view.look)), ("mark", view.mark), ("colour", view.colour)] {
        if let Ok(list) = doc.query_selector_all(&format!("input[name=\"{name}\"]")) {
            for i in 0..list.length() {
                if let Some(radio) = list.item(i).and_then(|n| n.dyn_into::<HtmlInputElement>().ok()) {
                    radio.set_checked(chosen.is_some_and(|c| radio.value() == c.to_string()));
                }
            }
        }
    }
    if let Ok(list) = doc.query_selector_all("[data-when=\"choosing\"]") {
        for i in 0..list.length() {
            if let Some(el) = list.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                set_flag(&el, "hidden", view.mark.is_none());
            }
        }
    }

    if differs(&|v| v.settings.cols.to_string()) || edited.iter().any(|n| n == "columns") {
        if let Some(cols) = input("input[name=\"columns\"]") {
            cols.set_value(&view.settings.cols.to_string());
        }
    }

    let rebuild = old.is_none_or(|o| o.tuning != view.tuning);
    if rebuild {
        if let Some(tuning) = by_id("ca-tuning") {
            tuning.set_inner_html(&tuning_markup(&view.tuning, &view.settings));
        }
    } else {
        for item in view.tuning.iter().flat_map(|g| g.items.iter().copied()) {
            let name = tune_name(item);
            let value = tune_value(item, &view.settings);
            let stale = edited.iter().any(|n| n == name);
            if !stale && old.is_some_and(|o| tune_value(item, &o.settings) == value) {
                continue;
            }
            if let Some(field) = input(&format!("#ca-tuning [name=\"{name}\"]")) {
                if field.type_() == "checkbox" {
                    field.set_checked(value == "true");
                } else {
                    field.set_value(&value);
                }
            }
        }
    }
    if let Some(details) = by_id("ca-tune") {
        if details.has_attribute("open") != view.tuning_open {
            set_flag(&details, "open", view.tuning_open);
        }
    }

    if let Some(save) = by_id("ca-save") {
        set_flag(&save, "disabled", !view.has_still);
    }
    if differs(&|v| v.export.as_ref().map(|e| e.url.clone()).unwrap_or_default()) {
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
