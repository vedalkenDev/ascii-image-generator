//! Exports must look like the theater. These tests paint the real preview
//! (the texture or glyph mesh `paint_preview` hands egui), rasterize it in
//! software at the export's own pixel size, and compare it with the decoded
//! PNG cell by cell.

use super::*;

/// What the GPU would draw for one preview frame, at `ppp` 1, on a device
/// whose largest texture side is `max_texture_side`.
fn preview_pixels(cols: u32, rows: u32, grid: &[Cell], mark: Mark, w: u32, h: u32, max_texture_side: usize) -> RgbaImage {
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(w as f32, h as f32));
    let mut mesh = None;
    let mut texture = None;
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w as f32 + 32.0, h as f32 + 32.0))),
        max_texture_side: Some(max_texture_side),
        ..Default::default()
    };
    let frame = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| match mark {
            Mark::Cells => texture = Some(preview_texture(ui.ctx(), cols, rows, grid, [w as usize, h as usize])),
            Mark::Chars => mesh = Some(glyph_mesh(ui, rect, cols, rows, grid)),
        });
    });
    let image_of = |id: egui::TextureId| {
        let (_, delta) = frame.textures_delta.set.iter().find(|(key, _)| *key == id).unwrap();
        assert!(delta.pos.is_none(), "expected a whole texture upload");
        let egui::ImageData::Color(image) = &delta.image;
        image.clone()
    };
    let mut out = RgbaImage::from_pixel(w, h, image::Rgba([GROUND.r(), GROUND.g(), GROUND.b(), 255]));
    match mark {
        Mark::Cells => {
            let tex = texture.unwrap();
            let image = image_of(tex.id());
            let [tw, th] = image.size;
            let linear = grid.first().is_some_and(|c| c.ink.is_some()) || [tw, th] != [w as usize, h as usize];
            for y in 0..h {
                for x in 0..w {
                    let u = (x as f32 + 0.5) / w as f32 * tw as f32;
                    let v = (y as f32 + 0.5) / h as f32 * th as f32;
                    let px = if linear {
                        bilinear(&image, u, v)
                    } else {
                        let c = image.pixels[(v as usize).min(th - 1) * tw + (u as usize).min(tw - 1)];
                        [c.r() as f32, c.g() as f32, c.b() as f32]
                    };
                    out.put_pixel(x, y, image::Rgba([px[0] as u8, px[1] as u8, px[2] as u8, 255]));
                }
            }
        }
        Mark::Chars => {
            let mesh = mesh.unwrap();
            let atlas = image_of(mesh.texture_id);
            for tri in mesh.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|k| mesh.vertices[tri[k] as usize]);
                fill_triangle(&mut out, &atlas, a, b, c);
            }
        }
    }
    out
}

fn bilinear(image: &egui::ColorImage, u: f32, v: f32) -> [f32; 3] {
    let [w, h] = image.size;
    let (fx, fy) = ((u - 0.5).max(0.0), (v - 0.5).max(0.0));
    let (x0, y0) = ((fx as usize).min(w - 1), (fy as usize).min(h - 1));
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let at = |x: usize, y: usize| {
        let c = image.pixels[y * w + x];
        [c.r() as f32, c.g() as f32, c.b() as f32]
    };
    let (p00, p10, p01, p11) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
    std::array::from_fn(|i| {
        let top = p00[i] + (p10[i] - p00[i]) * tx;
        let bottom = p01[i] + (p11[i] - p01[i]) * tx;
        top + (bottom - top) * ty
    })
}

