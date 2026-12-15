use std::io::Cursor;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use resvg::{tiny_skia, usvg};

use crate::ascii::{inked_px, Cell, Mark};

const DEFAULT_PAPER: [u8; 3] = [5, 5, 8];

pub fn paper(grid: &[Cell]) -> [u8; 3] {
    grid.first().and_then(|c| c.paper).unwrap_or(DEFAULT_PAPER)
}

/// Longest side kept in memory and on the GPU. Bigger stills are downscaled.
pub const MAX_SIDE: u32 = 2048;
/// Raster/SVG long side. Same grid as the theater; cell size grows so 32-col
/// stills are not 8px stamps and 400-col stills are not hairline gaps.
/// The theater fills a retina window at 1800-2800 device px, so the export
/// is at least as sharp: 400-col Chars get 8x16 px glyphs, not 4x8.
#[cfg(test)]
const EXPORT_SIDE: u32 = 3200;
/// Refuse an in-process full decode above this (RGBA would exceed ~64 MiB).
const MAX_DECODE_PIXELS: u64 = 16 * 1024 * 1024;

pub fn downscale_max_side(img: RgbaImage, max_side: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let side = w.max(h);
    if side <= max_side {
        return img;
    }
    let nw = ((w as u64 * max_side as u64) / side as u64).max(1) as u32;
    let nh = ((h as u64 * max_side as u64) / side as u64).max(1) as u32;
    image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_path(path: &Path) -> Result<RgbaImage, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read file: {e}"))?;
    load_bytes(&bytes)
}

pub fn load_bytes(bytes: &[u8]) -> Result<RgbaImage, String> {
    if looks_like_svg(bytes) {
        return rasterize_svg(bytes);
    }
    let format = image::guess_format(bytes).ok();
    let (w, h) = peek_size(bytes).unwrap_or((0, 0));
    let pixels = (w as u64).saturating_mul(h as u64);
    let oversized = w.max(h) > MAX_SIDE || pixels > MAX_DECODE_PIXELS;

    if oversized {
        if format == Some(ImageFormat::Jpeg) {
            if let Ok(img) = load_jpeg_scaled(bytes) {
                return Ok(downscale_max_side(img, MAX_SIDE));
            }
        }
        if pixels > MAX_DECODE_PIXELS {
            return Err(format!(
                "Image is {w}×{h}, too large to decode. The generator caps the long side at {MAX_SIDE}px."
            ));
        }
    }

    let img = decode_rgba(bytes)?;
    Ok(downscale_max_side(img, MAX_SIDE))
}

fn looks_like_svg(bytes: &[u8]) -> bool {
    let n = bytes.len().min(256);
    let s = String::from_utf8_lossy(&bytes[..n]).to_ascii_lowercase();
    s.contains("<svg")
}

const SVG_OPEN_HINT: &str =
    "Could not rasterize this SVG. Export it as a PNG or JPEG and open that instead.";

fn rasterize_svg(bytes: &[u8]) -> Result<RgbaImage, String> {
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default())
        .map_err(|_| SVG_OPEN_HINT.to_string())?;
    let size = tree.size().to_int_size();
    let w = size.width();
    let h = size.height();
    if w == 0 || h == 0 {
        return Err(SVG_OPEN_HINT.into());
    }
    let side = w.max(h);
    let scale = if side > MAX_SIDE {
        MAX_SIDE as f32 / side as f32
    } else {
        1.0
    };
    let out_w = ((w as f32) * scale).round().max(1.0) as u32;
    let out_h = ((h as f32) * scale).round().max(1.0) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(out_w, out_h).ok_or(SVG_OPEN_HINT)?;
    pixmap.fill(tiny_skia::Color::WHITE);
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap_to_rgba(pixmap)
}

fn pixmap_to_rgba(pixmap: tiny_skia::Pixmap) -> Result<RgbaImage, String> {
    let w = pixmap.width();
    let h = pixmap.height();
    let mut data = pixmap.take();
    for px in data.chunks_exact_mut(4) {
        let a = px[3];
        if a > 0 && a < 255 {
            let ia = 255.0 / f32::from(a);
            px[0] = (f32::from(px[0]) * ia).round().min(255.0) as u8;
            px[1] = (f32::from(px[1]) * ia).round().min(255.0) as u8;
            px[2] = (f32::from(px[2]) * ia).round().min(255.0) as u8;
        }
    }
    RgbaImage::from_raw(w, h, data).ok_or_else(|| SVG_OPEN_HINT.into())
}

fn peek_size(bytes: &[u8]) -> Result<(u32, u32), String> {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .into_dimensions()
        .map_err(|e| e.to_string())
}

fn decode_rgba(bytes: &[u8]) -> Result<RgbaImage, String> {
    image::load_from_memory(bytes)
        .map(|img| img.to_rgba8())
        .map_err(|error| match error {
            image::ImageError::Unsupported(_) =>
                "Unrecognized image format. Try a PNG, JPEG or WebP file.".to_owned(),
            image::ImageError::Decoding(_) =>
                "This image may be incomplete. Try downloading it again.".to_owned(),
            other => format!("Could not load image: {other}"),
        })
}

fn load_jpeg_scaled(bytes: &[u8]) -> Result<RgbaImage, String> {
    let mut decoder = jpeg_decoder::Decoder::new(Cursor::new(bytes));
    decoder.read_info().map_err(|e| e.to_string())?;
    let info = decoder.info().ok_or_else(|| "JPEG has no header".to_string())?;
    let side = info.width.max(info.height).max(1);
    if u32::from(side) > MAX_SIDE {
        let req_w = ((u32::from(info.width) * MAX_SIDE) / u32::from(side)).max(1) as u16;
        let req_h = ((u32::from(info.height) * MAX_SIDE) / u32::from(side)).max(1) as u16;
        decoder.scale(req_w, req_h).map_err(|e| e.to_string())?;
    }
    let pixels = decoder.decode().map_err(|e| e.to_string())?;
    let info = decoder.info().ok_or_else(|| "JPEG has no header".to_string())?;
    let mut img = jpeg_to_rgba(pixels, info.width, info.height, info.pixel_format)?;
    apply_jpeg_orientation(bytes, &mut img);
    Ok(img)
}

fn jpeg_to_rgba(
    pixels: Vec<u8>,
    w: u16,
    h: u16,
    fmt: jpeg_decoder::PixelFormat,
) -> Result<RgbaImage, String> {
    let (w, h) = (u32::from(w), u32::from(h));
    let rgba = match fmt {
        jpeg_decoder::PixelFormat::L8 => pixels
            .into_iter()
            .flat_map(|v| [v, v, v, 255])
            .collect::<Vec<_>>(),
        jpeg_decoder::PixelFormat::L16 => pixels
            .chunks_exact(2)
            .flat_map(|c| {
                let v = c[0];
                [v, v, v, 255]
            })
            .collect::<Vec<_>>(),
        jpeg_decoder::PixelFormat::RGB24 => {
            let mut out = Vec::with_capacity(pixels.len() / 3 * 4);
            for c in pixels.chunks_exact(3) {
                out.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
            out
        }
        jpeg_decoder::PixelFormat::CMYK32 => {
            return Err("CMYK JPEG".into());
        }
    };
    RgbaImage::from_raw(w, h, rgba).ok_or_else(|| "JPEG pixel buffer mismatch".into())
}

fn apply_jpeg_orientation(bytes: &[u8], img: &mut RgbaImage) {
    let Ok(mut dec) = image::codecs::jpeg::JpegDecoder::new(Cursor::new(bytes)) else {
        return;
    };
    let Ok(orientation) = dec.orientation() else {
        return;
    };
    let mut dynimg = DynamicImage::ImageRgba8(std::mem::take(img));
    dynimg.apply_orientation(orientation);
    *img = dynimg.to_rgba8();
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ExportKind {
    Txt,
    Png,
    Jpeg,
    Webp,
    Svg,
    #[allow(dead_code)]
    Html,
    Ansi,
}

impl ExportKind {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Txt => "txt",
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Svg => "svg",
            Self::Html => "html",
            Self::Ansi => "ans",
        }
    }

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn label(self) -> &'static str {
        match self {
            Self::Txt => "Txt",
            Self::Png => "Png",
            Self::Jpeg => "Jpeg",
            Self::Webp => "Webp",
            Self::Svg => "Svg",
            Self::Html => "Html",
            Self::Ansi => "Ansi",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Txt | Self::Ansi => "text/plain;charset=utf-8",
            Self::Svg => "image/svg+xml;charset=utf-8",
            Self::Html => "text/html;charset=utf-8",
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
        }
    }
}

pub fn to_txt(cols: u32, rows: u32, grid: &[Cell]) -> String {
    let mut out = String::with_capacity((cols as usize + 1) * rows as usize);
    for y in 0..rows {
        let row = (y * cols) as usize;
        for x in 0..cols {
            out.push(grid[row + x as usize].ch);
        }
        out.push('\n');
    }
    out
}

/// The exact pixel size a raster export of this grid is written at.
#[cfg(test)]
pub fn output_px(cols: u32, rows: u32, mark: Mark) -> (u32, u32) {
    let (cw, ch) = cell_px(cols, rows, mark);
    (cols.max(1) * cw, rows.max(1) * ch)
}

/// Whole-cell dimensions near the requested long side, without cropping marks.
pub fn output_px_at(cols: u32, rows: u32, mark: Mark, side: u32) -> (u32, u32) {
    let (cw, ch) = cell_px_at(cols, rows, mark, side);
    (cols.max(1).saturating_mul(cw), rows.max(1).saturating_mul(ch))
}

fn cell_px_at(cols: u32, rows: u32, mark: Mark, side: u32) -> (u32, u32) {
    let aspect = match mark {
        Mark::Cells => 1.0,
        Mark::Chars => crate::ascii::CHAR_ASPECT as f64,
    };
    let span = (cols.max(1) as f64).max(rows.max(1) as f64 / aspect);
    let cw = (side.max(1) as f64 / span).ceil().max(1.0) as u32;
    (cw, (cw as f64 / aspect).round().max(1.0) as u32)
}

