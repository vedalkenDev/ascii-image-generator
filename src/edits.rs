//! History owns settings only. A preview can be evicted without losing an edit.
use crate::{App, Settings, Style};

#[derive(Clone, Copy, PartialEq)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Clone)]
struct Snapshot {
    crop: Option<Crop>,
    layout: String,
    style: Style,
    auto_style: bool,
    settings: Settings,
    remembered: [Option<Settings>; Style::ALL.len()],
    reference: Option<(Style, Settings)>,
}

#[derive(Default)]
pub struct Edits {
    pub crop: Option<Crop>,
    pub layout: String,
    remembered: [Option<Settings>; Style::ALL.len()],
    pub reference: Option<(Style, Settings)>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    dragging: bool,
    recorded: bool,
}

impl Edits {
    pub fn available(&self) -> [bool; 2] {
        [!self.undo.is_empty(), !self.redo.is_empty()]
    }

    pub fn gesture(&mut self, active: bool) {
        self.dragging = active;
        self.recorded = false;
    }

    pub fn intermediate(&self) -> bool {
        self.dragging && self.recorded
    }
}

impl App {
    #[cfg(any(target_arch = "wasm32", test))]
    pub fn set_crop(&mut self, crop: Crop) {
        let Some(img) = &self.original else { return };
        let (w, h) = img.dimensions();
        if crop.w == 0 || crop.h == 0 || crop.x.saturating_add(crop.w) > w || crop.y.saturating_add(crop.h) > h {
            return;
        }
        let next = ((crop.w, crop.h) != (w, h)).then_some(crop);
        if next != self.edits.crop {
            self.edits.crop = next;
            self.refresh_source();
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            crop: self.edits.crop,
            layout: self.edits.layout.clone(),
            style: self.style,
            auto_style: self.auto_style,
            settings: self.settings,
            remembered: self.edits.remembered,
            reference: self.edits.reference,
        }
    }

    pub fn edit(&mut self, apply: impl FnOnce(&mut Self)) {
        let before = self.snapshot();
        apply(self);
        let changed = before.settings != self.settings || before.style != self.style;
        self.dirty |= changed;
        if !changed && before.crop == self.edits.crop && before.layout == self.edits.layout
            && before.reference == self.edits.reference
        {
            return;
        }
        self.edits.redo.clear();
        if !self.edits.intermediate() {
            if self.edits.undo.len() == 64 {
                self.edits.undo.remove(0);
            }
            self.edits.undo.push(before);
            self.edits.recorded = true;
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn history_entries(&self) -> impl Iterator<Item = (Style, Settings, Option<Crop>)> + '_ {
        let entry = |s: &Snapshot| (s.style, s.settings, s.crop);
        self.edits.undo.iter().map(entry)
            .chain(std::iter::once((self.style, self.settings, self.edits.crop)))
            .chain(self.edits.redo.iter().rev().map(entry))
    }

    pub fn history_position(&self) -> usize {
        self.edits.undo.len()
    }

    pub fn jump_history(&mut self, position: usize) {
        let current_position = self.history_position();
        if position == current_position || position > current_position + self.edits.redo.len() {
            return;
        }
        self.edits.gesture(false);
        let current = self.snapshot();
        let edits = &mut self.edits;
        let (from, to) = if position > current_position {
            (&mut edits.redo, &mut edits.undo)
        } else {
            (&mut edits.undo, &mut edits.redo)
        };
        to.push(current);
        // Transfer skipped snapshots without rebuilding intermediate crops.
        let skipped = current_position.abs_diff(position) - 1;
        to.extend(from.drain(from.len() - skipped..).rev());
        let old = from.pop().unwrap();
        self.dirty |= self.settings != old.settings || self.style != old.style;
        self.style = old.style;
        self.auto_style = old.auto_style;
        self.settings = old.settings;
        edits.remembered = old.remembered;
        edits.reference = old.reference;
        edits.layout = old.layout;
        if edits.crop != old.crop {
            edits.crop = old.crop;
            self.refresh_source();
        }
    }

    pub fn select(&mut self, style: Style, settings: Settings) {
        if self.style != style {
            self.edits.remembered[self.style.index()] = Some(self.settings);
        }
        self.style = style;
        self.settings = settings;
        self.dirty = true;
    }

    pub fn apply_style(&mut self, style: Style) {
        if self.style != style {
            let cols = self.settings.cols;
            let saved =
                self.edits.remembered[style.index()].unwrap_or_else(|| style.settings(cols));
            self.select(style, Settings { cols, ..saved });
        }
    }

    pub fn swap_reference(&mut self) {
        if let Some((style, settings)) = self.edits.reference {
            self.edits.reference = Some((self.style, self.settings));
            self.select(style, settings);
        }
    }
}