/// Textured triangle over the ground: the atlas is premultiplied white, so
/// its alpha is the glyph coverage (egui's text shader does the same blend).
fn fill_triangle(
    out: &mut RgbaImage,
    atlas: &egui::ColorImage,
    a: egui::epaint::Vertex,
    b: egui::epaint::Vertex,
    c: egui::epaint::Vertex,
) {
    let [aw, ah] = atlas.size;
    let area = (b.pos - a.pos).x * (c.pos - a.pos).y - (b.pos - a.pos).y * (c.pos - a.pos).x;
    if area.abs() < 1e-6 {
        return;
    }
    let x0 = a.pos.x.min(b.pos.x).min(c.pos.x).floor().max(0.0) as u32;
    let y0 = a.pos.y.min(b.pos.y).min(c.pos.y).floor().max(0.0) as u32;
    let x1 = (a.pos.x.max(b.pos.x).max(c.pos.x).ceil() as u32).min(out.width());
    let y1 = (a.pos.y.max(b.pos.y).max(c.pos.y).ceil() as u32).min(out.height());
    for y in y0..y1 {
        for x in x0..x1 {
            let p = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
            let w0 = ((b.pos - p).x * (c.pos - p).y - (b.pos - p).y * (c.pos - p).x) / area;
            let w1 = ((c.pos - p).x * (a.pos - p).y - (c.pos - p).y * (a.pos - p).x) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            let u = a.uv.x * w0 + b.uv.x * w1 + c.uv.x * w2;
            let v = a.uv.y * w0 + b.uv.y * w1 + c.uv.y * w2;
            let tx = ((u * aw as f32) as usize).min(aw - 1);
            let ty = ((v * ah as f32) as usize).min(ah - 1);
            let cover = atlas.pixels[ty * aw + tx].a() as f32 / 255.0;
            let dst = out.get_pixel_mut(x, y);
            let src = a.color;
            for (i, s) in [src.r(), src.g(), src.b()].into_iter().enumerate() {
                dst.0[i] = (s as f32 * cover + dst.0[i] as f32 * (1.0 - cover)).round() as u8;
            }
        }
    }
}

/// Mean colour of each `split` patch of every cell, so antialiasing details
/// do not matter but a glyph drawn at the wrong height, size or row does.
fn cell_means(img: &RgbaImage, cols: u32, rows: u32, split: (u32, u32)) -> Vec<[f32; 3]> {
    let (cols, rows) = (cols * split.0, rows * split.1);
    let (w, h) = img.dimensions();
    let mut out = Vec::with_capacity((cols * rows) as usize);
    for cy in 0..rows {
        for cx in 0..cols {
            let (x0, x1) = (cx * w / cols, (cx + 1) * w / cols);
            let (y0, y1) = (cy * h / rows, (cy + 1) * h / rows);
            let mut sum = [0.0f32; 3];
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = img.get_pixel(x, y).0;
                    for i in 0..3 {
                        sum[i] += p[i] as f32;
                    }
                }
            }
            let n = ((x1 - x0) * (y1 - y0)).max(1) as f32;
            out.push(sum.map(|s| s / n));
        }
    }
    out
}

/// (mean, worst) per-cell colour distance between preview and export.
fn compare(cols: u32, rows: u32, grid: &[Cell], mark: Mark, tag: &str) -> (f32, f32, u32) {
    compare_on(cols, rows, grid, mark, tag, 8192, (2, 4))
}

fn compare_on(
    cols: u32,
    rows: u32,
    grid: &[Cell],
    mark: Mark,
    tag: &str,
    max_texture_side: usize,
    split: (u32, u32),
) -> (f32, f32, u32) {
    let png = io::to_png(cols, rows, grid, mark).unwrap();
    let export = image::load_from_memory(&png).unwrap().to_rgba8();
    let preview = preview_pixels(cols, rows, grid, mark, export.width(), export.height(), max_texture_side);
    if let Ok(dir) = std::env::var("FIDELITY_OUT") {
        let dir = std::path::Path::new(&dir);
        std::fs::create_dir_all(dir).unwrap();
        preview.save(dir.join(format!("{tag}-preview.png"))).unwrap();
        export.save(dir.join(format!("{tag}-export.png"))).unwrap();
        std::fs::write(dir.join(format!("{tag}.svg")), io::to_svg(cols, rows, grid, mark)).unwrap();
    }
    let (a, b) = (cell_means(&preview, cols, rows, split), cell_means(&export, cols, rows, split));
    let dists: Vec<f32> = a
        .iter()
        .zip(&b)
        .map(|(p, e)| (0..3).map(|i| (p[i] - e[i]).abs()).sum::<f32>() / 3.0)
        .collect();
    let mean = dists.iter().sum::<f32>() / dists.len() as f32;
    let worst = dists.iter().cloned().fold(0.0, f32::max);
    println!("{tag}: export {}x{} cell diff mean {mean:.2} worst {worst:.2}", export.width(), export.height());
    (mean, worst, export.width().max(export.height()))
}

/// Light and dark stripes a few rows tall: any glyph that bleeds into the
/// next row shows up as a wrong cell mean.
fn banded(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        let band = (y / 6) % 2 == 0;
        let ramp = (80 + x * 175 / w.max(1)) as u8;
        if band {
            image::Rgba([ramp, ramp, 255 - ramp / 2, 255])
        } else {
            image::Rgba([0, 0, 0, 255])
        }
    })
}

