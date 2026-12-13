//! Where stills arrive from outside the app: the page's own web import and
//! capture (`studio/import.js`), and the "Send to ASCII" browser extension,
//! whose bridge runs in this page as a content script.
//!
//! Both hand over a still with `window.postMessage`. Only messages this
//! window posted to itself, on its own origin, in the exact shape below are
//! accepted; the bytes then take the same decode path as an opened file.
//! Every accepted transfer is answered with an ack so the sender can clear
//! its pending copy or try another source, and a repeated id gets the first
//! answer again instead of a reload. A sender that reports failures itself
//! sets `quiet`, so a candidate it can replace never shows as an error.
//!
//! In:  `{channel:"send-to-ascii", v:1, kind:"still", id, name, bytes, quiet?}`
//! Out: `{channel:"cosmic-archive", v:1, kind:"ready"}` once listening,
//!      `{channel:"cosmic-archive", v:1, kind:"ack", id, ok, error?}`.

/// Largest still the page takes in one transfer.
pub const MAX_BYTES: usize = 25 * 1024 * 1024;
/// Longest name kept for the status line.
const MAX_NAME: usize = 80;

/// Why a transfer was refused before decoding.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    BadId,
    Empty,
    TooLarge(usize),
}

impl Refusal {
    pub fn message(&self) -> String {
        match self {
            Refusal::BadId => "That image transfer was malformed.".into(),
            Refusal::Empty => "That image file is empty.".into(),
            Refusal::TooLarge(n) => format!(
                "That image is {} MB. The generator takes up to {} MB.",
                n.div_ceil(1024 * 1024),
                MAX_BYTES / (1024 * 1024)
            ),
        }
    }
}

/// Transfer ids are short opaque tokens the sender makes.
pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Checks a transfer's envelope before any decode work.
pub fn accept(id: &str, len: usize) -> Result<(), Refusal> {
    if !valid_id(id) {
        return Err(Refusal::BadId);
    }
    if len == 0 {
        return Err(Refusal::Empty);
    }
    if len > MAX_BYTES {
        return Err(Refusal::TooLarge(len));
    }
    Ok(())
}

/// A display name from whatever the source page called the image: the last
/// path segment, no query, no control characters, bounded length.
pub fn clean_name(raw: &str) -> String {
    let tail = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let tail = tail.split(['?', '#']).next().unwrap_or("");
    let cleaned: String = tail
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | '"' | '`'))
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        return "sent image".into();
    }
    cleaned.chars().take(MAX_NAME).collect()
}

