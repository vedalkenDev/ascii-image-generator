//! Viewing the source and magnifying the artwork never modify the export grid.
use crate::{egui, paint_preview, paint_texture, App, Rect, Vec2};

pub struct Inspection {
    pub zoom: f32,
    pub original: bool,
    offset: Vec2,
    center: Vec2,
    source: Option<egui::TextureHandle>,
    #[cfg(target_arch = "wasm32")]
    published: Option<(Rect, Rect)>,
}

impl Default for Inspection {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            original: false,
            offset: Vec2::ZERO,
            center: Vec2::ZERO,
            source: None,
            #[cfg(target_arch = "wasm32")]
            published: None,
        }
    }
}

impl Inspection {
    pub fn touch(&mut self, midpoint: Vec2, delta: Vec2, factor: f32) {
        self.scale(factor, midpoint - self.center);
        if self.zoom > 1.0 {
            self.offset += delta;
        }
    }

    pub fn scale(&mut self, factor: f32, anchor: Vec2) {
        let old = self.zoom;
        self.zoom = (self.zoom * factor).clamp(1.0, 4.0);
        self.offset = if self.zoom == 1.0 {
            Vec2::ZERO
        } else {
            anchor + (self.offset - anchor) * (self.zoom / old)
        };
    }
}

impl App {
    pub fn inspect(&mut self, ui: &mut egui::Ui, fit: Rect, avail: Rect) {
        let clip = ui.clip_rect().intersect(avail);
        #[cfg(target_arch = "wasm32")]
        let clip = if crate::panel::web::interacting() { ui.ctx().screen_rect() } else { clip };
        let response = ui.allocate_rect(avail, egui::Sense::click_and_drag());
        let view = &mut self.inspection;
        view.center = fit.center().to_vec2();
        if response.double_clicked() {
            view.scale(
                if view.zoom > 1.0 { 0.0 } else { 2.0 },
                response.interact_pointer_pos().unwrap_or(fit.center()) - fit.center(),
            );
        } else if response.hovered() || response.dragged() {
            let (scale, anchor) = ui.input(|input| {
                let scale = input
                    .multi_touch()
                    .map(|t| t.zoom_delta)
                    .unwrap_or_else(|| {
                        if input.modifiers.command {
                            input.zoom_delta()
                        } else {
                            (input.raw_scroll_delta.y * 0.002).exp()
                        }
                    });
                (scale, input.pointer.hover_pos().unwrap_or(fit.center()))
            });
            if scale.is_finite() && scale != 1.0 {
                view.scale(scale, anchor - fit.center());
            }
            if view.zoom > 1.0 {
                let hand = ui.input(|input| input.key_down(egui::Key::Space));
                ui.ctx().set_cursor_icon(if response.dragged() {
                    egui::CursorIcon::Grabbing
                } else if hand {
                    egui::CursorIcon::Grab
                } else {
                    egui::CursorIcon::Move
                });
            }
            if view.zoom > 1.0 && response.dragged() {
                view.offset += response.drag_delta();
            }
        }
        let size = fit.size() * view.zoom;
        let bound = ((size - avail.size()) * 0.5).max(Vec2::ZERO);
        view.offset = view.offset.clamp(-bound, bound);
        let rect = Rect::from_center_size(fit.center() + view.offset, size);
        ui.set_clip_rect(clip);
        #[cfg(target_arch = "wasm32")]
        {
            // Publish both the whole image and the visible portion in backing pixels.
            let scale = ui.ctx().pixels_per_point();
            let pixels = |r: Rect| Rect::from_min_max(r.min * scale, r.max * scale);
            let bounds = (pixels(rect), pixels(rect.intersect(ui.clip_rect())));
            if view.published != Some(bounds) {
                crate::panel::web::artwork_bounds(bounds.0, bounds.1);
                view.published = Some(bounds);
            }
        }
        if view.original {
            let img = self.source.as_ref().unwrap();
            let texture = view.source.get_or_insert_with(|| {
                let img = crate::io::downscale_max_side(
                    img.as_ref().clone(),
                    ui.input(|i| i.max_texture_side) as u32,
                );
                ui.ctx().load_texture(
                    "source",
                    egui::ColorImage::from_rgba_unmultiplied(
                        [img.width() as usize, img.height() as usize],
                        img.as_raw(),
                    ),
                    egui::TextureOptions::LINEAR,
                )
            });
            paint_texture(ui, rect, texture);
        } else {
            paint_preview(ui, rect, self);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinch_keeps_the_point_under_the_moving_midpoint() {
        let mut view = Inspection { center: Vec2::new(300.0, 200.0), ..Inspection::default() };
        let start = Vec2::new(240.0, 220.0);
        let drag = Vec2::new(13.0, -10.0);
        view.touch(start, drag, 2.0);
        assert_eq!(view.center + view.offset + (start - view.center) * view.zoom, start + drag);
        view.touch(start + drag, -drag, 1.0);
        assert_eq!(view.offset, Vec2::new(60.0, -20.0));
        view.touch(start, drag, 0.2);
        assert_eq!((view.zoom, view.offset), (1.0, Vec2::ZERO));
    }
}
