//! Converted stills, kept so a switch back to a recent style or setting
//! shows its result without converting again.

use std::sync::Arc;

use eframe::egui::{self, Rect};

use crate::ascii::{Cell, Settings};

/// What the results kept off screen may hold, cells and previews together.
/// Active artwork is separate. A cache miss never discards a style's settings.
pub const BUDGET: usize = 48 << 20;

/// One still converted at one set of settings, with the preview drawn from
/// it. The view, the cache and exports share the cells; none copies them.
pub struct Converted {
    pub source_gen: u64,
    pub settings: Settings,
    pub cols: u32,
    pub rows: u32,
    pub cells: Arc<Vec<Cell>>,
    /// Drawn for this result only, so it can never show another one.
    pub preview: Option<Preview>,
}

pub enum Preview {
    /// A Cells preview drawn at these device pixels.
    Texture([usize; 2], egui::TextureHandle),
    /// A Chars preview, usable while its key still fits.
    Mesh(MeshKey, Arc<egui::Mesh>),
}

/// What a Chars mesh depends on besides its grid. Glyph UVs point into
/// egui's font atlas, which grows as new sizes rasterize and is rebuilt
/// (fill drops) when nearly full or when the display scale changes.
#[derive(Clone, Copy, PartialEq)]
pub struct MeshKey {
    pub rect: Rect,
    pub ppp: f32,
    pub atlas_size: [usize; 2],
    pub atlas_fill: f32,
}

impl MeshKey {
    /// A mesh built under `self` still draws correctly under `now`.
    pub fn fits(&self, now: &MeshKey) -> bool {
        self.ppp == now.ppp
            && self.atlas_size == now.atlas_size
            && now.atlas_fill >= self.atlas_fill
            && (self.rect.min - now.rect.min).length() < 0.5
            && (self.rect.size() - now.rect.size()).length() < 0.5
    }
}

impl Converted {
    /// Nothing converted yet.
    pub fn empty() -> Self {
        Self { source_gen: 0, settings: Settings::default(), cols: 0, rows: 0, cells: Arc::default(), preview: None }
    }

    pub fn is_of(&self, source_gen: u64, settings: &Settings) -> bool {
        self.source_gen == source_gen && self.settings == *settings
    }

    fn preview_bytes(&self) -> usize {
        match &self.preview {
            None => 0,
            Some(Preview::Texture(_, tex)) => tex.size()[0] * tex.size()[1] * 4,
            Some(Preview::Mesh(_, mesh)) => {
                let (vertices, indices) = if cfg!(target_arch = "wasm32") {
                    (mesh.vertices.capacity(), mesh.indices.capacity())
                } else {
                    (mesh.vertices.len(), mesh.indices.len())
                };
                vertices * std::mem::size_of::<egui::epaint::Vertex>() + indices * 4
            }
        }
    }

    pub fn bytes(&self) -> usize {
        self.cells.len() * std::mem::size_of::<Cell>() + self.preview_bytes()
    }
}

/// Results that have left the screen, least recently shown first, within a
/// budget of bytes. A result is either on screen or here, never both.
pub struct Recent {
    budget: usize,
    kept: Vec<Converted>,
}

impl Recent {
    pub fn new(budget: usize) -> Self {
        Self { budget, kept: Vec::new() }
    }

    /// Keeps a result that just left the screen and drops the oldest until
    /// the rest fit. On the web a large mesh can crowd out an entire cycle
    /// of styles. Release the largest preview first and reuse its cells.
    pub fn keep(&mut self, result: Converted) {
        self.keep_result(result, cfg!(target_arch = "wasm32"));
    }