#[cfg(test)]
pub fn cell_px(cols: u32, rows: u32, mark: Mark) -> (u32, u32) {
    let cols = cols.max(1);
    let _rows = rows.max(1);
    match mark {
        Mark::Cells => {
            let cw = EXPORT_SIDE.div_ceil(cols).max(1);
            (cw, cw)
        }
        Mark::Chars => {
            let cw = EXPORT_SIDE.div_ceil(cols).max(1);
            (cw, (cw as f32 / crate::ascii::CHAR_ASPECT).round().max(1.0) as u32)
        }
    }
}

#[cfg(test)]
pub fn to_svg(cols: u32, rows: u32, grid: &[Cell], mark: Mark) -> String {
    svg_at(cols, rows, grid, mark, cell_px(cols, rows, mark))
}

#[cfg(test)]
fn svg_at(cols: u32, rows: u32, grid: &[Cell], mark: Mark, (cw, ch): (u32, u32)) -> String {
    let canvas = (cols * cw, rows * ch);
    svg_with_background(cols, rows, grid, mark, &Layout { cell: (cw, ch), canvas, artwork: canvas }, false)
}

fn svg_with_background(cols: u32, rows: u32, grid: &[Cell], mark: Mark, layout: &Layout, transparent: bool) -> String {
    let (w, h) = layout.canvas;
    let (cw, ch) = layout.cell;
    let (sw, sh) = (cols * cw, rows * ch);
    let mut out = svg_open_at(w, h, transparent, paper(grid));
    if (w, h) != (sw, sh) {
        let scale = (w as f64 / sw as f64).min(h as f64 / sh as f64);
        let x = (w as f64 - sw as f64 * scale) / 2.0;
        let y = (h as f64 - sh as f64 * scale) / 2.0;
        out.push_str(&format!("<g transform=\"translate({x} {y}) scale({scale})\">\n"));
    }
    match mark {
        Mark::Cells => svg_rects(cols, rows, grid, cw, ch, &mut out),
        Mark::Chars => svg_text_rows(cols, rows, grid, cw, ch, &mut out),
    }
    if (w, h) != (sw, sh) {
        out.push_str("</g>\n");
    }
    out.push_str("</svg>\n");
    out
}

fn fill_attr(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

#[cfg(test)]
fn svg_open(w: u32, h: u32) -> String {
    svg_open_at(w, h, false, [5, 5, 8])
}

fn svg_open_at(w: u32, h: u32, transparent: bool, paper: [u8; 3]) -> String {
    let fill = fill_attr(paper);
    if transparent {
        return format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n");
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n\
         <rect width=\"{w}\" height=\"{h}\" fill=\"{fill}\"/>\n"
    )
}

fn svg_rects(cols: u32, rows: u32, grid: &[Cell], cw: u32, ch: u32, out: &mut String) {
    for y in 0..rows {
        let row = (y * cols) as usize;
        let mut x = 0u32;
        while x < cols {
            let cell = grid[row + x as usize];
            if cell.ch == ' ' {
                x += 1;
                continue;
            }
            let color = cell.color;
            let (iw, ih) = inked_px(cell.ch, cw, ch);
            // Only whole-cell marks merge; a dot keeps its own gutter.
            let mut n = 1u32;
            while iw == cw && x + n < cols {
                let next = grid[row + (x + n) as usize];
                if next.ch == ' ' || next.color != color || inked_px(next.ch, cw, ch).0 != cw {
                    break;
                }
                n += 1;
            }
            let px = x * cw;
            let py = y * ch;
            let rw = (n - 1) * cw + iw;
            let fill = fill_attr(cell.color);
            out.push_str(&format!(
                "<rect x=\"{px}\" y=\"{py}\" width=\"{rw}\" height=\"{ih}\" fill=\"{fill}\"/>\n"
            ));
            x += n;
        }
    }
}

/// Noto Sans Mono ascender and descender, in em (hhea, also OS/2 typo).
/// egui sizes a font so ascent + descent is one row and puts the baseline
/// at the ascent; the preview then stretches that box over the cell. The
/// export lays glyphs out the same way so "█" fills its cell edge to edge
/// and no glyph spills into the next row.
const MONO_ASCENT: f32 = 1.069;
const MONO_DESCENT: f32 = 0.293;

fn glyph_metrics(cw: u32, ch: u32) -> (f32, f32, f32) {
    let fs = ch as f32 / (MONO_ASCENT + MONO_DESCENT);
    let stretch = cw as f32 / (fs * crate::ascii::MONO_ADVANCE);
    (fs, stretch, MONO_ASCENT * fs)
}

/// `<g>` that sizes and stretches glyphs to fill `cw` x `ch` cells, and the
/// horizontal stretch its tspan x positions must divide out.
fn glyph_group(cw: u32, ch: u32, grid: &[Cell]) -> (String, f32, f32) {
    // The fixed uppercase ramp can use the space normally reserved for descenders.
    let (fs, stretch, baseline) = if grid.first().is_some_and(|c| c.compact) {
        let height = ch as f32 * 1.15;
        (height, cw as f32 / (height * crate::ascii::MONO_ADVANCE), ch as f32 * 0.90)
    } else {
        glyph_metrics(cw, ch)
    };
    let open = format!(
        "<g font-family=\"Noto Sans Mono, ui-monospace, monospace\" font-size=\"{fs:.3}\" transform=\"scale({stretch:.5} 1)\">\n"
    );
    (open, stretch, baseline)
}

fn svg_text_rows(cols: u32, rows: u32, grid: &[Cell], cw: u32, ch: u32, out: &mut String) {
    let (group, stretch, baseline) = glyph_group(cw, ch, grid);
    out.push_str(&group);
    for y in 0..rows {
        let row = (y * cols) as usize;
        let py = y as f32 * ch as f32 + baseline;
        let mut line = format!("<text y=\"{py:.2}\" xml:space=\"preserve\">");
        let mut wrote = false;
        for x in 0..cols {
            let cell = grid[row + x as usize];
            if cell.ch == ' ' {
                continue;
            }
            let px = (x * cw) as f32 / stretch;
            let fill = fill_attr(cell.color);
            line.push_str(&format!(
                "<tspan x=\"{px:.3}\" fill=\"{fill}\">{}</tspan>",
                xml_escape(cell.ch)
            ));
            wrote = true;
        }
        if wrote {
            line.push_str("</text>\n");
            out.push_str(&line);
        }
    }
    out.push_str("</g>\n");
}

pub fn to_html(cols: u32, rows: u32, grid: &[Cell]) -> String {
    let mut out = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>Cosmic Archive ASCII</title>\n\
         <style>body{{background:{};margin:0;padding:1rem}}pre{{font:16px/1 monospace;letter-spacing:0}}</style></head><body><pre>",
        fill_attr(paper(grid))
    );
    for y in 0..rows {
        let row = (y * cols) as usize;
        for x in 0..cols {
            let cell = grid[row + x as usize];
            let ch = html_escape(cell.ch);
            out.push_str(&format!(
                "<span style=\"color:#{:02x}{:02x}{:02x}\">{ch}</span>",
                cell.color[0], cell.color[1], cell.color[2]
            ));
        }
        out.push('\n');
    }
    out.push_str("</pre></body></html>\n");
    out
}

pub fn to_ansi(cols: u32, rows: u32, grid: &[Cell]) -> String {
    let mut out = String::new();
    for y in 0..rows {
        let row = (y * cols) as usize;
        if let Some([r,g,b]) = grid.first().and_then(|c| c.paper) {
            out.push_str(&format!("\x1b[48;2;{r};{g};{b}m"));
        }
        let mut last = [255u8, 255, 255];
        let mut first = true;
        for x in 0..cols {
            let cell = grid[row + x as usize];
            if first || cell.color != last {
                out.push_str(&format!(
                    "\x1b[38;2;{};{};{}m",
                    cell.color[0], cell.color[1], cell.color[2]
                ));
                last = cell.color;
                first = false;
            }
            out.push(cell.ch);
        }
        out.push_str("\x1b[0m\n");
    }
    out
}

#[cfg(test)]
pub fn mosaic_rgba(cols: u32, rows: u32, grid: &[Cell], mark: Mark) -> RgbaImage {
    match mark {
        Mark::Chars => stamp_glyphs(cols, rows, grid)
            .unwrap_or_else(|_| mosaic_cells(cols, rows, grid, mark)),
        Mark::Cells => mosaic_cells(cols, rows, grid, mark),
    }
}

/// Flat Cells drawn at exactly `w` x `h` pixels, each pixel blending every
/// mark it overlaps by the area it covers. Stretching a texel-per-cell
/// texture instead drops or doubles whole texel rows wherever the size is
/// not a whole number of pixels per cell, and those slow bands beat against
/// dots and dither as a plaid.
pub fn cells_rgba_at(cols: u32, rows: u32, grid: &[Cell], w: u32, h: u32) -> RgbaImage {
    area_preview(cols, rows, grid, w, h, None)
}

// The compact monochrome screen has identical red and green channels and
// opaque pixels. Filter one scanline at a time instead of allocating a full
// floating-point RGBA image, keeping the same triangle kernel and rounding.
fn resize_ink(art: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    fn taps(input: u32, output: u32) -> Vec<(usize, Vec<f32>)> {
        let ratio = input as f32 / output as f32;
        let radius = ratio.max(1.);
        (0..output).map(|i| {
            let centre = (i as f32 + 0.5) * ratio;
            let start = (centre - radius).floor() as u32;
            let end = ((centre + radius).ceil() as u32).min(input);
            let mut weights: Vec<_> = (start..end).map(|j| {
                (1. - ((j as f32 - (centre - 0.5)) / radius).abs()).max(0.)
            }).collect();
            let sum: f32 = weights.iter().sum();
            for weight in &mut weights { *weight /= sum; }
            (start as usize, weights)
        }).collect()
    }
    let xs = taps(art.width(), w);
    let ys = taps(art.height(), h);
    let width = art.width() as usize;
    let mut row = vec![[0f32; 2]; width];
    let mut out = RgbaImage::new(w, h);
    for (line, (start, weights)) in out.as_mut().chunks_exact_mut(w as usize * 4).zip(ys) {
        row.fill([0.; 2]);
        for (y, weight) in weights.into_iter().enumerate() {
            if weight == 0. { continue; }
            let offset = (start + y) * width * 4;
            let pixels = &art.as_raw()[offset..offset + width * 4];
            for (v, p) in row.iter_mut().zip(pixels.chunks_exact(4)) {
                v[0] += p[0] as f32 * weight;
                v[1] += p[2] as f32 * weight;
            }
        }
        for (p, (x, weights)) in line.chunks_exact_mut(4).zip(&xs) {
            let mut rg = 0.;
            let mut blue = 0.;
            for (v, weight) in row[*x..].iter().zip(weights) {
                rg += v[0] * weight;
                blue += v[1] * weight;
            }
            let rg = rg.round() as u8;
            p.copy_from_slice(&[rg, rg, blue.round() as u8, 255]);
        }
    }
    out
}