#[test]
fn chars_export_matches_the_glyph_preview() {
    let mut s = Settings::default();
    Look::Blocks.apply(&mut s);
    s.mark = Mark::Chars;
    s.color_kind = ColorKind::Source;
    s.cols = 120;
    let (c, r, grid) = ascii::convert(&banded(480, 360), &s);
    let (mean, worst, side) = compare(c, r, &grid, Mark::Chars, "chars-120");
    assert!(mean < 2.5 && worst < 15.0, "Chars export drifts from the preview: mean {mean:.2} worst {worst:.2}");
    assert!(side >= 3200, "Chars export only {side}px on its long side");
}

#[test]
fn lead_cells_export_matches_the_preview_at_400_columns() {
    let source = banded(800, 600);
    let s = Settings { cols: 400, ..crate::style::Style::lead() };
    let (c, r, grid) = ascii::convert(&source, &s);
    assert_eq!(c, 400);
    let (mean, worst, side) = compare(c, r, &grid, Mark::Cells, "lead-400");
    assert!(mean < 1.0 && worst < 4.0, "Cells export drifts from the preview: mean {mean:.2} worst {worst:.2}");
    assert!(side >= 3200, "400-column export only {side}px on its long side");
}

#[test]
fn stipple_export_matches_the_preview() {
    let mut s = Settings::default();
    Look::Stipple.apply(&mut s);
    s.cols = 160;
    let (c, r, grid) = ascii::convert(&banded(640, 480), &s);
    assert!(s.mark == Mark::Cells);
    let (mean, worst, _) = compare(c, r, &grid, Mark::Cells, "stipple-160");
    // The preview draws each dot on a 3x3 texel grid; the export draws it at
    // full resolution, so a cell's ink share differs by a few percent.
    assert!(mean < 8.0 && worst < 30.0, "Stipple export drifts from the preview: mean {mean:.2} worst {worst:.2}");
}

#[test]
fn ink_on_paper_export_matches_the_preview() {
    let mut s = crate::ascii::Settings::default();
    crate::ascii::Look::InkPaper.apply(&mut s);
    s.cols = 200;
    let (c, r, grid) = ascii::convert(&banded(800, 600), &s);
    // The preview draws its own dots at screen size, so only their edges
    // differ from the export's: whole cells must carry the same ink.
    let (mean, worst, side) = compare_on(c, r, &grid, s.mark, "ink-200", 8192, (1, 1));
    assert!(mean < 1.0 && worst < 6.0, "Ink export drifts from the preview: mean {mean:.2} worst {worst:.2}");
    assert!(side >= 3200, "Ink export only {side}px on its long side");
    // egui's default and WebGL's guaranteed minimum: the preview draws the
    // same dots from a smaller texture, so only dot edges soften. Whole
    // cells must still carry the export's ink; a dot moved or scaled by a
    // cell would miss by ~100.
    let (mean, worst, _) = compare_on(c, r, &grid, s.mark, "ink-200-2048", 2048, (1, 1));
    assert!(mean < 2.0 && worst < 16.0, "Ink preview on a 2048 GPU drifts from the export: mean {mean:.2} worst {worst:.2}");
}

/// Mean tone of each `block` x `block` cell patch, from 0 (ground) to 1
/// (`ink`), measured on the red channel over whole pixels.
fn patch_tones(img: &RgbaImage, cols: u32, rows: u32, block: u32, ink: u8) -> Vec<f32> {
    let (w, h) = img.dimensions();
    let mut out = Vec::new();
    for by in 0..rows / block {
        for bx in 0..cols / block {
            let (x0, x1) = (bx * block * w / cols, (bx + 1) * block * w / cols);
            let (y0, y1) = (by * block * h / rows, (by + 1) * block * h / rows);
            let mut sum = 0.0;
            for y in y0..y1 {
                for x in x0..x1 {
                    sum += img.get_pixel(x, y).0[0] as f32;
                }
            }
            let mean = sum / ((x1 - x0) * (y1 - y0)) as f32;
            out.push((mean - GROUND.r() as f32) / (ink as f32 - GROUND.r() as f32));
        }
    }
    out
}