    fn keep_result(&mut self, mut result: Converted, web: bool) {
        if web && result.bytes() > self.budget {
            result.preview = None;
        }
        if result.bytes() > self.budget {
            return;
        }
        self.kept.push(result);
        let mut bytes = self.bytes();
        while bytes > self.budget {
            // Beyond one style cycle, evict old edits before sacrificing previews.
            if web && self.kept.len() <= crate::style::Style::ALL.len() {
                let largest = self.kept.iter_mut().max_by_key(|r| r.preview_bytes()).unwrap();
                if largest.preview.is_some() {
                    bytes -= largest.preview_bytes();
                    largest.preview = None;
                    continue;
                }
            }
            bytes -= self.kept.remove(0).bytes();
        }
    }

    /// Hands back the result for this still and these settings, if kept.
    pub fn take(&mut self, source_gen: u64, settings: &Settings) -> Option<Converted> {
        let i = self.kept.iter().position(|r| r.is_of(source_gen, settings))?;
        Some(self.kept.remove(i))
    }

    pub fn clear(&mut self) {
        self.kept.clear();
    }

    pub fn bytes(&self) -> usize {
        self.kept.iter().map(Converted::bytes).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(source_gen: u64, cols: u32, cells: usize) -> Converted {
        let cell = Cell { compact: false, paper: None, ch: '#', color: [1, 2, 3] };
        Converted {
            source_gen,
            settings: Settings { cols, ..Settings::default() },
            cols,
            rows: 1,
            cells: Arc::new(vec![cell; cells]),
            preview: None,
        }
    }

    fn cell_bytes(cells: usize) -> usize {
        cells * std::mem::size_of::<Cell>()
    }

    #[test]
    fn the_least_recently_shown_goes_first_when_over_budget() {
        let mut recent = Recent::new(cell_bytes(250));
        recent.keep(result(1, 10, 100));
        recent.keep(result(1, 20, 100));
        let back = recent.take(1, &result(1, 10, 0).settings).expect("kept");
        recent.keep(back);
        recent.keep(result(1, 30, 100));
        assert!(recent.take(1, &result(1, 20, 0).settings).is_none(), "the oldest was dropped");
        assert!(recent.take(1, &result(1, 10, 0).settings).is_some(), "the one shown again stayed");
        assert!(recent.bytes() <= cell_bytes(250));
    }

    #[test]
    fn a_result_larger_than_the_budget_is_not_kept() {
        let mut recent = Recent::new(cell_bytes(100));
        recent.keep(result(1, 10, 60));
        recent.keep(result(1, 20, 101));
        assert!(recent.take(1, &result(1, 20, 0).settings).is_none());
        assert!(recent.take(1, &result(1, 10, 0).settings).is_some(), "keeping nothing new drops nothing old");
    }

    #[test]
    fn web_revisits_reuse_cells_when_only_one_preview_fits() {
        let ctx = egui::Context::default();
        let with_preview = |cols, side| {
            let mut r = result(1, cols, 100);
            let size = [side, side];
            let image = egui::ColorImage::filled(size, egui::Color32::WHITE);
            r.preview = Some(Preview::Texture(size, ctx.load_texture("test", image, Default::default())));
            r
        };
        let budget = cell_bytes(200) + 4 * 8 * 8;
        let mut recent = Recent::new(budget);
        let large = with_preview(10, 16);
        let original = large.cells.clone();
        recent.keep_result(large, true);
        recent.keep_result(with_preview(20, 8), true);
        assert!(recent.bytes() <= budget);
        let back = recent.take(1, &result(1, 10, 0).settings).unwrap();
        assert!(Arc::ptr_eq(&back.cells, &original));
        assert!(back.preview.is_none());
        assert!(recent.take(1, &result(1, 20, 0).settings).unwrap().preview.is_some());
    }

    #[test]
    fn results_are_found_by_still_and_settings_together() {
        let mut recent = Recent::new(usize::MAX);
        recent.keep(result(1, 10, 4));
        assert!(recent.take(2, &result(1, 10, 0).settings).is_none(), "another still");
        assert!(recent.take(1, &result(1, 11, 0).settings).is_none(), "other settings");
        assert!(recent.take(1, &result(1, 10, 0).settings).is_some());
    }
}