/// A subpixel character cannot carry a legible outline. Measure each glyph
/// once using the export font, then filter its average ink over the viewport.
pub fn small_chars(cols: u32, rows: u32, grid: &[Cell], w: u32, h: u32) -> RgbaImage {
    if grid.first().is_some_and(|c| c.compact) && w > cols && h > rows {
        let size = cell_px_at(cols, rows, Mark::Chars, w.max(h).clamp(1024, 2560));
        if let Ok(art) = compact_preview(cols, rows, grid, size) {
            let [r, g, _] = paper(grid);
            if r == g && grid.iter().all(|c| c.color[0] == c.color[1]) {
                return resize_ink(&art, w, h);
            }
            return image::imageops::resize(&art, w, h, image::imageops::FilterType::Triangle);
        }
    }
    static COVER: std::sync::OnceLock<[f32; 133]> = std::sync::OnceLock::new();
    let cover = COVER.get_or_init(|| {
        let glyphs = (0..128).map(|i| if i < 32 || i == 127 { ' ' } else { i as u8 as char })
            .chain(['░','▒','▓','█',crate::ascii::STIPPLE_DOT])
            .map(|ch| Cell { compact: false, paper: None, ch, color: [255;3] }).collect::<Vec<_>>();
        let mut areas = [0.0; 133];
        if let Ok(atlas) = stamp_glyphs_at(133, 1, &glyphs, (8,16), true) {
            for (x, _, pixel) in atlas.enumerate_pixels() {
                areas[x as usize / 8] += pixel[3] as f32 / (128.0 * 255.0);
            }
        }
        areas
    });
    area_preview(cols, rows, grid, w, h, Some(cover))
}

fn area_preview(cols: u32, rows: u32, grid: &[Cell], w: u32, h: u32, glyphs: Option<&[f32; 133]>) -> RgbaImage {
    let (cols, rows, w, h) = (cols.max(1), rows.max(1), w.max(1), h.max(1));
    let (xs, ys) = (coverage(cols, w), coverage(rows, h));
    // A subpixel glyph contributes light in proportion to its covered area.
    // Averaging encoded sRGB values makes thin letters almost disappear.
    // Keep pixel-art and dot filtering unchanged.
    use eframe::egui::ecolor::{gamma_u8_from_linear_f32, linear_f32_from_gamma_u8};
    static LINEAR: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    static SRGB: std::sync::OnceLock<[u8; 4097]> = std::sync::OnceLock::new();
    let linear = LINEAR.get_or_init(|| std::array::from_fn(|i| linear_f32_from_gamma_u8(i as u8)));
    let srgb = SRGB.get_or_init(|| std::array::from_fn(|i| gamma_u8_from_linear_f32(i as f32 / 4096.0)));
    let decode = |v: u8| if glyphs.is_some() { linear[v as usize] } else { v as f32 };
    let ground = paper(grid).map(decode);
    let mut img = RgbaImage::new(w, h);
    let stride = w as usize * 4;
    // Coverage is separable: blend each pixel row's cell rows per column, once
    // for full cells and once for dots, then blend those across each pixel.
    let (mut full, mut dots) = (vec![[0f32; 3]; cols as usize], vec![[0f32; 3]; cols as usize]);
    for y in 0..h as usize {
        if y > 0 && ys[y] == ys[y - 1] {
            img.as_mut().copy_within((y - 1) * stride..y * stride, y * stride);
            continue;
        }
        full.fill([0.0; 3]);
        dots.fill([0.0; 3]);
        for &(row, fy, dot_y) in &ys[y] {
            let cells = &grid[(row * cols) as usize..][..cols as usize];
            for (c, cell) in cells.iter().enumerate() {
                let (acc, a) = match cell.ch {
                    ' ' => continue,
                    ch if glyphs.is_some() => {
                        let index = match ch { '░' => 128, '▒' => 129, '▓' => 130, '█' => 131,
                            crate::ascii::STIPPLE_DOT => 132, _ => (ch as usize).min(127) };
                        (&mut full[c], fy * glyphs.unwrap()[index])
                    }
                    crate::ascii::STIPPLE_DOT => (&mut dots[c], dot_y),
                    _ => (&mut full[c], fy),
                };
                for k in 0..3 {
                    acc[k] += (decode(cell.color[k]) - ground[k]) * a;
                }
            }
        }
        let line = &mut img.as_mut()[y * stride..][..stride];
        for (px, xs) in line.chunks_exact_mut(4).zip(&xs) {
            let mut acc = ground;
            for &(col, fx, dot_x) in xs {
                let (f, d) = (full[col as usize], dots[col as usize]);
                for k in 0..3 {
                    acc[k] += f[k] * fx + d[k] * dot_x;
                }
            }
            let [r, g, b] = acc.map(|v| if glyphs.is_some() {
                srgb[(v.clamp(0.0, 1.0) * 4096.0).round() as usize]
            } else { v.round() as u8 });
            px.copy_from_slice(&[r, g, b, 255]);
        }
    }
    img
}