#[cfg(target_arch = "wasm32")]
pub use web::listen;

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::sync::mpsc::Sender;

    use eframe::egui;
    use js_sys::{ArrayBuffer, Object, Reflect, Uint8Array};
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use web_sys::MessageEvent;

    use super::{accept, clean_name};
    use crate::{io, Job};

    const IN: &str = "send-to-ascii";
    const OUT: &str = "cosmic-archive";
    const REMEMBERED: usize = 16;

    thread_local! {
        /// Recent transfers and how each ended, so a retried post is
        /// answered without decoding or replacing the still twice.
        static SEEN: RefCell<VecDeque<(String, Result<(), String>)>> =
            const { RefCell::new(VecDeque::new()) };
    }

    fn field(obj: &JsValue, key: &str) -> JsValue {
        Reflect::get(obj, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
    }

    fn post(window: &web_sys::Window, fields: &[(&str, JsValue)]) {
        let msg = Object::new();
        let _ = Reflect::set(&msg, &"channel".into(), &OUT.into());
        let _ = Reflect::set(&msg, &"v".into(), &JsValue::from_f64(1.0));
        for (k, v) in fields {
            let _ = Reflect::set(&msg, &JsValue::from_str(k), v);
        }
        if let Ok(origin) = window.location().origin() {
            let _ = window.post_message(&msg, &origin);
        }
    }

    fn ack(window: &web_sys::Window, id: &str, result: &Result<(), String>) {
        let mut fields = vec![
            ("kind", JsValue::from_str("ack")),
            ("id", JsValue::from_str(id)),
            ("ok", JsValue::from_bool(result.is_ok())),
        ];
        if let Err(e) = result {
            fields.push(("error", JsValue::from_str(e)));
        }
        post(window, &fields);
    }

    /// Starts taking stills and tells the senders the page is ready.
    pub fn listen(tx: Sender<Job>, ctx: egui::Context) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let me = window.clone();
        let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
            // Only this window, on this origin: the page's scripts and the
            // extension's content script share it, a framed or opener page
            // never does.
            let from_self = event
                .source()
                .and_then(|s| s.dyn_into::<web_sys::Window>().ok())
                .is_some_and(|s| s == me);
            if !from_self || Some(event.origin()) != me.location().origin().ok() {
                return;
            }
            let data = event.data();
            if !data.is_object()
                || field(&data, "channel").as_string().as_deref() != Some(IN)
                || field(&data, "v").as_f64() != Some(1.0)
                || field(&data, "kind").as_string().as_deref() != Some("still")
            {
                return;
            }
            let Some(id) = field(&data, "id").as_string() else {
                return;
            };
            if let Some(prev) = SEEN.with(|s| {
                s.borrow().iter().find(|(seen, _)| *seen == id).map(|(_, r)| r.clone())
            }) {
                ack(&me, &id, &prev);
                return;
            }
            let report = |e: &str| {
                if field(&data, "quiet").as_bool() != Some(true) {
                    let _ = tx.send(Job::Failed(e.to_owned()));
                }
            };
            let bytes = field(&data, "bytes");
            let len = bytes
                .dyn_ref::<ArrayBuffer>()
                .map(|b| b.byte_length() as usize)
                .unwrap_or(0);
            let result = match accept(&id, len) {
                Err(refusal) => {
                    let e = refusal.message();
                    if refusal != super::Refusal::BadId {
                        report(&e);
                    }
                    Err(e)
                }
                Ok(()) => {
                    let name = clean_name(&field(&data, "name").as_string().unwrap_or_default());
                    let mut buf = vec![0u8; len];
                    Uint8Array::new(&bytes).copy_to(&mut buf);
                    match io::load_bytes(&buf) {
                        Ok(img) => {
                            let _ = tx.send(Job::Loaded { name, img });
                            Ok(())
                        }
                        Err(e) => {
                            report(&e);
                            Err(e)
                        }
                    }
                }
            };
            ctx.request_repaint();
            if super::valid_id(&id) {
                SEEN.with(|s| {
                    let mut s = s.borrow_mut();
                    if s.len() == REMEMBERED {
                        s.pop_front();
                    }
                    s.push_back((id.clone(), result.clone()));
                });
            }
            ack(&me, &id, &result);
        });
        let _ = window
            .add_event_listener_with_callback("message", on_message.as_ref().unchecked_ref());
        on_message.forget();

        if let Some(root) = window.document().and_then(|d| d.document_element()) {
            let _ = root.set_attribute("data-send-to-ascii", "1");
        }
        post(&window, &[("kind", JsValue::from_str("ready"))]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_short_tokens() {
        assert!(valid_id("a1-B2"));
        assert!(valid_id(&"x".repeat(64)));
        assert!(!valid_id(""));
        assert!(!valid_id(&"x".repeat(65)));
        assert!(!valid_id("a b"));
        assert!(!valid_id("../x"));
        assert!(!valid_id("é"));
    }

    #[test]
    fn envelope_bounds() {
        assert_eq!(accept("t1", 1), Ok(()));
        assert_eq!(accept("t1", MAX_BYTES), Ok(()));
        assert_eq!(accept("t1", 0), Err(Refusal::Empty));
        assert_eq!(accept("t1", MAX_BYTES + 1), Err(Refusal::TooLarge(MAX_BYTES + 1)));
        assert_eq!(accept("bad id", 10), Err(Refusal::BadId));
        assert!(Refusal::TooLarge(30 * 1024 * 1024).message().contains("30 MB"));
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("https://cdn.x/a/b/photo.jpg?w=200#f"), "photo.jpg");
        assert_eq!(clean_name("C:\\pics\\cat.png"), "cat.png");
        assert_eq!(clean_name("evil\u{0007}<b>.png"), "evilb.png");
        assert_eq!(clean_name(""), "sent image");
        assert_eq!(clean_name("   "), "sent image");
        assert_eq!(clean_name("https://x.y/dir/"), "sent image");
        assert_eq!(clean_name(&"n".repeat(200)).chars().count(), 80);
    }
}
