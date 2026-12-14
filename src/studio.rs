//! The print workspace shares the editor's validated recipes and working pixels.
use super::*;
use std::cell::RefCell;
use wasm_bindgen::prelude::wasm_bindgen;

thread_local! {
    static ORIGINAL: RefCell<Option<Arc<RgbaImage>>> = const { RefCell::new(None) };
    static SOURCE: RefCell<Option<Arc<RgbaImage>>> = const { RefCell::new(None) };
    static CHANNEL: RefCell<Option<(Sender<Job>, egui::Context)>> = const { RefCell::new(None) };
}

pub fn install(tx: Sender<Job>, ctx: egui::Context) {
    CHANNEL.with(|c| *c.borrow_mut() = Some((tx, ctx)));
}

pub fn publish(original: Arc<RgbaImage>, img: Arc<RgbaImage>) {
    ORIGINAL.with(|c| *c.borrow_mut() = Some(original));
    SOURCE.with(|c| *c.borrow_mut() = Some(img));
}

#[wasm_bindgen]
pub fn studio_original() -> Vec<u8> {
    ORIGINAL.with(|c| c.borrow().as_ref().map(|i| i.as_raw().clone()).unwrap_or_default())
}

#[wasm_bindgen]
pub fn studio_crop(picture: f64, x: u32, y: u32, w: u32, h: u32) -> Result<(), JsValue> {
    send(Job::Crop(picture as u64, edits::Crop { x, y, w, h }))
}

#[wasm_bindgen]
pub fn studio_pixels() -> Vec<u8> {
    SOURCE.with(|c| {
        c.borrow()
            .as_ref()
            .map(|i| i.as_raw().clone())
            .unwrap_or_default()
    })
}

fn parse(recipe: &str) -> Result<(Style, Settings), JsValue> {
    Style::ALL
        .into_iter()
        .find_map(|style| panel::recipe::decode(style, recipe).map(|settings| (style, settings)))
        .ok_or_else(|| "Invalid recipe".into())
}

fn pixels(data: Vec<u8>, w: u32, h: u32) -> Result<RgbaImage, JsValue> {
    if w == 0 || h == 0 || w.max(h) > ascii::WORKING_EDGE || data.len() != (w * h * 4) as usize {
        return Err("Invalid working image".into());
    }
    Ok(RgbaImage::from_raw(w, h, data).unwrap())
}

#[wasm_bindgen]
pub fn studio_canonical(recipe: &str) -> Result<String, JsValue> {
    let (style, settings) = parse(recipe)?;
    Ok(panel::recipe::encode(style, settings))
}

#[wasm_bindgen]
pub fn studio_apply(
    recipe: &str,
    layout: String,
    name: String,
    data: Vec<u8>,
    w: u32,
    h: u32,
    crop: Option<Vec<u32>>,
) -> Result<(), JsValue> {
    let (style, settings) = parse(recipe)?;
    let source = if data.is_empty() {
        None
    } else {
        Some((name, pixels(data, w, h)?))
    };
    let crop = match crop.as_deref() {
        None => None,
        Some(&[x, y, w, h]) => Some(edits::Crop { x, y, w, h }),
        _ => return Err("Invalid crop".into()),
    };
    send(Job::Studio(style, settings, layout, source, crop))
}

fn send(job: Job) -> Result<(), JsValue> {
    CHANNEL.with(|c| {
        let binding = c.borrow();
        let (tx, ctx) = binding.as_ref().ok_or("Editor unavailable")?;
        tx.send(job)
            .map_err(|_| "Editor closed")?;
        ctx.request_repaint();
        Ok(())
    })
}

#[wasm_bindgen]
pub fn studio_recipe(index: usize, cols: u32) -> Result<String, JsValue> {
    let style = *Style::ALL.get(index).ok_or("Unknown style")?;
    Ok(panel::recipe::encode(
        style,
        style.settings(cols.clamp(16, 700)),
    ))
}

#[wasm_bindgen]
pub fn studio_render(
    data: Vec<u8>,
    w: u32,
    h: u32,
    recipe: &str,
    size: u32,
) -> Result<Vec<u8>, JsValue> {
    let (_, mut s) = parse(recipe)?;
    let img = pixels(data, w, h)?;
    if size <= 512 {
        s.cols = s.cols.min(120);
    }
    render_png(
        img,
        s,
        size.clamp(128, *panel::SIDES.last().unwrap()).into(),
        false,
    )
}

#[wasm_bindgen]
pub fn studio_export(
    data: Vec<u8>,
    w: u32,
    h: u32,
    recipe: &str,
    edge: u32,
    width: u32,
    height: u32,
    print: bool,
    transparent: bool,
) -> Result<Vec<u8>, JsValue> {
    use io::ExportSize;
    let size = match (edge, width, height, print) {
        (0, w, h, true) => ExportSize::Print(w, h),
        (0, w, h, false) => ExportSize::Exact(w, h),
        (side, 0, 0, false) if panel::SIDES.contains(&side) => ExportSize::LongEdge(side),
        _ => return Err("Invalid export size".into()),
    };
    let (_, settings) = parse(recipe)?;
    render_png(pixels(data, w, h)?, settings, size, transparent)
}

fn render_png(
    img: RgbaImage,
    s: Settings,
    size: io::ExportSize,
    transparent: bool,
) -> Result<Vec<u8>, JsValue> {
    let samples = ascii::sample_image(&img, &s);
    let (cols, rows, cells) = ascii::convert_samples(&samples, &s);
    io::encode_at(
        io::ExportKind::Png,
        cols,
        rows,
        &cells,
        s.mark,
        size,
        transparent,
    )
    .map_err(JsValue::from)
}

#[wasm_bindgen]
pub fn studio_print_png(data: Vec<u8>, w: u32, h: u32) -> Result<Vec<u8>, JsValue> {
    io::ExportSize::Print(w, h).validate()?;
    let image = RgbaImage::from_raw(w, h, data).ok_or("Invalid print pixels")?;
    io::encode_image(image, image::ImageFormat::Png, true).map_err(JsValue::from)
}

// Bounded 3:3:2 palette avoids a full quantization pass on each animation frame.
#[wasm_bindgen]
pub fn studio_gif(w: u16, h: u16, frames: &[u8]) -> Result<Vec<u8>, JsValue> {
    let len = usize::from(w) * usize::from(h);
    if len == 0
        || len > 640 * 640
        || frames.is_empty()
        || frames.len() % len != 0
        || frames.len() / len > 60
    {
        return Err("Invalid animation dimensions".into());
    }
    let mut palette = Vec::with_capacity(768);
    for i in 0..256u16 {
        palette.extend([(i >> 5) * 255 / 7, (i >> 2 & 7) * 255 / 7, (i & 3) * 85].map(|v| v as u8));
    }
    let mut bytes = Vec::new();
    let fail = |e: gif::EncodingError| JsValue::from_str(&e.to_string());
    {
        let mut writer = gif::Encoder::new(&mut bytes, w, h, &palette).map_err(fail)?;
        writer.set_repeat(gif::Repeat::Infinite).map_err(fail)?;
        for pixels in frames.chunks_exact(len) {
            let frame = gif::Frame {
                width: w,
                height: h,
                delay: 10,
                buffer: pixels.into(),
                ..Default::default()
            };
            writer.write_frame(&frame).map_err(fail)?;
        }
    }
    Ok(bytes)
}