/// For each of `px` pixels along an axis of `cells` cells: the cells it
/// overlaps, the share of the pixel each cell covers, and the share its
/// stipple dot covers (a dot spans `DOT_SPAN` of its cell from the leading
/// edge, as `inked_px` draws it).
fn coverage(cells: u32, px: u32) -> Vec<Vec<(u32, f32, f32)>> {
    let size = px as f64 / cells as f64;
    let overlap = |a: f64, b: f64, p: f64| (b.min(p + 1.0) - a.max(p)).max(0.0) as f32;
    // At two pixels a cell or less, the dot and its gutter cannot both show:
    // area coverage folds their pitch into slow bands. Draw the dot at its
    // mean share of the cell there, and blend back to the drawn dot by three
    // pixels a cell, as a mipmap would.
    let fade = (3.0 - size as f32).clamp(0.0, 1.0);
    let span = crate::ascii::DOT_SPAN;
    (0..px)
        .map(|p| {
            let p = p as f64;
            let first = ((p / size) as u32).min(cells - 1);
            let last = (((p + 1.0) / size).ceil() as u32).clamp(first + 1, cells);
            (first..last)
                .map(|c| {
                    let start = c as f64 * size;
                    let full = overlap(start, start + size, p);
                    let dot = overlap(start, start + size * span as f64, p);
                    (c, full, dot + (full * span - dot) * fade)
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn mosaic_cells(cols: u32, rows: u32, grid: &[Cell], mark: Mark) -> RgbaImage {
    mosaic_cells_at(cols, rows, grid, cell_px(cols, rows, mark), false)
}

fn mosaic_cells_at(cols: u32, rows: u32, grid: &[Cell], (cw, ch): (u32, u32), transparent: bool) -> RgbaImage {
    let [r, g, b] = paper(grid);
    let background = if transparent { [0; 4] } else { [r, g, b, 255] };
    let mut img = RgbaImage::from_pixel(cols * cw, rows * ch, image::Rgba(background));
    for y in 0..rows {
        for x in 0..cols {
            let cell = grid[(y * cols + x) as usize];
            if cell.ch == ' ' {
                continue;
            }
            let px = image::Rgba([cell.color[0], cell.color[1], cell.color[2], 255]);
            let (iw, ih) = inked_px(cell.ch, cw, ch);
            let x0 = x * cw;
            let y0 = y * ch;
            let stride = img.width() as usize * 4;
            let pixels = img.as_mut();
            for dy in 0..ih {
                let start = (y0 + dy) as usize * stride + x0 as usize * 4;
                let end = start + iw as usize * 4;
                for dest in pixels[start..end].chunks_exact_mut(4) {
                    dest.copy_from_slice(&px.0);
                }
            }
        }
    }
    img
}

#[cfg(test)]
pub fn to_png(cols: u32, rows: u32, grid: &[Cell], mark: Mark) -> Result<Vec<u8>, String> {
    encode_mosaic(cols, rows, grid, mark, ImageFormat::Png)
}

#[cfg(test)]
fn encode_mosaic(
    cols: u32,
    rows: u32,
    grid: &[Cell],
    mark: Mark,
    format: ImageFormat,
) -> Result<Vec<u8>, String> {
    let img = mosaic_rgba(cols, rows, grid, mark);
    encode_image(img, format, false)
}

pub(crate) fn encode_image(img: RgbaImage, format: ImageFormat, print: bool) -> Result<Vec<u8>, String> {
    let mut buf = Cursor::new(Vec::new());
    match format {
        ImageFormat::Jpeg => {
            let rgb = DynamicImage::ImageRgba8(img).to_rgb8();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 92);
            if print {
                enc.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(300));
            }
            enc.encode(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|e| e.to_string())?;
        }
        ImageFormat::Png if print => {
            let mut enc = png::Encoder::new(&mut buf, img.width(), img.height());
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_compression(png::Compression::Fast);
            let ppm = (300.0_f64 / 0.0254).round() as u32;
            enc.set_pixel_dims(Some(png::PixelDimensions { xppu: ppm, yppu: ppm, unit: png::Unit::Meter }));
            let mut writer = enc.write_header().map_err(|e| e.to_string())?;
            writer.write_image_data(img.as_raw()).map_err(|e| e.to_string())?;
            writer.finish().map_err(|e| e.to_string())?;
        }
        other => {
            DynamicImage::ImageRgba8(img)
                .write_to(&mut buf, other)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(buf.into_inner())
}

#[cfg(test)]
fn rasterize_svg_at(
    cols: u32,
    rows: u32,
    grid: &[Cell],
    mark: Mark,
    cell: (u32, u32),
) -> Result<RgbaImage, String> {
    let svg = svg_at(cols, rows, grid, mark, cell);
    let tree = usvg::Tree::from_data(svg.as_bytes(), &svg_options())
        .map_err(|e| format!("Could not render export: {e}"))?;
    let size = tree.size().to_int_size();
    let w = size.width();
    let h = size.height();
    if w == 0 || h == 0 {
        return Err("Could not render export.".into());
    }
    let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or("Could not render export.")?;
    pixmap.fill(tiny_skia::Color::from_rgba8(0x05, 0x05, 0x08, 255));
    resvg::render(&tree, tiny_skia::Transform::default(), &mut pixmap.as_mut());
    pixmap_to_rgba(pixmap)
}

fn svg_options() -> usvg::Options<'static> {
    let mut opt = usvg::Options::default();
    if let Some(bytes) = mono_font_bytes() {
        opt.fontdb_mut().load_font_data(bytes);
        opt.fontdb_mut().set_monospace_family("Noto Sans Mono");
        opt.fontdb_mut().set_sans_serif_family("Noto Sans Mono");
    }
    opt
}

/// Chars raster. Each glyph is drawn once at cell size, with the same box
/// as the SVG, and stamped into every cell that uses it. Coverage goes
/// through egui's dark-theme text curve (2c - c^2) so shade glyphs carry
/// the weight they have in the preview instead of looking dimmer.
#[cfg(test)]
fn stamp_glyphs(cols: u32, rows: u32, grid: &[Cell]) -> Result<RgbaImage, String> {
    stamp_glyphs_at(cols, rows, grid, cell_px(cols, rows, Mark::Chars), false)
}

type GlyphMasks = Vec<(char, Vec<u8>)>;

fn compact_preview(cols: u32, rows: u32, grid: &[Cell], size: (u32, u32)) -> Result<RgbaImage, String> {
    thread_local! {
        static MASKS: std::cell::RefCell<((u32, u32), GlyphMasks)> = const {
            std::cell::RefCell::new(((0, 0), Vec::new()))
        };
    }
    MASKS.with_borrow_mut(|(cached_size, masks)| {
        if *cached_size != size {
            masks.clear();
            *cached_size = size;
        }
        let gray = (paper(grid) == DEFAULT_PAPER).then(gray_stamps);
        let result = stamp_with_masks(cols, rows, grid, size, false, masks, gray);
        // Keep at most 1 MiB of coverage between frames, even for very large cells.
        if masks.len() > 128 || masks.len() as u64 * size.0 as u64 * size.1 as u64 > 1024 * 1024 {
            *masks = Vec::new();
        }
        result
    })
}

fn stamp_glyphs_at(cols: u32, rows: u32, grid: &[Cell], size: (u32, u32), transparent: bool) -> Result<RgbaImage, String> {
    stamp_with_masks(cols, rows, grid, size, transparent, &mut Vec::new(), None)
}

fn glyph_alpha(coverage: u8) -> f32 {
    let c = coverage as f32 / 255.0;
    2.0 * c - c * c
}

fn gray_stamps() -> &'static [[u8; 4]] {
    static TABLE: std::sync::OnceLock<Vec<[u8; 4]>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        (0..65536).map(|i| {
            let a = glyph_alpha(i as u8);
            let [r, g, b] = DEFAULT_PAPER.map(|bg| {
                ((i >> 8) as f32 * a + bg as f32 * (1.0 - a)).round() as u8
            });
            [r, g, b, 255]
        }).collect()
    })
}

fn stamp_with_masks(
    cols: u32, rows: u32, grid: &[Cell], (cw, ch): (u32, u32), transparent: bool,
    stamps: &mut GlyphMasks, gray: Option<&[[u8; 4]]>,
) -> Result<RgbaImage, String> {
    let mut font = None;
    let ground = paper(grid);
    let mut img = RgbaImage::from_pixel(cols * cw, rows * ch, image::Rgba(if transparent { [0; 4] } else { [ground[0], ground[1], ground[2], 255] }));
    for (i, cell) in grid.iter().enumerate() {
        if cell.ch == ' ' {
            continue;
        }
        let k = match stamps.iter().position(|(c, _)| *c == cell.ch) {
            Some(k) => k,
            None => {
                let (opt, (group, _, baseline)) = font.get_or_insert_with(|| {
                    (svg_options(), glyph_group(cw, ch, grid))
                });
                let svg = format!(
                    "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{cw}\" height=\"{ch}\" viewBox=\"0 0 {cw} {ch}\">\n{group}<text x=\"0\" y=\"{baseline:.3}\" fill=\"#ffffff\" xml:space=\"preserve\">{}</text>\n</g>\n</svg>\n",
                    xml_escape(cell.ch)
                );
                let tree = usvg::Tree::from_data(svg.as_bytes(), opt)
                    .map_err(|e| format!("Could not render export: {e}"))?;
                let mut pixmap = tiny_skia::Pixmap::new(cw, ch).ok_or("Could not render export.")?;
                resvg::render(&tree, tiny_skia::Transform::default(), &mut pixmap.as_mut());
                let alpha = pixmap.pixels().iter().map(|p| p.alpha()).collect();
                stamps.push((cell.ch, alpha));
                stamps.len() - 1
            }
        };
        let alpha = &stamps[k].1;
        let [r, g, b] = cell.color;
        let shades = gray.filter(|_| r == g && g == b).map(|table| {
            let start = r as usize * 256;
            &table[start..start + 256]
        });
        let (x0, y0) = ((i as u32 % cols) * cw, (i as u32 / cols) * ch);
        for dy in 0..ch {
            for dx in 0..cw {
                let coverage = alpha[(dy * cw + dx) as usize];
                if coverage == 0 {
                    continue;
                }
                let px = img.get_pixel_mut(x0 + dx, y0 + dy);
                if let Some(table) = shades {
                    px.0 = table[coverage as usize];
                    continue;
                }
                let a = glyph_alpha(coverage);
                if transparent {
                    px.0 = [cell.color[0], cell.color[1], cell.color[2], (a * 255.0).round() as u8];
                } else {
                    for c in 0..3 {
                        px.0[c] = (cell.color[c] as f32 * a + ground[c] as f32 * (1.0 - a)).round() as u8;
                    }
                }
            }
        }
    }
    Ok(img)
}

pub fn mono_font_bytes() -> Option<Vec<u8>> {
    Some(include_bytes!("../assets/NotoSansMono-Regular.ttf").to_vec())
}

#[cfg(test)]
pub fn encode(
    kind: ExportKind,
    cols: u32,
    rows: u32,
    grid: &[Cell],
    mark: Mark,
) -> Result<Vec<u8>, String> {
    match kind {
        ExportKind::Txt => Ok(to_txt(cols, rows, grid).into_bytes()),
        ExportKind::Svg => Ok(to_svg(cols, rows, grid, mark).into_bytes()),
        ExportKind::Html => Ok(to_html(cols, rows, grid).into_bytes()),
        ExportKind::Ansi => Ok(to_ansi(cols, rows, grid).into_bytes()),
        ExportKind::Png => encode_mosaic(cols, rows, grid, mark, ImageFormat::Png),
        ExportKind::Jpeg => encode_mosaic(cols, rows, grid, mark, ImageFormat::Jpeg),
        ExportKind::Webp => encode_mosaic(cols, rows, grid, mark, ImageFormat::WebP),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportSize {
    LongEdge(u32),
    Exact(u32, u32),
    Print(u32, u32),
}

impl From<u32> for ExportSize {
    fn from(side: u32) -> Self {
        Self::LongEdge(side)
    }
}

struct Layout {
    canvas: (u32, u32),
    cell: (u32, u32),
    artwork: (u32, u32),
}

impl ExportSize {
    pub fn dimensions(self, cols: u32, rows: u32, mark: Mark) -> Result<(u32, u32), String> {
        Ok(self.layout(cols, rows, mark)?.canvas)
    }

    pub fn validate(self) -> Result<(), String> {
        match self {
            Self::LongEdge(0) | Self::Exact(0, _) | Self::Exact(_, 0) | Self::Print(0, _) | Self::Print(_, 0) =>
                Err("Enter whole numbers from 1 to 16383 px for both dimensions.".into()),
            Self::Exact(w, h) | Self::Print(w, h) if w.max(h) > 16_383 =>
                Err("Width and height cannot exceed 16383 px.".into()),
            // Resampling needs space for both the source and the finished canvas.
            Self::Exact(w, h) | Self::Print(w, h) if w * h > 12_000_000 =>
                Err("Use 12 megapixels or less for an exact canvas.".into()),
            _ => Ok(()),
        }
    }

    fn layout(self, cols: u32, rows: u32, mark: Mark) -> Result<Layout, String> {
        let bounded = |(w, h): (u32, u32)| {
            w.max(h) <= 16_383 && u64::from(w) * u64::from(h) <= 32 * 1024 * 1024
        };
        if cols == 0 || rows == 0 {
            return Err("Load an image first.".into());
        }
        self.validate()?;
        let (canvas, artwork, side) = match self {
            Self::LongEdge(side) => {
                let px = output_px_at(cols, rows, mark, side);
                (px, px, side)
            }
            Self::Exact(w, h) | Self::Print(w, h) => {
                let aspect = cols as f64 * mark.aspect() as f64 / rows as f64;
                let aw = w.min((h as f64 * aspect).round() as u32).max(1);
                let ah = h.min((w as f64 / aspect).round() as u32).max(1);
                ((w, h), (aw, ah), aw.max(ah))
            }
        };
        if !bounded(output_px_at(cols, rows, mark, side)) {
            return Err("Export is too large. Choose a smaller size or grid (maximum 32 megapixels and 16383px per side).".into());
        }
        Ok(Layout { canvas, artwork, cell: cell_px_at(cols, rows, mark, side) })
    }
}

fn fit_canvas(mut img: RgbaImage, layout: &Layout, transparent: bool, [r, g, b]: [u8; 3]) -> RgbaImage {
    let (w, h) = layout.canvas;
    let (aw, ah) = layout.artwork;
    if img.dimensions() != (aw, ah) {
        // Filter premultiplied colours so clear pixels cannot darken the edges.
        if transparent {
            for px in img.pixels_mut() {
                let alpha = px[3] as u16;
                for c in &mut px.0[..3] {
                    *c = ((*c as u16 * alpha + 127) / 255) as u8;
                }
            }
        }
        img = image::imageops::resize(&img, aw, ah, image::imageops::FilterType::Triangle);
        if transparent {
            for px in img.pixels_mut() {
                let alpha = px[3].max(1) as u16;
                for c in &mut px.0[..3] {
                    *c = ((*c as u16 * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
    }
    if (aw, ah) == (w, h) {
        return img;
    }
    let background = if transparent { [0; 4] } else { [r, g, b, 255] };
    let mut canvas = RgbaImage::from_pixel(w, h, image::Rgba(background));
    image::imageops::replace(&mut canvas, &img, ((w - aw) / 2).into(), ((h - ah) / 2).into());
    canvas
}

pub fn encode_at(
    kind: ExportKind,
    cols: u32,
    rows: u32,
    grid: &[Cell],
    mark: Mark,
    size: impl Into<ExportSize>,
    transparent: bool,
) -> Result<Vec<u8>, String> {
    if cols == 0 || rows == 0 || u64::from(cols) * u64::from(rows) != grid.len() as u64 {
        return Err("Export grid dimensions do not match its cells.".into());
    }
    match kind {
        ExportKind::Txt => return Ok(to_txt(cols, rows, grid).into_bytes()),
        ExportKind::Html => return Ok(to_html(cols, rows, grid).into_bytes()),
        ExportKind::Ansi => return Ok(to_ansi(cols, rows, grid).into_bytes()),
        _ => {}
    }
    let size = size.into();
    let layout = size.layout(cols, rows, mark)?;
    let cell = layout.cell;
    if kind == ExportKind::Svg {
        return Ok(svg_with_background(cols, rows, grid, mark, &layout, transparent).into_bytes());
    }
    let transparent = transparent && kind != ExportKind::Jpeg;
    let img = match mark {
        Mark::Cells => mosaic_cells_at(cols, rows, grid, cell, transparent),
        _ => stamp_glyphs_at(cols, rows, grid, cell, transparent)?,
    };
    let format = match kind {
        ExportKind::Png => ImageFormat::Png,
        ExportKind::Jpeg => ImageFormat::Jpeg,
        ExportKind::Webp => ImageFormat::WebP,
        _ => unreachable!(),
    };
    encode_image(fit_canvas(img, &layout, transparent, paper(grid)), format, matches!(size, ExportSize::Print(..)))
}

fn xml_escape(ch: char) -> String {
    match ch {
        '<' => "&lt;".into(),
        '>' => "&gt;".into(),
        '&' => "&amp;".into(),
        '"' => "&quot;".into(),
        '\'' => "&apos;".into(),
        c => c.to_string(),
    }
}

fn html_escape(ch: char) -> String {
    match ch {
        '<' => "&lt;".into(),
        '>' => "&gt;".into(),
        '&' => "&amp;".into(),
        c => c.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn export_cell(ch: char) -> Cell {
        Cell { compact: false, paper: None, ch, color: [210, 80, 40] }
    }

    #[test]
    fn print_paper_matches_preview_and_exports_and_can_be_removed() {
        let mut grid = [export_cell(' '), export_cell('█')];
        for cell in &mut grid {
            cell.paper = Some([32, 45, 208]);
        }
        assert_eq!(cells_rgba_at(2, 1, &grid, 20, 10).get_pixel(0, 0).0, [32,45,208,255]);
        for transparent in [false, true] {
            let bytes = encode_at(ExportKind::Png, 2, 1, &grid, Mark::Cells, 32, transparent).unwrap();
            let image = image::load_from_memory(&bytes).unwrap().to_rgba8();
            let blank = if transparent { [0; 4] } else { [32,45,208,255] };
            assert_eq!(image.get_pixel(0, 0).0, blank);
            let svg = encode_at(ExportKind::Svg, 2, 1, &grid, Mark::Cells, 32, transparent).unwrap();
            assert_eq!(String::from_utf8(svg).unwrap().contains("#202dd0"), !transparent);
        }
        assert!(to_html(2, 1, &grid).contains("background:#202dd0"));
    }

    #[test]
    fn ink_filter_matches_triangle_at_fractional_scales() {
        let ink = RgbaImage::from_fn(151, 93, |x, y| {
            let v = ((x * 7) ^ (y * 13)) as u8;
            Rgba([v, v, v.saturating_add(3), 255])
        });
        for (w,h) in [(151,93), (101,61), (79,55), (31,13), (220,157), (1,1)] {
            let reference = image::imageops::resize(&ink, w, h, image::imageops::FilterType::Triangle);
            assert_eq!(resize_ink(&ink, w, h).as_raw(), reference.as_raw());
        }
    }

    #[test]
    fn compact_preview_matches_fresh_stamps_across_adjustments() {
        let mut grid = ['M', ' ', 'A', 'M'].map(|ch| Cell { compact: true, ..export_cell(ch) });
        for (size, tone, paper) in [
            ((9, 16), 37, None),
            ((9, 16), 231, None),
            ((9, 16), 128, Some([14, 92, 203])),
            ((10, 16), 255, None),
            ((10, 17), 0, None),
        ] {
            grid[0].paper = paper;
            grid[0].color = [tone; 3];
            grid[2].color = [255 - tone; 3];
            let expected = stamp_glyphs_at(2, 2, &grid, size, false).unwrap();
            assert_eq!(compact_preview(2, 2, &grid, size).unwrap(), expected);
        }
    }

    #[test]
    fn subpixel_punctuation_keeps_an_even_nonzero_tone() {
        let grid = vec![export_cell('#'); 500 * 150];
        let preview = small_chars(500, 150, &grid, 358, 215);
        let (lo, hi) = preview.pixels().map(|p| p[0]).fold((255,0), |(l,h),v| (l.min(v), h.max(v)));
        assert!(lo > 90 && hi - lo <= 1, "range {lo}..{hi}");
    }

    #[test]
    fn export_sizes_fit_whole_cells_in_both_orientations() {
        for side in [1600, 3200, 4800] {
            for (cols, rows) in [(80, 40), (40, 80)] {
                for mark in [Mark::Cells, Mark::Chars] {
                    let (w, h) = output_px_at(cols, rows, mark, side);
                    assert_eq!(w % cols, 0);
                    assert_eq!(h % rows, 0);
                    assert!(w.max(h) >= side);
                    assert!(w.max(h) <= side + rows.max(cols) * 2);
                }
            }
        }
        let grid = [export_cell('█'); 2];
        for side in [1600, 3200, 4800] {
            let svg = encode_at(ExportKind::Svg, 2, 1, &grid, Mark::Cells, side, false).unwrap();
            let svg = String::from_utf8(svg).unwrap();
            assert!(svg.contains(&format!("width=\"{side}\" height=\"{}\"", side / 2)));
        }
        assert_eq!(output_px_at(80, 40, Mark::Cells, 3200), output_px(80, 40, Mark::Cells));
        assert_eq!(output_px_at(80, 20, Mark::Chars, 3200), output_px(80, 20, Mark::Chars));
    }

    #[test]
    fn export_alpha_keeps_spaces_and_stipple_gutters_clear() {
        let grid = [export_cell(crate::ascii::STIPPLE_DOT), export_cell(' ')];
        for kind in [ExportKind::Png, ExportKind::Webp] {
            let bytes = encode_at(kind, 2, 1, &grid, Mark::Cells, 32, true).unwrap();
            let img = image::load_from_memory(&bytes).unwrap().to_rgba8();
            assert_eq!(img.dimensions(), (32, 16));
            assert_eq!(img.get_pixel(0, 0).0, [210, 80, 40, 255]);
            assert_eq!(img.get_pixel(15, 0)[3], 0);
            assert_eq!(img.get_pixel(31, 0)[3], 0);
        }
        let transparent = encode_at(ExportKind::Svg, 2, 1, &grid, Mark::Cells, 32, true).unwrap();
        let svg = String::from_utf8(transparent).unwrap();
        assert_eq!(svg.matches("<rect").count(), 1);
        assert!(!svg.contains("#050508"));
        let jpeg = encode_at(ExportKind::Jpeg, 2, 1, &grid, Mark::Cells, 32, true).unwrap();
        let opaque = encode_at(ExportKind::Jpeg, 2, 1, &grid, Mark::Cells, 32, false).unwrap();
        assert_eq!(jpeg, opaque);
    }

    #[test]
    fn transparent_glyphs_keep_coverage_and_foreground_color() {
        let grid = [export_cell('A'), export_cell(' ')];
        let bytes = encode_at(ExportKind::Png, 2, 1, &grid, Mark::Chars, 64, true).unwrap();
        let img = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert!(img.pixels().any(|p| p[3] == 0));
        assert!(img.pixels().any(|p| p[3] > 0 && p[3] < 255));
        assert!(img.pixels().filter(|p| p[3] > 0).all(|p| p.0[..3] == grid[0].color));
        let svg = encode_at(ExportKind::Svg, 2, 1, &grid, Mark::Chars, 64, true).unwrap();
        assert!(!String::from_utf8(svg).unwrap().contains("<rect"));
    }

    #[test]
    fn exact_canvas_centers_the_entire_grid_and_preserves_alpha() {
        let grid = [export_cell('█'), Cell { compact: false, paper: None, ch: '█', color: [10, 20, 30] }];
        for kind in [ExportKind::Png, ExportKind::Webp, ExportKind::Svg, ExportKind::Jpeg] {
            let bytes = encode_at(kind, 2, 1, &grid, Mark::Cells, ExportSize::Exact(62, 71), true).unwrap();
            let img = if kind == ExportKind::Svg {
                let tree = usvg::Tree::from_data(&bytes, &usvg::Options::default()).unwrap();
                let size = tree.size().to_int_size();
                let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height()).unwrap();
                resvg::render(&tree, tiny_skia::Transform::default(), &mut pixmap.as_mut());
                pixmap_to_rgba(pixmap).unwrap()
            } else {
                image::load_from_memory(&bytes).unwrap().into_rgba8()
            };
            assert_eq!(img.dimensions(), (62, 71));
            if kind == ExportKind::Jpeg {
                assert_eq!(img.get_pixel(0, 0)[3], 255);
                continue;
            }
            assert_eq!(img.get_pixel(0, 19)[3], 0);
            assert_eq!(img.get_pixel(0, 20).0, [210, 80, 40, 255]);
            assert_eq!(img.get_pixel(61, 50).0, [10, 20, 30, 255]);
            assert_eq!(img.get_pixel(61, 51)[3], 0);
        }
        let png = encode_at(ExportKind::Png, 2, 1, &grid, Mark::Cells, ExportSize::Exact(37, 12), false).unwrap();
        let img = image::load_from_memory(&png).unwrap().into_rgba8();
        assert_eq!(img.get_pixel(5, 0).0, [5, 5, 8, 255]);
        assert_eq!(img.get_pixel(6, 0).0, [210, 80, 40, 255]);
        assert_eq!(img.get_pixel(29, 11).0, [10, 20, 30, 255]);
        assert_eq!(img.get_pixel(30, 11).0, [5, 5, 8, 255]);
    }

    #[test]
    fn exact_canvas_resamples_characters_and_checks_limits_before_rendering() {
        let grid = [export_cell('A'); 3];
        for (w, h) in [(0, 1), (1, 0), (1, 16384), (u32::MAX, 1), (4000, 3001)] {
            assert!(encode_at(ExportKind::Png, 3, 1, &grid, Mark::Chars, ExportSize::Exact(w, h), true).is_err());
        }
        let png = encode_at(ExportKind::Png, 3, 1, &grid, Mark::Chars, ExportSize::Exact(101, 113), true).unwrap();
        let img = image::load_from_memory(&png).unwrap().into_rgba8();
        assert_eq!(img.dimensions(), (101, 113));
        assert!(img.rows().take(23).flatten().all(|p| p[3] == 0));
        assert!(img.pixels().any(|p| p[3] > 0));
    }

    #[test]
    fn print_jpeg_uses_300_dots_per_inch_on_both_axes() {
        let bytes = encode_at(ExportKind::Jpeg, 1, 1, &[export_cell('A')], Mark::Cells, ExportSize::Print(16, 24), false).unwrap();
        let jfif = bytes.windows(5).position(|tag| tag == b"JFIF\0").unwrap();
        assert_eq!(&bytes[jfif + 7..jfif + 12], &[1, 1, 44, 1, 44]);
    }

    #[test]
    fn export_rejects_unsafe_sizes_and_preserves_text() {
        let grid = [export_cell('A')];
        for (cols, rows, side) in [(1, 1, u32::MAX), (1, 1, 0), (0, 1, 3200), (2, 1, 3200), (1, 1, 10_000)] {
            assert!(encode_at(ExportKind::Png, cols, rows, &grid, Mark::Chars, side, true).is_err());
        }
        for kind in [ExportKind::Txt, ExportKind::Html, ExportKind::Ansi] {
            assert_eq!(encode_at(kind, 1, 1, &grid, Mark::Chars, 0, true).unwrap(), encode(kind, 1, 1, &grid, Mark::Chars).unwrap());
        }
        let legacy = encode(ExportKind::Png, 2, 1, &[export_cell('A'), export_cell(' ')], Mark::Chars).unwrap();
        let new = encode_at(ExportKind::Png, 2, 1, &[export_cell('A'), export_cell(' ')], Mark::Chars, 3200, false).unwrap();
        assert_eq!(legacy, new);
    }

    #[test]
    fn downscale_caps_long_side() {
        let img = RgbaImage::from_pixel(3000, 1000, Rgba([10, 20, 30, 255]));
        let out = downscale_max_side(img, 2048);
        assert_eq!(out.width(), 2048);
        assert_eq!(out.height(), 682);
    }

    #[test]
    fn load_jpeg_over_max_side() {
        let src = DynamicImage::ImageRgba8(RgbaImage::from_pixel(2400, 800, Rgba([200, 10, 10, 255])));
        let mut buf = Cursor::new(Vec::new());
        src.write_to(&mut buf, ImageFormat::Jpeg).unwrap();
        let img = load_bytes(&buf.into_inner()).expect("load jpeg");
        assert!(img.width() <= MAX_SIDE);
        assert!(img.height() <= MAX_SIDE);
        assert!(img.width() >= img.height());
        assert!(img.width() >= 1000);
    }

    fn sample_grid() -> (u32, u32, Vec<Cell>) {
        let img = RgbaImage::from_pixel(40, 20, image::Rgba([255, 255, 255, 255]));
        let mut s = crate::ascii::Settings::default();
        s.cols = 8;
        s.charset = crate::ascii::Charset::Blocks;
        crate::ascii::convert(&img, &s)
    }

    #[test]
    fn load_gif_roundtrip() {
        let src = DynamicImage::ImageRgba8(RgbaImage::from_pixel(16, 16, image::Rgba([0, 200, 80, 255])));
        let mut buf = Cursor::new(Vec::new());
        src.write_to(&mut buf, ImageFormat::Gif).unwrap();
        let img = load_bytes(&buf.into_inner()).expect("gif");
        assert_eq!(img.width(), 16);
        assert_eq!(img.height(), 16);
    }

    #[test]
    fn export_txt_has_rows() {
        let (cols, rows, grid) = sample_grid();
        let txt = to_txt(cols, rows, &grid);
        let lines: Vec<_> = txt.lines().collect();
        assert_eq!(lines.len(), rows as usize);
        assert_eq!(lines[0].chars().count(), cols as usize);
        assert!(lines.iter().all(|l| l.contains('█')));
    }

    #[test]
    fn export_svg_has_glyphs() {
        let (cols, rows, grid) = sample_grid();
        let cells = to_svg(cols, rows, &grid, Mark::Cells);
        assert!(cells.contains("<svg"));
        assert!(cells.contains("<rect"));
        assert!(cells.contains("fill="));
        assert!(!cells.contains("<text"));

        let mut s = crate::ascii::Settings::default();
        s.cols = 8;
        s.charset = crate::ascii::Charset::Blocks;
        s.mark = Mark::Chars;
        let img = RgbaImage::from_pixel(40, 20, image::Rgba([255, 255, 255, 255]));
        let (cols, rows, grid) = crate::ascii::convert(&img, &s);
        let chars = to_svg(cols, rows, &grid, Mark::Chars);
        assert!(chars.contains("█"));
        assert!(chars.contains("<tspan"));
        assert!(!chars.contains("<text x="));
    }

    #[test]
    fn svg_merges_same_fill_runs() {
        let cell = Cell {
            compact: false, paper: None,
            ch: '█',
            color: [0x59, 0x2a, 0xa4],
        };
        let grid = vec![cell; 8];
        let svg = to_svg(8, 1, &grid, Mark::Cells);
        let rects = svg.matches("<rect").count();
        assert_eq!(rects, 2, "ground + one merged run, got {svg}");
        let (cw, _) = cell_px(8, 1, Mark::Cells);
        assert!(
            svg.contains(&format!("width=\"{}\"", cw * 8)),
            "{svg}"
        );
        assert!(svg.contains("#592aa4"), "{svg}");
    }

    #[test]
    fn import_svg_rasterizes_without_magick() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
            <rect width="40" height="20" fill="#cc2020"/>
        </svg>"##;
        let img = load_bytes(svg).expect("rasterize svg");
        assert_eq!(img.width(), 40);
        assert_eq!(img.height(), 20);
        let p = img.get_pixel(8, 8);
        assert!(p[0] > 160 && p[1] < 80 && p[2] < 80, "expected red fill, got {p:?}");
    }

    #[test]
    fn import_svg_caps_long_side() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="4096" height="512">
            <rect width="4096" height="512" fill="#4277a2"/>
        </svg>"##;
        let img = load_bytes(svg).expect("rasterize wide svg");
        assert!(img.width() <= MAX_SIDE);
        assert!(img.height() <= MAX_SIDE);
        assert_eq!(img.width(), MAX_SIDE);
    }

    #[test]
    fn import_broken_svg_asks_for_png() {
        let err = load_bytes(b"<svg not-actually-svg").expect_err("bad svg");
        assert!(err.contains("PNG or JPEG"), "{err}");
    }

    #[test]
    fn export_html_and_png() {
        let (cols, rows, grid) = sample_grid();
        let html = to_html(cols, rows, &grid);
        assert!(html.contains("<pre>"));
        assert!(html.contains("█"));
        let png = to_png(cols, rows, &grid, Mark::Cells).expect("png");
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        let img = image::load_from_memory(&png).expect("decode png export");
        assert!(img.width() >= cols);
        assert!(img.height() >= rows);
        let mosaic = mosaic_rgba(cols, rows, &grid, Mark::Cells);
        assert_eq!(mosaic.width(), img.width());
        assert_eq!(mosaic.height(), img.height());
        let jpg = encode(ExportKind::Jpeg, cols, rows, &grid, Mark::Cells).expect("jpeg");
        assert_eq!(&jpg[..2], &[0xff, 0xd8]);
        let webp = encode(ExportKind::Webp, cols, rows, &grid, Mark::Cells).expect("webp");
        assert_eq!(&webp[..4], b"RIFF");
    }

    #[test]
    fn stipple_svg_and_png_draw_the_same_dots() {
        let img = RgbaImage::from_fn(60, 40, |x, y| {
            let v = ((x * 4 + y * 2) as u8).saturating_add(20);
            Rgba([v, v, v, 255])
        });
        let mut s = crate::ascii::Settings::default();
        crate::ascii::Look::Stipple.apply(&mut s);
        s.cols = 30;
        let (cols, rows, grid) = crate::ascii::convert(&img, &s);
        assert!(grid.iter().any(|c| c.ch == crate::ascii::STIPPLE_DOT));
        let png = mosaic_cells(cols, rows, &grid, Mark::Cells);
        let svg = rasterize_svg_at(cols, rows, &grid, Mark::Cells, cell_px(cols, rows, Mark::Cells)).unwrap();
        assert_eq!(png.dimensions(), svg.dimensions());
        assert!(png.as_raw() == svg.as_raw());
        let text = to_txt(cols, rows, &grid);
        assert_eq!(text.lines().count(), rows as usize);
        assert!(text.chars().all(|ch| matches!(ch, ' ' | '\n') || ch == crate::ascii::STIPPLE_DOT));
        assert_eq!(text.chars().filter(|&ch| ch == crate::ascii::STIPPLE_DOT).count(),
            grid.iter().filter(|cell| cell.ch == crate::ascii::STIPPLE_DOT).count());
        assert!(to_svg(cols, rows, &grid, Mark::Chars).contains(crate::ascii::STIPPLE_DOT));
        // Each dot leaves a gutter: the cell's last pixel column stays ground.
        let (cw, _) = cell_px(cols, rows, Mark::Cells);
        let first = grid.iter().position(|c| c.ch == crate::ascii::STIPPLE_DOT).unwrap() as u32;
        let (x0, y0) = (first % cols * cw, first / cols * cw);
        assert_ne!(png.get_pixel(x0, y0).0, [0x05, 0x05, 0x08, 255]);
        assert_eq!(png.get_pixel(x0 + cw - 1, y0).0, [0x05, 0x05, 0x08, 255]);
    }

    /// Run with STIPPLE_SOURCES and STIPPLE_PROOF_DIR to inspect real photos.
    #[test]
    #[ignore]
    fn write_stipple_proofs() {
        let sources = std::env::var("STIPPLE_SOURCES").expect("photo folder");
        let out = std::env::var("STIPPLE_PROOF_DIR").expect("output folder");
        let out = Path::new(&out);
        std::fs::create_dir_all(out).unwrap();
        for entry in std::fs::read_dir(sources).unwrap() {
            let path = entry.unwrap().path();
            if !path.extension().is_some_and(|ext| ext == "jpg") { continue; }
            let name = path.file_stem().unwrap().to_string_lossy();
            let img = crate::ascii::working_copy(load_path(&path).unwrap());
            for style in crate::style::Style::ALL {
                let s = style.settings(160);
                let (c, r, grid) = crate::ascii::convert(&img, &s);
                let slug = style.slug();
                mosaic_rgba(c, r, &grid, s.mark)
                    .save(out.join(format!("{name}-{slug}.png"))).unwrap();
            }
        }
    }

    #[test]
    fn write_pipeline_proofs_if_asked() {
        let Ok(root) = std::env::var("ASCII_EVIDENCE") else {
            return;
        };
        let root = Path::new(&root);
        let hatch = root.join("hatching");
        let export = root.join("export-match");
        let looks = root.join("looks");
        std::fs::create_dir_all(&hatch).unwrap();
        std::fs::create_dir_all(&export).unwrap();
        std::fs::create_dir_all(&looks).unwrap();

        let still = Path::new("/cursor/stores/bc-af75a5c8-0b95-4049-b2af-9d16f70c2afa/media/ascii-before-eagle.jpg");
        let img = if still.exists() {
            load_path(still).expect("eagle")
        } else {
            load_path(&Path::new(env!("CARGO_MANIFEST_DIR")).join("sample.png")).expect("sample")
        };

        let mut s = crate::ascii::Settings::default();
        s.cols = 320;
        crate::ascii::Look::Visor.apply(&mut s);
        s.mark = Mark::Cells;
        let (cols, rows, grid) = crate::ascii::convert(&img, &s);

        let export_cells = mosaic_cells(cols, rows, &grid, Mark::Cells);
        export_cells.save(export.join("fixed-png.png")).unwrap();
        preview_inset(&grid, cols, rows, 800, 0.4)
            .save(hatch.join("cells-320-before.png"))
            .unwrap();
        preview_abut(&grid, cols, rows, 800)
            .save(hatch.join("cells-320-after.png"))
            .unwrap();
        old_mosaic(&grid, cols, rows, Mark::Cells)
            .save(export.join("bad-8px.png"))
            .unwrap();
        std::fs::write(export.join("fixed.svg"), to_svg(cols, rows, &grid, Mark::Cells)).unwrap();
        export_cells
            .save(export.join("preview-cells-320.png"))
            .unwrap();
        let mut s80 = s;
        s80.cols = 80;
        s80.mark = Mark::Cells;
        let (c80, r80, g80) = crate::ascii::convert(&img, &s80);
        std::fs::write(
            export.join("bad-4bit-80col.svg"),
            old_svg_4bit(&g80, c80, r80, Mark::Cells),
        )
        .unwrap();
        mosaic_cells(c80, r80, &g80, Mark::Cells)
            .save(export.join("preview-cells-80.png"))
            .unwrap();

        s.mark = Mark::Chars;
        let (ccols, crows, cgrid) = crate::ascii::convert(&img, &s);
        chars_overlap_preview(&cgrid, ccols, crows, 800)
            .save(hatch.join("chars-320-before.png"))
            .unwrap();
        mosaic_rgba(ccols, crows, &cgrid, Mark::Chars)
            .save(hatch.join("chars-320-after.png"))
            .unwrap();
        mosaic_rgba(ccols, crows, &cgrid, Mark::Chars)
            .save(export.join("fixed-chars-png.png"))
            .unwrap();
        old_mosaic(&cgrid, ccols, crows, Mark::Chars)
            .save(export.join("bad-chars-rects.png"))
            .unwrap();

        s.cols = 80;
        s.mark = Mark::Cells;
        for look in crate::ascii::Look::ALL {
            look.apply(&mut s);
            s.mark = Mark::Cells;
            let (lc, lr, lg) = crate::ascii::convert(&img, &s);
            mosaic_cells(lc, lr, &lg, Mark::Cells)
                .save(looks.join(format!("{}.png", look.name().to_ascii_lowercase())))
                .unwrap();
        }
    }

    fn preview_canvas(cols: u32, rows: u32, side: u32) -> (u32, u32, f32, f32) {
        let aspect = cols as f32 / rows.max(1) as f32;
        let (w, h) = if aspect >= 1.0 {
            (side, (side as f32 / aspect).round().max(1.0) as u32)
        } else {
            ((side as f32 * aspect).round().max(1.0) as u32, side)
        };
        (w, h, w as f32 / cols as f32, h as f32 / rows as f32)
    }

    fn preview_inset(grid: &[Cell], cols: u32, rows: u32, side: u32, inset: f32) -> RgbaImage {
        let (w, h, cw, ch) = preview_canvas(cols, rows, side);
        let mut img = RgbaImage::from_pixel(w, h, image::Rgba([0x05, 0x05, 0x08, 255]));
        for y in 0..rows {
            for x in 0..cols {
                let cell = grid[(y * cols + x) as usize];
                if cell.ch == ' ' {
                    continue;
                }
                let px = image::Rgba([cell.color[0], cell.color[1], cell.color[2], 255]);
                let x0 = ((x as f32 * cw + inset).round() as i32).max(0) as u32;
                let y0 = ((y as f32 * ch + inset).round() as i32).max(0) as u32;
                let x1 = ((((x + 1) as f32 * cw) - inset).round() as u32).min(w);
                let y1 = ((((y + 1) as f32 * ch) - inset).round() as u32).min(h);
                for yy in y0..y1 {
                    for xx in x0..x1 {
                        img.put_pixel(xx, yy, px);
                    }
                }
            }
        }
        img
    }

    fn preview_abut(grid: &[Cell], cols: u32, rows: u32, side: u32) -> RgbaImage {
        preview_inset(grid, cols, rows, side, 0.0)
    }

    fn chars_overlap_preview(grid: &[Cell], cols: u32, rows: u32, side: u32) -> RgbaImage {
        let (w, h, cw, ch) = preview_canvas(cols, rows, side);
        let mut img = RgbaImage::from_pixel(w, h, image::Rgba([0x05, 0x05, 0x08, 255]));
        let glyph_w = (ch * crate::ascii::MONO_ADVANCE).max(1.0);
        for y in 0..rows {
            for x in 0..cols {
                let cell = grid[(y * cols + x) as usize];
                if cell.ch == ' ' {
                    continue;
                }
                let px = image::Rgba([cell.color[0], cell.color[1], cell.color[2], 255]);
                let x0 = x as f32 * cw;
                let y0 = y as f32 * ch;
                let x1 = (x0 + glyph_w).min(w as f32);
                let y1 = (y0 + ch).min(h as f32);
                for yy in y0 as u32..y1 as u32 {
                    for xx in x0 as u32..x1 as u32 {
                        if xx < w && yy < h {
                            img.put_pixel(xx, yy, px);
                        }
                    }
                }
            }
        }
        img
    }

    fn old_mosaic(grid: &[Cell], cols: u32, rows: u32, mark: Mark) -> RgbaImage {
        let (cw, ch) = match mark {
            Mark::Cells => (8u32, 8u32),
            Mark::Chars => (8u32, 16u32),
        };
        let mut img = RgbaImage::from_pixel(cols * cw, rows * ch, image::Rgba([0x05, 0x05, 0x08, 255]));
        for y in 0..rows {
            for x in 0..cols {
                let cell = grid[(y * cols + x) as usize];
                if cell.ch == ' ' {
                    continue;
                }
                let px = image::Rgba([cell.color[0], cell.color[1], cell.color[2], 255]);
                let x0 = x * cw;
                let y0 = y * ch;
                for dy in 0..ch {
                    for dx in 0..cw {
                        img.put_pixel(x0 + dx, y0 + dy, px);
                    }
                }
            }
        }
        img
    }

    fn old_svg_4bit(grid: &[Cell], cols: u32, rows: u32, mark: Mark) -> String {
        let (cw, ch) = match mark {
            Mark::Cells => (8u32, 8u32),
            Mark::Chars => (8u32, 16u32),
        };
        let snap = |c: [u8; 3]| [c[0] & 0xf0, c[1] & 0xf0, c[2] & 0xf0];
        let w = cols * cw;
        let h = rows * ch;
        let mut out = svg_open(w, h);
        for y in 0..rows {
            let row = (y * cols) as usize;
            if row >= grid.len() {
                break;
            }
            let mut x = 0u32;
            while x < cols {
                let idx = row + x as usize;
                if idx >= grid.len() {
                    break;
                }
                let cell = grid[idx];
                if cell.ch == ' ' {
                    x += 1;
                    continue;
                }
                let color = snap(cell.color);
                let mut n = 1u32;
                while x + n < cols {
                    let nidx = row + (x + n) as usize;
                    if nidx >= grid.len() {
                        break;
                    }
                    let next = grid[nidx];
                    if next.ch == ' ' || snap(next.color) != color {
                        break;
                    }
                    n += 1;
                }
                out.push_str(&format!(
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{ch}\" fill=\"#{:02x}{:02x}{:02x}\"/>\n",
                    x * cw,
                    y * ch,
                    n * cw,
                    color[0],
                    color[1],
                    color[2]
                ));
                x += n;
            }
        }
        out.push_str("</svg>\n");
        out
    }

    #[test]
    fn write_export_proofs_if_asked() {
        let Ok(dest) = std::env::var("ASCII_PROOF_DIR") else {
            return;
        };
        let dest = Path::new(&dest);
        std::fs::create_dir_all(dest).unwrap();
        let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("sample.png");
        let img = load_path(&sample).expect("sample.png");
        let mut s = crate::ascii::Settings::default();
        s.cols = 60;
        let (cols, rows, grid) = crate::ascii::convert(&img, &s);
        for kind in [
            ExportKind::Txt,
            ExportKind::Png,
            ExportKind::Jpeg,
            ExportKind::Webp,
            ExportKind::Svg,
            ExportKind::Html,
            ExportKind::Ansi,
        ] {
            let bytes = encode(kind, cols, rows, &grid, s.mark).expect(kind.label());
            let path = dest.join(format!("export-sample.{}", kind.ext()));
            std::fs::write(&path, bytes).unwrap();
            assert!(path.metadata().unwrap().len() > 0);
        }
    }

    #[test]
    #[ignore]
    fn caps_15mb_jpeg_if_present() {
        let p = Path::new(
            "/home/luqmaan/Projects/cosmic-archive/Documents/Projects/Brand/cosmic-archive/assets/TROUVELOT.jpg",
        );
        if !p.exists() {
            return;
        }
        let img = load_path(p).expect("15MB jpeg");
        assert!(img.width() <= MAX_SIDE);
        assert!(img.height() <= MAX_SIDE);
        assert_eq!(img.width(), 2048);
    }

    fn phone_still() -> RgbaImage {
        let mut img = RgbaImage::new(1080, 1920);
        for (x, y, p) in img.enumerate_pixels_mut() {
            let t = y as f32 / 1919.0;
            let s = x as f32 / 1079.0;
            p.0 = [
                (40.0 + 180.0 * t) as u8,
                (80.0 + 100.0 * s) as u8,
                (200.0 - 120.0 * t) as u8,
                255,
            ];
        }
        img
    }

    #[test]
    fn svg_phone_photo_at_density_200_is_figma_light() {
        let img = phone_still();
        let mut s = crate::ascii::Settings::default();
        s.cols = 200;
        crate::ascii::Look::Visor.apply(&mut s);
        s.mark = crate::ascii::Mark::Cells;
        s.color_kind = crate::ascii::ColorKind::Visor;
        let (cols, rows, grid) = crate::ascii::convert(&img, &s);
        let svg = to_svg(cols, rows, &grid, s.mark);
        let bytes = svg.len();
        let texts = svg.matches("<text").count();
        let rects = svg.matches("<rect").count();
        eprintln!(
            "SVG measure: {cols}×{rows} cells={} bytes={bytes} ({:.2} MB) texts={texts} rects={rects}",
            cols * rows,
            bytes as f64 / (1024.0 * 1024.0),
        );
        assert_eq!(cols, 200);
        assert!(!svg.contains("#50a0a0"), "4-bit snap leaked into SVG");
        assert_eq!(texts, 0);
        assert!(rects > 1);
    }

    #[test]
    fn high_cols_solid_cells_have_no_ground_gaps() {
        let img = RgbaImage::from_pixel(160, 160, image::Rgba([255, 255, 255, 255]));
        let mut s = crate::ascii::Settings::default();
        s.cols = 320;
        crate::ascii::Look::Blocks.apply(&mut s);
        s.color_kind = crate::ascii::ColorKind::Source;
        s.mark = Mark::Cells;
        let (cols, rows, grid) = crate::ascii::convert(&img, &s);
        assert_eq!(cols, 320);
        assert!(grid.iter().all(|c| c.ch != ' '));
        let mosaic = mosaic_rgba(cols, rows, &grid, Mark::Cells);
        let (cw, _) = cell_px(cols, rows, Mark::Cells);
        assert!(cw >= 1);
        assert_eq!(mosaic.width(), cols * cw);
        for p in mosaic.pixels() {
            assert_eq!(
                p.0,
                [255, 255, 255, 255],
                "ground or inset gap in high-col cells"
            );
        }
    }

    #[test]
    fn chars_export_paints_glyphs() {
        let img = RgbaImage::from_pixel(40, 20, image::Rgba([255, 255, 255, 255]));
        let mut s = crate::ascii::Settings::default();
        s.cols = 16;
        crate::ascii::Look::Blocks.apply(&mut s);
        s.color_kind = crate::ascii::ColorKind::Cream;
        s.mark = Mark::Chars;
        let (cols, rows, grid) = crate::ascii::convert(&img, &s);
        assert!(grid.iter().any(|c| c.ch != ' '));
        let mosaic = mosaic_rgba(cols, rows, &grid, Mark::Chars);
        let painted = mosaic.pixels().filter(|p| p.0 != [0x05, 0x05, 0x08, 255]).count();
        assert!(
            painted > 100,
            "CHARS raster should paint glyphs, got {painted} lit pixels"
        );
    }

    #[test]
    fn visor_texture_and_spectrum_export_the_rendered_cell_colours() {
        let image = RgbaImage::from_fn(32, 32, |x, y| {
            image::Rgba([(x * 7 + 30) as u8, (y * 6 + 40) as u8, 100, 255])
        });
        let mut settings = crate::ascii::Settings::default();
        settings.cols = 8;
        settings.visor_texture = 0.8;
        settings.spectrum_shift = 0.25;
        settings.spectrum_range = 0.7;
        settings.spectrum_mix = 0.4;
        let (cols, rows, grid) = crate::ascii::convert(&image, &settings);
        let svg = to_svg(cols, rows, &grid, Mark::Cells);
        let png = image::load_from_memory(&to_png(cols, rows, &grid, Mark::Cells).unwrap())
            .unwrap().to_rgba8();
        let (cw, ch) = cell_px(cols, rows, Mark::Cells);
        for y in 0..rows {
            for x in 0..cols {
                let cell = grid[(y * cols + x) as usize];
                let expected = if cell.ch == ' ' { [5, 5, 8] } else { cell.color };
                assert_eq!(png.get_pixel(x * cw + cw / 2, y * ch + ch / 2).0, [expected[0], expected[1], expected[2], 255]);
                if cell.ch != ' ' {
                    assert!(svg.contains(&format!("fill=\"#{:02x}{:02x}{:02x}\"", cell.color[0], cell.color[1], cell.color[2])));
                }
            }
        }
    }

    #[test]
    fn shaded_cells_export_the_same_grid_colour_in_svg_and_png() {
        let image = RgbaImage::from_pixel(20, 20, image::Rgba([100, 100, 100, 255]));
        let mut settings = crate::ascii::Settings::default();
        settings.cols = 8;
        settings.visor_texture = 0.0;
        settings.color_kind = crate::ascii::ColorKind::Source;
        settings.shade_cells = true;
        let (cols, rows, grid) = crate::ascii::convert(&image, &settings);
        let color = grid[0].color;
        let svg = to_svg(cols, rows, &grid, Mark::Cells);
        assert!(svg.contains(&format!("fill=\"#{:02x}{:02x}{:02x}\"", color[0], color[1], color[2])));
        let encoded = to_png(cols, rows, &grid, Mark::Cells).unwrap();
        let decoded = image::load_from_memory(&encoded).unwrap().to_rgba8();
        assert_eq!(decoded.get_pixel(0, 0).0, [color[0], color[1], color[2], 255]);
    }

    #[test]
    fn svg_keeps_exact_rgb_not_4bit() {
        let cell = Cell {
            compact: false, paper: None,
            ch: '█',
            color: [0x59, 0x2a, 0xa4],
        };
        let svg = to_svg(1, 1, &[cell], Mark::Cells);
        assert!(svg.contains("#592aa4"), "{svg}");
        assert!(!svg.contains("#5020a0"), "{svg}");
    }

    #[test]
    fn export_kind_mime_matches_extension() {
        assert_eq!(ExportKind::Txt.ext(), "txt");
        assert_eq!(ExportKind::Svg.ext(), "svg");
        assert_eq!(ExportKind::Ansi.ext(), "ans");
        assert_eq!(ExportKind::Png.ext(), "png");
        assert_eq!(ExportKind::Jpeg.ext(), "jpg");
        assert_eq!(ExportKind::Webp.ext(), "webp");
        assert!(ExportKind::Txt.mime().starts_with("text/plain"));
        assert!(ExportKind::Svg.mime().starts_with("image/svg+xml"));
        assert!(ExportKind::Ansi.mime().starts_with("text/plain"));
        assert_eq!(ExportKind::Png.mime(), "image/png");
        assert_eq!(ExportKind::Jpeg.mime(), "image/jpeg");
        assert_eq!(ExportKind::Webp.mime(), "image/webp");
    }

}
