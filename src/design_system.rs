//! Values derived from the existing application interface.
use eframe::egui::Color32;

mod palette {
    use super::Color32;
    pub const NEAR_BLACK: Color32 = Color32::from_rgb(0x05, 0x05, 0x08);
    pub const CHARCOAL: Color32 = Color32::from_rgb(0x24, 0x2a, 0x30);
    pub const CREAM: Color32 = Color32::from_rgb(0xf4, 0xf3, 0xe8);
    pub const SAGE: Color32 = Color32::from_rgb(0x93, 0x9e, 0x7a);
    pub const TEAL: Color32 = Color32::from_rgb(0x3f, 0xb6, 0xaf);
    pub const AMBER: Color32 = Color32::from_rgb(0xc1, 0x8d, 0x5d);
    pub const CORAL: Color32 = Color32::from_rgb(0xd9, 0x63, 0x50);
}

pub mod color {
    use super::{palette, Color32};
    pub const SURFACE: Color32 = palette::NEAR_BLACK;
    pub const SURFACE_RAISED: Color32 = palette::CHARCOAL;
    pub const TEXT: Color32 = palette::CREAM;
    pub const TEXT_SUBTLE: Color32 = palette::SAGE;
    pub const ACCENT: Color32 = palette::TEAL;
    pub const VALUE: Color32 = palette::AMBER;
    pub const ERROR: Color32 = palette::CORAL;
}

pub mod size {
    pub const ACTION_HEIGHT: f32 = 40.0;
}

/// Control panel rhythm, tightest to widest.
pub mod space {
    /// A dial's label row to its track.
    pub const LABEL: f32 = 2.0;
    /// Siblings in one grid or row.
    pub const ITEM: f32 = 6.0;
    /// Stacked labelled controls, and a sub-choice under the choice it refines.
    pub const CONTROL: f32 = 10.0;
    /// Extra room above a heading inside a section.
    pub const SUBGROUP: f32 = 6.0;
    /// Extra room above a section heading.
    pub const SECTION: f32 = 16.0;
}
