use super::{fill_attr, glyph_metrics, xml_escape, Cell, RgbaImage};
use crate::ascii::Placement;
use std::fmt::Write;

pub(super) fn paper(grid: &[Cell]) -> [u8; 3] {
    match grid.first().and_then(|c| c.placement) {
        Some(p) if p.light_paper => [0xf6, 0xf1, 0xe5],
        Some(_) => [0x10, 0x11, 0x12],
        None => [5, 5, 8],
    }
}

fn center(p: Placement, origin: (u32, u32), cell: (u32, u32)) -> (f32, f32) {
    let half = p.span as f32 * 0.5;
    (
        origin.0 as f32 + (half + p.dx as f32 / 100.0) * cell.0 as f32,
        origin.1 as f32 + (half + p.dy as f32 / 100.0) * cell.1 as f32,
    )
}

pub(super) fn stroke(height: u32) -> f32 {
    height as f32 * 0.052
}

// A block already fills its box. Letters need room for the font's bearings.
fn scale(ch: char, span: u8) -> (f32, f32) {
    let s = f32::from(span);
    if ch == '█' {
        (s, s)
    } else {
        (s * 1.10, s * 1.30)
    }
}

pub(super) fn svg(cols: u32, grid: &[Cell], (cw, ch): (u32, u32), out: &mut String) {
    let (fs, stretch, baseline) = glyph_metrics(cw, ch);
    let left = -0.5 * cw as f32 / stretch;
    let top = baseline - 0.5 * ch as f32;
    writeln!(
        out,
        r#"<g font-family="Noto Sans Mono, ui-monospace, monospace" font-size="{fs:.3}">"#
    )
    .unwrap();
    for (i, cell) in grid.iter().enumerate() {
        if cell.ch == ' ' {
            continue;
        }
        let p = cell.placement.unwrap();
        let origin = (i as u32 % cols * cw, i as u32 / cols * ch);
        let (x, y) = center(p, origin, (cw, ch));
        let (sx, sy) = scale(cell.ch, p.span);
        let sx = stretch * sx;
        let color = fill_attr(cell.color);
        let width = stroke(ch);
        writeln!(out, r#"<text transform="translate({x} {y}) rotate({}) scale({sx} {})" x="{left}" y="{top}" fill="{color}" stroke="{color}" stroke-width="{width}" stroke-linejoin="round">{}</text>"#,
            p.angle, sy, xml_escape(cell.ch)).unwrap();
    }
    out.push_str("</g>\n");
}

pub(super) fn stamp(
    img: &mut RgbaImage,
    cell: &Cell,
    p: Placement,
    origin: (u32, u32),
    size: (u32, u32),
    mask: &[f32],
    (mw, mh): (u32, u32),
) {
    use image::Pixel;
    let (cx, cy) = center(p, origin, size);
    let (sin, cos) = (p.angle as f32).to_radians().sin_cos();
    let (sx, sy) = scale(cell.ch, p.span);
    let w = size.0 as f32 * sx;
    let h = size.1 as f32 * sy;
    let rx = (w * cos.abs() + h * sin.abs()) * 0.5;
    let ry = (h * cos.abs() + w * sin.abs()) * 0.5;
    let [r, g, b] = cell.color;
    // Inverse map pixel centers within the clipped, rotated glyph bounds.
    for y in (cy - ry) as u32..img.height().min((cy + ry).ceil() as u32) {
        let dy = y as f32 + 0.5 - cy;
        for x in (cx - rx) as u32..img.width().min((cx + rx).ceil() as u32) {
            let dx = x as f32 + 0.5 - cx;
            let u = (cos * dx + sin * dy) / w + 0.5;
            let v = (cos * dy - sin * dx) / h + 0.5;
            if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                continue;
            }
            let mx = (u * mw as f32 - 0.5).max(0.0);
            let my = (v * mh as f32 - 0.5).max(0.0);
            let x0 = mx as u32;
            let x1 = (x0 + 1).min(mw - 1);
            let y0 = my as u32;
            let y1 = (y0 + 1).min(mh - 1);
            let row = |j| {
                let a = mask[(j * mw + x0) as usize];
                a + (mx - x0 as f32) * (mask[(j * mw + x1) as usize] - a)
            };
            let a = row(y0);
            let coverage = a + (my - y0 as f32) * (row(y1) - a);
            if coverage > 0.0 {
                img.get_pixel_mut(x, y).blend(&image::Rgba([
                    r,
                    g,
                    b,
                    (coverage * 255.0).round() as u8,
                ]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{encode_at, pixmap_to_rgba, svg_options, ExportKind, ExportSize, Mark};
    use resvg::{tiny_skia, usvg};

    fn export(kind: ExportKind, light_paper: bool, transparent: bool) -> RgbaImage {
        let blank = Cell {
            ch: ' ',
            color: [210, 80, 40],
            placement: Some(Placement {
                span: 1,
                angle: 0,
                dx: 0,
                dy: 0,
                light_paper,
            }),
        };
        let mut grid = [blank; 18];
        grid[1] = Cell {
            ch: '█',
            placement: Some(Placement {
                span: 2,
                angle: 90,
                dx: 50,
                dy: 25,
                light_paper,
            }),
            ..blank
        };
        let bytes = encode_at(
            kind,
            6,
            3,
            &grid,
            Mark::Chars,
            ExportSize::Exact(160, 120),
            transparent,
        )
        .unwrap();
        if kind == ExportKind::Svg {
            let tree = usvg::Tree::from_data(&bytes, &svg_options()).unwrap();
            let size = tree.size().to_int_size();
            let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height()).unwrap();
            resvg::render(&tree, tiny_skia::Transform::default(), &mut pixmap.as_mut());
            pixmap_to_rgba(pixmap).unwrap()
        } else {
            image::load_from_memory(&bytes).unwrap().into_rgba8()
        }
    }

    #[test]
    fn rotated_double_span_uses_base_cell_offsets() {
        for kind in [ExportKind::Png, ExportKind::Webp, ExportKind::Svg] {
            let img = export(kind, true, true);
            assert_eq!(img.dimensions(), (160, 120));
            // A 40 by 80 block rotated around (70, 50) after 20 pixels of padding.
            for (x, y) in [(36, 50), (100, 50), (70, 64)] {
                assert_eq!(
                    img.get_pixel(x, y).0,
                    [210, 80, 40, 255],
                    "{kind:?} at {x},{y}"
                );
            }
            for (x, y) in [(0, 0), (25, 50), (70, 25), (70, 75)] {
                assert_eq!(img.get_pixel(x, y)[3], 0, "{kind:?} at {x},{y}");
            }
        }
    }

    #[test]
    fn blank_cells_and_padding_share_the_paper() {
        for (light, rgb) in [(true, [246u8, 241, 229]), (false, [16, 17, 18])] {
            for kind in [
                ExportKind::Png,
                ExportKind::Jpeg,
                ExportKind::Webp,
                ExportKind::Svg,
            ] {
                let img = export(kind, light, kind == ExportKind::Jpeg);
                for x in [5, 80] {
                    let px = img.get_pixel(x, 100);
                    assert_eq!(px[3], 255);
                    for c in 0..3 {
                        assert!(
                            px[c].abs_diff(rgb[c]) <= if kind == ExportKind::Jpeg { 3 } else { 0 },
                            "{kind:?} {px:?}"
                        );
                    }
                }
            }
        }
    }
}
