//! MediaPipe landscape selfie segmentation. Activations are contiguous HWC floats.
use image::RgbaImage;
use std::sync::OnceLock;

include!("person/graph.rs");

fn weights() -> &'static [f32] {
    static WEIGHTS: OnceLock<Vec<f32>> = OnceLock::new();
    WEIGHTS.get_or_init(|| {
        include_bytes!("person/weights.bin")
            .chunks_exact(2)
            .map(|bytes| {
                // The fixed model contains only finite IEEE binary16 values.
                let bits = u16::from_le_bytes([bytes[0], bytes[1]]) as u32;
                let sign = (bits & 0x8000) << 16;
                let magnitude = bits & 0x7fff;
                if magnitude < 1024 {
                    f32::from_bits(sign | (magnitude as f32 * 2.0f32.powi(-24)).to_bits())
                } else {
                    f32::from_bits(sign | ((magnitude + (112 << 10)) << 13))
                }
            })
            .collect()
    })
}

/// Stretch to the model's input size and return a 256 × 144 row-major probability mask.
pub(super) fn segment(img: &RgbaImage) -> Vec<u8> {
    let (width, height) = img.dimensions();
    if width == 0 || height == 0 {
        return vec![0; 256 * 144];
    }
    let sample = |i: u32, size: u32, target: f32| {
        let pos = ((i as f32 + 0.5) * size as f32 / target - 0.5).max(0.0);
        let lo = pos as u32;
        (lo, (lo + 1).min(size - 1), pos.fract())
    };
    let mut input = Vec::with_capacity(256 * 144 * 3);
    for y in 0..144 {
        let (top, bottom, fy) = sample(y, height, 144.0);
        for x in 0..256 {
            let (left, right, fx) = sample(x, width, 256.0);
            let a = img.get_pixel(left, top);
            let b = img.get_pixel(right, top);
            let c = img.get_pixel(left, bottom);
            let d = img.get_pixel(right, bottom);
            for i in 0..3 {
                let upper = a[i] as f32 * (1.0 - fx) + b[i] as f32 * fx;
                let lower = c[i] as f32 * (1.0 - fx) + d[i] as f32 * fx;
                input.push((upper * (1.0 - fy) + lower * fy) / 255.0);
            }
        }
    }
    infer(input, weights())
        .into_iter()
        .map(|p| (p * 255.0).round() as u8)
        .collect()
}

fn activate(mut data: Vec<f32>, f: impl Fn(f32) -> f32) -> Vec<f32> {
    for x in &mut data {
        *x = f(*x);
    }
    data
}

fn combine(a: &[f32], b: &[f32], f: impl Fn(f32, f32) -> f32) -> Vec<f32> {
    let mut out = Vec::with_capacity(a.len());
    for chunk in a.chunks_exact(b.len()) {
        out.extend(chunk.iter().zip(b).map(|(&x, &y)| f(x, y)));
    }
    out
}

fn mean(input: &[f32], channels: usize) -> Vec<f32> {
    let mut sums = vec![0.0; channels];
    for pixel in input.chunks_exact(channels) {
        for (sum, value) in sums.iter_mut().zip(pixel) {
            *sum += value;
        }
    }
    let count = (input.len() / channels) as f32;
    activate(sums, |x| x / count)
}

fn accumulate<const N: usize>(out: &mut [f32; N], pixel: &[f32], kernel: &[f32]) {
    for (&x, row) in pixel.iter().zip(kernel.as_chunks::<N>().0) {
        for i in 0..N {
            out[i] += x * row[i];
        }
    }
}

fn pointwise<const N: usize>(
    input: &[f32],
    channels: usize,
    kernel: &[f32],
    bias: &[f32],
) -> Vec<f32> {
    let mut out = Vec::with_capacity(input.len() / channels * N);
    let initial: [f32; N] = bias.try_into().unwrap();
    for pixel in input.chunks_exact(channels) {
        let mut sums = initial;
        accumulate(&mut sums, pixel, kernel);
        out.extend_from_slice(&sums);
    }
    out
}

// The stride-two 3 × 3 stem pads only the bottom and right edges.
fn stem(input: &[f32], kernel: &[f32], bias: &[f32]) -> Vec<f32> {
    let mut out = Vec::with_capacity(128 * 72 * 16);
    for y in (0..144).step_by(2) {
        for x in (0..256).step_by(2) {
            let mut sums: [f32; 16] = bias.try_into().unwrap();
            for dy in 0..3.min(144 - y) {
                let start = ((y + dy) * 256 + x) * 3;
                let row = &input[start..start + 3.min(256 - x) * 3];
                accumulate(&mut sums, row, &kernel[dy * 9 * 16..]);
            }
            out.extend_from_slice(&sums);
        }
    }
    out
}

fn depthwise<const C: usize>(
    input: &[f32],
    width: usize,
    height: usize,
    size: usize,
    stride: usize,
    kernel: &[f32],
    bias: &[f32],
) -> Vec<f32> {
    let mut out = Vec::with_capacity(input.len() / (stride * stride));
    let pad = (size - stride) / 2;
    for y in (0..height).step_by(stride) {
        for x in (0..width).step_by(stride) {
            let mut sums: [f32; C] = bias.try_into().unwrap();
            for ky in pad.saturating_sub(y)..size.min(height + pad - y) {
                for kx in pad.saturating_sub(x)..size.min(width + pad - x) {
                    let offset = ((y + ky - pad) * width + x + kx - pad) * C;
                    let k = (ky * size + kx) * C;
                    let pixel = &input[offset..offset + C];
                    let filter = &kernel[k..k + C];
                    for i in 0..C {
                        sums[i] += pixel[i] * filter[i];
                    }
                }
            }
            out.extend_from_slice(&sums);
        }
    }
    out
}

fn upsample(input: &[f32], width: usize, height: usize, channels: usize) -> Vec<f32> {
    // Half-pixel centres at 2× put each sample a quarter pixel from its nearest neighbour.
    let neighbor = |i: usize, n: usize| {
        if i.is_multiple_of(2) {
            (i / 2).saturating_sub(1)
        } else {
            (i / 2 + 1).min(n - 1)
        }
    };
    let mut out = Vec::with_capacity(input.len() * 4);
    let pixel = |x, y| &input[(y * width + x) * channels..][..channels];
    for y in 0..2 * height {
        let ny = neighbor(y, height);
        for x in 0..2 * width {
            let nx = neighbor(x, width);
            let a = pixel(x / 2, y / 2);
            let b = pixel(nx, y / 2);
            let c = pixel(x / 2, ny);
            let d = pixel(nx, ny);
            for i in 0..channels {
                out.push((9.0 * a[i] + 3.0 * (b[i] + c[i]) + d[i]) / 16.0);
            }
        }
    }
    out
}

// Kernel and stride are both 2, so each input writes a disjoint 2 × 2 tile.
fn transpose(input: &[f32], kernel: &[f32], bias: &[f32]) -> Vec<f32> {
    let mut out = vec![bias[0]; 256 * 144];
    for (i, pixel) in input.as_chunks::<16>().0.iter().enumerate() {
        let start = (i / 128) * 512 + (i % 128) * 2;
        for (k, filter) in kernel.as_chunks::<16>().0.iter().enumerate() {
            let sum = &mut out[start + (k / 2) * 256 + k % 2];
            for c in 0..16 {
                *sum += pixel[c] * filter[c];
            }
        }
    }
    out
}