/// An even field of marks has to read as an even tone at any preview size.
/// A one-texel-per-mark texture stretched with nearest filtering drops or
/// doubles whole texel rows and columns in slow bands, so a field of stipple
/// dots turned into a plaid of solid, striped and dotted tiles.
#[test]
fn even_cell_fields_preview_without_beat_patterns() {
    let cream = [0xf4, 0xf3, 0xe8];
    for (cols, rows) in [(400u32, 300u32), (700, 525)] {
        let dots = vec![Cell { ink: None, ch: ascii::STIPPLE_DOT, color: cream }; (cols * rows) as usize];
        let checker: Vec<Cell> = (0..cols * rows)
            .map(|i| Cell { ink: None, ch: if (i % cols + i / cols) % 2 == 0 { '█' } else { ' ' }, color: cream })
            .collect();
        let solid = vec![Cell { ink: None, ch: '█', color: cream }; (cols * rows) as usize];
        // Phone, laptop and 2x widths, shrinking and enlarging the grid.
        for w in [333u32, 517, 790, 1013, 1580, 2390] {
            let h = w * rows / cols;
            for (name, grid, tone) in [("dots", &dots, 4.0 / 9.0), ("checker", &checker, 0.5)] {
                let img = preview_pixels(cols, rows, grid, Mark::Cells, w, h, 8192);
                let tones = patch_tones(&img, cols, rows, 10, cream[0]);
                let (lo, hi) = tones.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &t| (lo.min(t), hi.max(t)));
                let mean = tones.iter().sum::<f32>() / tones.len() as f32;
                assert!(
                    hi - lo < 0.06 && (mean - tone).abs() < 0.03,
                    "{name} at {cols} cols, {w}x{h}: 10-cell patches range {lo:.3}..{hi:.3}, mean {mean:.3}, want an even {tone:.3}"
                );
            }
            // Abutting cells of one colour leave no seam of ground between them.
            let img = preview_pixels(cols, rows, &solid, Mark::Cells, w, h, 8192);
            let seams = img.pixels().filter(|p| p.0[..3] != cream).count();
            assert_eq!(seams, 0, "solid cells at {cols} cols, {w}x{h} show {seams} off-colour pixels");
        }
    }
}


/// Glyphs in Chars mode tile the preview: an even field of one glyph reads as
/// an even tone at any size. Cells snapped to device pixels but drawn at their
/// fractional size left a sliver of ground wherever the rounding opened a gap,
/// a dark line across solid areas every dozen or so rows and columns.
#[test]
fn solid_glyph_fields_preview_without_seams() {
    let cream = [0xf4, 0xf3, 0xe8];
    let (cols, rows) = (400u32, 150u32);
    let grid = vec![Cell { ink: None, ch: '█', color: cream }; (cols * rows) as usize];
    for w in [517u32, 790, 1013, 1580] {
        let h = (w as f32 * rows as f32 / (cols as f32 * ascii::CHAR_ASPECT)).round() as u32;
        let img = preview_pixels(cols, rows, &grid, Mark::Chars, w, h, 8192);
        let tones = patch_tones(&img, cols, rows, 5, cream[0]);
        let (lo, hi) = tones.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &t| (lo.min(t), hi.max(t)));
        assert!(hi - lo < 0.04, "█ at {w}x{h}: 5-cell patches range {lo:.3}..{hi:.3}, want an even tone");
    }
}

/// Stipple dots finer than two device pixels cannot be drawn as dots. Area
/// coverage alone leaves the dot grid's frequency aliased into slow bands,
/// so a field of them has to fade to its even tone, as the downscaled export does.
#[test]
fn unresolvable_dots_preview_as_an_even_tone() {
    let cream = [0xf4, 0xf3, 0xe8];
    let (cols, rows) = (700u32, 525u32);
    let dots = vec![Cell { ink: None, ch: ascii::STIPPLE_DOT, color: cream }; (cols * rows) as usize];
    let tone = |v: f32| (v - GROUND.r() as f32) / (cream[0] as f32 - GROUND.r() as f32);
    for w in [517u32, 660, 790, 1013, 1300, 1400] {
        let h = w * rows / cols;
        let img = preview_pixels(cols, rows, &dots, Mark::Cells, w, h, 8192);
        let column = (0..w).map(|x| (0..h).map(|y| img.get_pixel(x, y).0[0] as f32).sum::<f32>() / h as f32);
        let row = (0..h).map(|y| (0..w).map(|x| img.get_pixel(x, y).0[0] as f32).sum::<f32>() / w as f32);
        for (axis, means) in [("column", column.collect::<Vec<_>>()), ("row", row.collect())] {
            let bands: Vec<f32> = means.windows(4).map(|m| tone(m.iter().sum::<f32>() / 4.0)).collect();
            let (lo, hi) = bands.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &t| (lo.min(t), hi.max(t)));
            assert!(hi - lo < 0.03, "dots at {w}x{h}: 4px {axis} bands range {lo:.3}..{hi:.3}");
        }
    }
}

