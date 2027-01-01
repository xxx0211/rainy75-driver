//! LCD colour-screen assets: PNG/JPEG/GIF import, 320×172 RGB565 BIN
//! conversion, GIF re-encoding and built-in wallpapers.

use std::borrow::Cow;
use std::io::Cursor;
use std::path::PathBuf;

pub const W: u32 = 320;
pub const H: u32 = 172;
/// 2× UI preview resolution (still sent to the keyboard as 320×172).
pub const PW: u32 = 640;
pub const PH: u32 = 344;
pub const BIN_BYTES: usize = (W * H * 2) as usize;
pub const MAX_FILE: usize = 5 * 1024 * 1024;
pub const MAX_FRAMES: usize = 300;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    Contain,
    Cover,
    Stretch,
}

impl Fit {
    pub fn label(self) -> &'static str {
        match self {
            Fit::Contain => "包含",
            Fit::Cover => "覆盖",
            Fit::Stretch => "拉伸",
        }
    }
}

#[derive(Clone)]
pub struct Source {
    pub name: String,
    pub gif: bool,
    pub width: u32,
    pub height: u32,
    /// Raw RGBA frames at the source resolution.
    pub frames: Vec<Vec<u8>>,
    /// Frame delays in 1/100 s (empty / 0 for stills).
    pub delays: Vec<u16>,
}

#[derive(Clone)]
pub struct Asset {
    pub name: String,
    pub ext: &'static str,
    pub bytes: Vec<u8>,
    /// 320×172 preview as 0xFFRRGGBB pixels.
    pub preview: Vec<u32>,
    /// 2× UI preview (640×344, high-quality resampled from the source).
    pub preview_hi: Vec<u32>,
    pub frames: usize,
}

impl Asset {
    pub fn size_text(&self) -> String {
        format!("{} KiB", (self.bytes.len() + 1023) / 1024)
    }
    pub fn info_text(&self) -> String {
        if self.frames > 1 {
            format!("{} · {} 帧 · {}", self.ext, self.frames, self.size_text())
        } else {
            format!("{} · {}", self.ext, self.size_text())
        }
    }
}

impl Source {
    pub fn from_file(path: &PathBuf) -> Result<Source, String> {
        let bytes = std::fs::read(path).map_err(|_| "无法读取文件".to_string())?;
        if bytes.is_empty() {
            return Err("文件为空".into());
        }
        if bytes.len() > MAX_FILE {
            return Err("文件超过 5 MiB 限制，请选择较小的文件".into());
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("素材")
            .to_string();
        let is_gif = bytes.len() >= 6 && (&bytes[..6] == b"GIF87a" || &bytes[..6] == b"GIF89a");
        if is_gif {
            let (w, h, frames, delays) = decode_gif(&bytes)?;
            Ok(Source { name: stem, gif: true, width: w, height: h, frames, delays })
        } else {
            let img = image::load_from_memory(&bytes).map_err(|_| "图片解码失败，请检查文件格式".to_string())?;
            let rgba = img.to_rgba8();
            let (w, h) = (rgba.width(), rgba.height());
            if w == 0 || h == 0 || (w as u64) * (h as u64) > 16_000_000 {
                return Err("图片尺寸无效或过大".into());
            }
            Ok(Source {
                name: stem,
                gif: false,
                width: w,
                height: h,
                frames: vec![rgba.into_raw()],
                delays: vec![0],
            })
        }
    }

    pub fn build(&self, fit: Fit) -> Result<Asset, String> {
        let fitted: Vec<Vec<u8>> = self
            .frames
            .iter()
            .map(|f| fit_frame(f, self.width, self.height, fit))
            .collect();
        let preview = preview_from_rgba(&fitted[0]);
        let preview_hi = preview_from_rgba(&fit_frame_to(
            &self.frames[0],
            self.width,
            self.height,
            fit,
            PW,
            PH,
        ));
        if self.gif {
            let delays: Vec<u16> = (0..fitted.len())
                .map(|i| self.delays.get(i).copied().unwrap_or(10))
                .collect();
            let bytes = encode_gif(&fitted, &delays)?;
            Ok(Asset {
                name: format!("{}.gif", self.name),
                ext: "GIF",
                bytes,
                preview,
                preview_hi,
                frames: fitted.len(),
            })
        } else {
            let bytes = rgba_to_bin(&fitted[0]);
            Ok(Asset {
                name: format!("{}.bin", self.name),
                ext: "BIN",
                bytes,
                preview,
                preview_hi,
                frames: 1,
            })
        }
    }
}

fn decode_gif(bytes: &[u8]) -> Result<(u32, u32, Vec<Vec<u8>>, Vec<u16>), String> {
    let mut opts = gif::DecodeOptions::new();
    opts.set_color_output(gif::ColorOutput::RGBA);
    let mut dec = opts
        .read_info(Cursor::new(bytes))
        .map_err(|_| "GIF 结构无效，无法解码".to_string())?;
    let w = dec.width() as u32;
    let h = dec.height() as u32;
    if w == 0 || h == 0 || w > 2048 || h > 2048 || w * h > 1_048_576 {
        return Err("GIF 尺寸过大".into());
    }
    let mut canvas = vec![0u8; (w * h * 4) as usize];
    let mut frames: Vec<Vec<u8>> = Vec::new();
    let mut delays: Vec<u16> = Vec::new();
    loop {
        let (left, top, fw, fh, dispose, delay, buf) = {
            let frame = match dec.read_next_frame().map_err(|_| "GIF 帧数据损坏".to_string())? {
                Some(f) => f,
                None => break,
            };
            if frame.needs_user_input {
                return Err("GIF 包含等待用户输入的帧，请转换为普通动图".into());
            }
            (
                frame.left as u32,
                frame.top as u32,
                frame.width as u32,
                frame.height as u32,
                frame.dispose,
                frame.delay,
                frame.buffer.to_vec(),
            )
        };
        if frames.len() >= MAX_FRAMES {
            return Err(format!("GIF 超过 {} 帧限制，请减少帧数", MAX_FRAMES));
        }
        if fw == 0 || fh == 0 || left + fw > w || top + fh > h {
            return Err("GIF 帧区域超出画布".into());
        }
        if buf.len() < (fw * fh * 4) as usize {
            return Err("GIF 帧数据不完整".into());
        }
        let saved = if dispose == gif::DisposalMethod::Previous {
            Some(canvas.clone())
        } else {
            None
        };
        for fy in 0..fh {
            for fx in 0..fw {
                let si = ((fy * fw + fx) * 4) as usize;
                let a = buf[si + 3];
                if a == 0 {
                    continue;
                }
                let di = (((top + fy) * w + left + fx) * 4) as usize;
                if a == 255 {
                    canvas[di..di + 4].copy_from_slice(&buf[si..si + 4]);
                } else {
                    let sa = a as u32;
                    let da = canvas[di + 3] as u32;
                    let out_a = sa + (da * (255 - sa) + 127) / 255;
                    for c in 0..3 {
                        let s = buf[si + c] as u32 * sa;
                        let d = canvas[di + c] as u32 * da * (255 - sa) / 255;
                        canvas[di + c] = ((s + d + out_a / 2) / out_a.max(1)) as u8;
                    }
                    canvas[di + 3] = out_a.min(255) as u8;
                }
            }
        }
        frames.push(canvas.clone());
        delays.push(if delay == 0 { 10 } else { delay.clamp(2, 200) });
        match dispose {
            gif::DisposalMethod::Background => {
                for fy in 0..fh {
                    let start = (((top + fy) * w + left) * 4) as usize;
                    let n = (fw * 4) as usize;
                    for b in &mut canvas[start..start + n] {
                        *b = 0;
                    }
                }
            }
            gif::DisposalMethod::Previous => {
                if let Some(s) = saved {
                    canvas = s;
                }
            }
            _ => {}
        }
    }
    if frames.is_empty() {
        return Err("GIF 没有有效画面".into());
    }
    Ok((w, h, frames, delays))
}

/// Composite a source frame over black and resize with Lanczos3. Resizing at
/// the source/gamma level avoids the shimmer and stair-stepping of point
/// bilinear sampling when large photos are scaled down to the LCD resolution.
pub fn fit_frame_to(src: &[u8], sw: u32, sh: u32, fit: Fit, dw: u32, dh: u32) -> Vec<u8> {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return vec![0u8; (dw.max(1) * dh.max(1) * 4) as usize];
    }
    let mut opaque = Vec::with_capacity((sw * sh * 4) as usize);
    for px in src.chunks_exact(4).take((sw * sh) as usize) {
        let a = px[3] as u32;
        opaque.push(((px[0] as u32 * a + 127) / 255) as u8);
        opaque.push(((px[1] as u32 * a + 127) / 255) as u8);
        opaque.push(((px[2] as u32 * a + 127) / 255) as u8);
        opaque.push(255);
    }
    let image = match image::RgbaImage::from_raw(sw, sh, opaque) {
        Some(i) => i,
        None => return vec![0u8; (dw * dh * 4) as usize],
    };
    use image::imageops::{crop_imm, resize, FilterType};
    match fit {
        Fit::Stretch => resize(&image, dw, dh, FilterType::Lanczos3).into_raw(),
        Fit::Contain => {
            let scale = (dw as f32 / sw as f32).min(dh as f32 / sh as f32);
            let tw = ((sw as f32 * scale).round() as u32).clamp(1, dw);
            let th = ((sh as f32 * scale).round() as u32).clamp(1, dh);
            let scaled = resize(&image, tw, th, FilterType::Lanczos3);
            let mut out = vec![0u8; (dw * dh * 4) as usize];
            let ox = (dw - tw) / 2;
            let oy = (dh - th) / 2;
            let sb = scaled.as_raw();
            for y in 0..th {
                let si = ((y * tw) * 4) as usize;
                let di = (((oy + y) * dw + ox) * 4) as usize;
                out[di..di + (tw * 4) as usize].copy_from_slice(&sb[si..si + (tw * 4) as usize]);
            }
            out
        }
        Fit::Cover => {
            let scale = (dw as f32 / sw as f32).max(dh as f32 / sh as f32);
            let tw = ((sw as f32 * scale).ceil() as u32).max(dw);
            let th = ((sh as f32 * scale).ceil() as u32).max(dh);
            let scaled = resize(&image, tw, th, FilterType::Lanczos3);
            let ox = (tw - dw) / 2;
            let oy = (th - dh) / 2;
            crop_imm(&scaled, ox, oy, dw, dh).to_image().into_raw()
        }
    }
}

/// Fit a source frame into the 320×172 LCD canvas, compositing alpha over black.
pub fn fit_frame(src: &[u8], sw: u32, sh: u32, fit: Fit) -> Vec<u8> {
    fit_frame_to(src, sw, sh, fit, W, H)
}

pub fn rgba_to_bin(rgba: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; BIN_BYTES];
    for (i, px) in rgba.chunks_exact(4).take((W * H) as usize).enumerate() {
        let v = (((px[0] as u16) >> 3) << 11) | (((px[1] as u16) >> 2) << 5) | ((px[2] as u16) >> 3);
        out[i * 2] = (v & 0xFF) as u8;
        out[i * 2 + 1] = (v >> 8) as u8;
    }
    out
}

fn preview_from_rgba(rgba: &[u8]) -> Vec<u32> {
    rgba.chunks_exact(4)
        .map(|p| 0xFF00_0000 | ((p[0] as u32) << 16) | ((p[1] as u32) << 8) | p[2] as u32)
        .collect()
}

fn build_palette() -> Vec<u8> {
    let mut p = Vec::with_capacity(768);
    for r in 0..6 {
        for g in 0..6 {
            for b in 0..6 {
                p.push((r * 255 / 5) as u8);
                p.push((g * 255 / 5) as u8);
                p.push((b * 255 / 5) as u8);
            }
        }
    }
    for i in 0..40 {
        let v = (i * 255 / 39) as u8;
        p.extend_from_slice(&[v, v, v]);
    }
    p
}

fn map_color(r: u8, g: u8, b: u8) -> u8 {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    if max - min <= 12 {
        let gray = ((r as u32 + g as u32 + b as u32 + 1) / 3) as u32;
        return 216 + ((gray * 39 + 127) / 255).min(39) as u8;
    }
    let ri = ((r as u32 * 5 + 127) / 255).min(5) as u8;
    let gi = ((g as u32 * 5 + 127) / 255).min(5) as u8;
    let bi = ((b as u32 * 5 + 127) / 255).min(5) as u8;
    ri * 36 + gi * 6 + bi
}

fn encode_gif(frames: &[Vec<u8>], delays: &[u16]) -> Result<Vec<u8>, String> {
    let palette = build_palette();
    let mut out = Vec::new();
    {
        let mut enc = gif::Encoder::new(&mut out, W as u16, H as u16, &palette)
            .map_err(|_| "GIF 编码失败".to_string())?;
        if frames.len() > 1 {
            enc.set_repeat(gif::Repeat::Infinite)
                .map_err(|_| "GIF 编码失败".to_string())?;
        }
        for (i, frame) in frames.iter().enumerate() {
            let mut idx = Vec::with_capacity((W * H) as usize);
            for p in frame.chunks_exact(4).take((W * H) as usize) {
                idx.push(map_color(p[0], p[1], p[2]));
            }
            let mut f = gif::Frame::default();
            f.width = W as u16;
            f.height = H as u16;
            f.buffer = Cow::Owned(idx);
            f.delay = delays.get(i).copied().unwrap_or(10).clamp(2, 200);
            f.dispose = gif::DisposalMethod::Keep;
            enc.write_frame(&f).map_err(|_| "GIF 编码失败".to_string())?;
        }
    }
    if out.len() > MAX_FILE {
        return Err("GIF 超过 5 MiB 限制，请减少帧数或画面复杂度".into());
    }
    Ok(out)
}

// ---------------------------------------------------------------- built-in wallpapers

pub const PRESETS: [&str; 6] = ["极光", "落日", "霓虹", "深海", "樱花", "星夜"];

pub fn preset_source(idx: usize) -> Source {
    let mut buf = vec![0u8; (W * H * 4) as usize];
    match idx {
        0 => preset_aurora(&mut buf),
        1 => preset_sunset(&mut buf),
        2 => preset_neon(&mut buf),
        3 => preset_ocean(&mut buf),
        4 => preset_sakura(&mut buf),
        _ => preset_night(&mut buf),
    }
    Source {
        name: PRESETS.get(idx).copied().unwrap_or("壁纸").to_string(),
        gif: false,
        width: W,
        height: H,
        frames: vec![buf],
        delays: vec![0],
    }
}

fn put(buf: &mut [u8], x: i32, y: i32, r: f32, g: f32, b: f32, a: f32) {
    if x < 0 || y < 0 || x >= W as i32 || y >= H as i32 {
        return;
    }
    let i = ((y as u32 * W + x as u32) * 4) as usize;
    let a = a.clamp(0.0, 1.0);
    buf[i] = (buf[i] as f32 * (1.0 - a) + r.clamp(0.0, 255.0) * a).round() as u8;
    buf[i + 1] = (buf[i + 1] as f32 * (1.0 - a) + g.clamp(0.0, 255.0) * a).round() as u8;
    buf[i + 2] = (buf[i + 2] as f32 * (1.0 - a) + b.clamp(0.0, 255.0) * a).round() as u8;
    buf[i + 3] = 255;
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn set_rgb(buf: &mut [u8], x: i32, y: i32, c: [f32; 3]) {
    put(buf, x, y, c[0], c[1], c[2], 1.0);
}

fn preset_aurora(buf: &mut [u8]) {
    for y in 0..H {
        for x in 0..W {
            let t = y as f32 / H as f32;
            let sky = lerp3([6.0, 12.0, 34.0], [12.0, 28.0, 62.0], t);
            set_rgb(buf, x as i32, y as i32, sky);
        }
    }
    // stars
    let mut seed = 0x1234_5678u32;
    for _ in 0..90 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let x = (seed >> 8) % W;
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let y = (seed >> 8) % (H * 2 / 3);
        put(buf, x as i32, y as i32, 230.0, 240.0, 255.0, 0.55 + ((seed & 7) as f32) * 0.06);
    }
    // green/cyan curtain
    for x in 0..W {
        let fx = x as f32;
        let cy = 55.0 + (fx * 0.032).sin() * 18.0 + (fx * 0.071 + 1.3).sin() * 8.0;
        for y in 0..H {
            let d = y as f32 - cy;
            let glow = (-(d * d) / 520.0).exp() * 0.95;
            if glow > 0.02 {
                let shift = (fx * 0.024 + 0.8).sin() * 22.0;
                let col = lerp3([60.0, 245.0, 170.0], [40.0, 150.0, 255.0], ((d + shift) / 80.0 + 0.5).clamp(0.0, 1.0));
                put(buf, x as i32, y as i32, col[0], col[1], col[2], glow * 0.75);
            }
        }
    }
    // violet ribbon
    for x in 0..W {
        let fx = x as f32;
        let cy = 102.0 + (fx * 0.028 + 2.0).sin() * 16.0 + (fx * 0.06).cos() * 5.0;
        for y in 0..H {
            let d = y as f32 - cy;
            let glow = (-(d * d) / 360.0).exp() * 0.7;
            if glow > 0.02 {
                put(buf, x as i32, y as i32, 170.0, 95.0, 255.0, glow * 0.6);
            }
        }
    }
    // dark ridge at bottom
    for x in 0..W {
        let h = 148.0 - (x as f32 * 0.047).sin() * 7.0 - (x as f32 * 0.021 + 1.0).sin() * 6.0;
        for y in h as i32..H as i32 {
            set_rgb(buf, x as i32, y, [5.0, 9.0, 20.0]);
        }
    }
}

fn preset_sunset(buf: &mut [u8]) {
    let stops = [
        (0.0, [24.0, 28.0, 68.0]),
        (0.38, [96.0, 44.0, 128.0]),
        (0.62, [236.0, 96.0, 96.0]),
        (0.72, [255.0, 185.0, 90.0]),
    ];
    for y in 0..H {
        let t = y as f32 / H as f32;
        let mut col = stops[3].1;
        for w in stops.windows(2) {
            if t >= w[0].0 && t <= w[1].0 {
                col = lerp3(w[0].1, w[1].1, (t - w[0].0) / (w[1].0 - w[0].0));
                break;
            }
        }
        for x in 0..W {
            set_rgb(buf, x as i32, y as i32, col);
        }
    }
    let (cx, cy, rad) = (160.0f32, 92.0f32, 36.0f32);
    for y in 0..120 {
        for x in 0..W {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            if d < rad + 27.0 {
                let halo = ((rad + 27.0 - d) / 27.0).clamp(0.0, 1.0) * 0.35;
                put(buf, x as i32, y, 255.0, 170.0, 80.0, halo);
            }
            if d < rad {
                let c = lerp3([255.0, 236.0, 170.0], [255.0, 110.0, 70.0], ((y as f32 - (cy - rad)) / (rad * 2.0)).clamp(0.0, 1.0));
                set_rgb(buf, x as i32, y, c);
            }
        }
    }
    // sea
    for y in 112..H {
        let t = (y - 112) as f32 / (H - 112) as f32;
        let col = lerp3([70.0, 45.0, 100.0], [12.0, 20.0, 46.0], t);
        for x in 0..W {
            set_rgb(buf, x as i32, y as i32, col);
        }
    }
    // reflection bands
    for i in 0..12 {
        let y = 116 + i * 4 + i * i / 6;
        if y >= H as i32 {
            break;
        }
        let half = (36 - i * 2).max(6) as i32;
        for x in (160 - half)..=(160 + half) {
            let wav = ((x + i * 7) as f32 * 0.2).sin() * 1.6;
            put(buf, x, y, 255.0, 150.0 + i as f32 * 4.0, 90.0, 0.55 + wav * 0.05);
        }
    }
    // hills
    for x in 0..W {
        let h = 114.0 - (x as f32 * 0.026 + 0.7).sin() * 10.0 - (x as f32 * 0.063).sin() * 4.0;
        for y in h as i32..116 {
            set_rgb(buf, x as i32, y, [34.0, 24.0, 62.0]);
        }
    }
}

fn preset_neon(buf: &mut [u8]) {
    for y in 0..H {
        for x in 0..W {
            let t = y as f32 / H as f32;
            let col = lerp3([10.0, 4.0, 32.0], [26.0, 6.0, 52.0], t);
            set_rgb(buf, x as i32, y as i32, col);
        }
    }
    let (cx, cy, rad) = (160.0f32, 74.0f32, 38.0f32);
    for y in 36..114 {
        for x in 120..202 {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            if d < rad {
                let c = lerp3([255.0, 225.0, 90.0], [255.0, 58.0, 150.0], ((y as f32 - (cy - rad)) / (rad * 2.0)).clamp(0.0, 1.0));
                if (y - 56) % 9 >= 2 {
                    set_rgb(buf, x, y, c);
                }
            } else if d < rad + 10.0 {
                put(buf, x, y, 255.0, 70.0, 170.0, (rad + 10.0 - d) / 10.0 * 0.35);
            }
        }
    }
    let horizon = 104.0;
    // horizon glow
    for y in 100..108 {
        for x in 0..W {
            put(buf, x as i32, y, 255.0, 60.0, 180.0, 0.25);
        }
    }
    // perspective grid
    for i in 0..14 {
        let xb = -220.0 + i as f32 * 60.0;
        for y in 104..H {
            let t = (y as f32 - horizon) / (H as f32 - horizon);
            let x = 160.0 + (xb - 160.0) * t;
            put(buf, x as i32, y as i32, 0.0, 215.0, 255.0, 0.55);
            put(buf, x as i32 + 1, y as i32, 0.0, 215.0, 255.0, 0.35);
        }
    }
    for i in 0..8 {
        let t = (i as f32 / 7.0).powf(1.8);
        let y = horizon + t * (H as f32 - horizon);
        for x in 0..W {
            put(buf, x as i32, y as i32, 255.0, 50.0, 200.0, 0.6);
        }
    }
}

fn preset_ocean(buf: &mut [u8]) {
    for y in 0..H {
        let t = y as f32 / H as f32;
        let col = lerp3([4.0, 32.0, 68.0], [8.0, 96.0, 138.0], t * 0.9);
        for x in 0..W {
            set_rgb(buf, x as i32, y as i32, col);
        }
    }
    // light shafts
    for i in 0..5 {
        let x0 = 70.0 + i as f32 * 44.0;
        for y in 0..H {
            let spread = 1.0 + y as f32 * 0.035;
            let cx = 160.0 + (x0 - 160.0) * spread;
            let half = 10.0 + y as f32 * 0.09;
            for x in (cx - half) as i32..=(cx + half) as i32 {
                if x >= 0 && x < W as i32 {
                    put(buf, x, y as i32, 150.0, 230.0, 255.0, 0.07);
                }
            }
        }
    }
    // bubbles
    let bubbles = [(58, 128, 12.0), (92, 68, 6.0), (240, 44, 8.0), (268, 118, 14.0), (196, 140, 5.0), (214, 86, 4.0), (130, 26, 5.0), (40, 52, 4.0)];
    for &(bx, by, rad) in &bubbles {
        for y in (by as f32 - rad - 2.0) as i32..=(by as f32 + rad + 2.0) as i32 {
            for x in (bx as f32 - rad - 2.0) as i32..=(bx as f32 + rad + 2.0) as i32 {
                let d = ((x as f32 - bx as f32).powi(2) + (y as f32 - by as f32).powi(2)).sqrt();
                if (d - rad).abs() < 1.25 {
                    put(buf, x, y, 190.0, 245.0, 255.0, 0.55);
                } else if d < rad {
                    put(buf, x, y, 80.0, 190.0, 230.0, 0.12);
                }
                let hd = ((x as f32 - (bx as f32 - rad * 0.35)).powi(2) + (y as f32 - (by as f32 - rad * 0.35)).powi(2)).sqrt();
                if hd < (rad * 0.2).max(1.2) {
                    put(buf, x, y, 255.0, 255.0, 255.0, 0.7);
                }
            }
        }
    }
    // seabed waves
    for x in 0..W {
        let h = 156.0 + (x as f32 * 0.05).sin() * 4.0;
        for y in h as i32..H as i32 {
            set_rgb(buf, x as i32, y, [4.0, 26.0, 48.0]);
        }
    }
}

fn preset_sakura(buf: &mut [u8]) {
    for y in 0..H {
        let t = y as f32 / H as f32;
        let col = lerp3([255.0, 238.0, 245.0], [248.0, 190.0, 214.0], t);
        for x in 0..W {
            set_rgb(buf, x as i32, y as i32, col);
        }
    }
    // soft sun glow
    for y in 0..H {
        for x in 0..W {
            let d = ((x as f32 - 250.0).powi(2) + (y as f32 - 48.0).powi(2)).sqrt();
            if d < 62.0 {
                put(buf, x as i32, y as i32, 255.0, 250.0, 235.0, (1.0 - d / 62.0) * 0.55);
            }
        }
    }
    // branch
    let pts: [(f32, f32); 5] = [(0.0, 28.0), (70.0, 44.0), (140.0, 72.0), (206.0, 102.0), (262.0, 118.0)];
    for w in pts.windows(2) {
        let (x0, y0, x1, y1) = (w[0].0, w[0].1, w[1].0, w[1].1);
        let steps = ((x1 - x0).abs().max((y1 - y0).abs()) * 2.0) as i32;
        for i in 0..=steps {
            let t = i as f32 / steps.max(1) as f32;
            let x = x0 + (x1 - x0) * t;
            let y = y0 + (y1 - y0) * t;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    put(buf, x as i32 + dx, y as i32 + dy, 98.0, 62.0, 72.0, 0.48);
                }
            }
        }
    }
    // blossoms
    let mut seed = 0xCAFE_1234u32;
    for i in 0..26 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let seg = (seed as usize >> 16) % (pts.len() - 1);
        let t = ((seed >> 8) & 0xFF) as f32 / 255.0;
        let bx = pts[seg].0 + (pts[seg + 1].0 - pts[seg].0) * t;
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let by = pts[seg].1 + (pts[seg + 1].1 - pts[seg].1) * t + (((seed >> 16) & 31) as f32 - 15.0);
        let rad = 5.5 + ((i * 7) % 5) as f32 * 0.9;
        for y in (by - rad - 1.0) as i32..=(by + rad + 1.0) as i32 {
            for x in (bx - rad - 1.0) as i32..=(bx + rad + 1.0) as i32 {
                let d = ((x as f32 - bx).powi(2) + (y as f32 - by).powi(2)).sqrt();
                let ang = (y as f32 - by).atan2(x as f32 - bx);
                let petal = rad * (0.78 + 0.16 * (ang * 5.0).cos());
                if d < petal {
                    let c = lerp3([255.0, 255.0, 255.0], [244.0, 112.0, 162.0], (d / rad).clamp(0.0, 1.0));
                    put(buf, x, y, c[0], c[1], c[2], 0.92);
                }
            }
        }
        put(buf, bx as i32, by as i32, 255.0, 228.0, 120.0, 0.95);
    }
    // falling petals
    let mut s2 = 77u32;
    for _ in 0..34 {
        s2 = s2.wrapping_mul(1664525).wrapping_add(1013904223);
        let x = (s2 >> 9) % W;
        s2 = s2.wrapping_mul(1664525).wrapping_add(1013904223);
        let y = (s2 >> 9) % H;
        for dy in 0..2 {
            for dx in 0..3 {
                put(buf, (x + dx) as i32, (y + dy) as i32, 255.0, 160.0, 196.0, 0.75);
            }
        }
    }
}

fn preset_night(buf: &mut [u8]) {
    for y in 0..H {
        let t = y as f32 / H as f32;
        let col = lerp3([5.0, 8.0, 26.0], [18.0, 28.0, 74.0], t);
        for x in 0..W {
            set_rgb(buf, x as i32, y as i32, col);
        }
    }
    // moon
    let (cx, cy, rad) = (236.0f32, 52.0f32, 28.0f32);
    for y in 14..92 {
        for x in 198..276 {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            if d < rad + 16.0 {
                put(buf, x, y, 150.0, 190.0, 255.0, ((rad + 16.0 - d) / 16.0).clamp(0.0, 1.0) * 0.22);
            }
            if d < rad {
                let d2 = ((x as f32 - (cx - 11.0)).powi(2) + (y as f32 - (cy - 6.0)).powi(2)).sqrt();
                if d2 > rad * 0.92 {
                    put(buf, x, y, 245.0, 240.0, 215.0, 0.98);
                }
            }
        }
    }
    let mut seed = 0x51F0_1234u32;
    for _ in 0..140 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let x = (seed >> 8) % W;
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let y = (seed >> 8) % 128;
        let a = 0.35 + ((seed & 15) as f32) * 0.04;
        put(buf, x as i32, y as i32, 230.0, 240.0, 255.0, a);
        if (seed & 31) == 0 {
            put(buf, x as i32 + 1, y as i32, 230.0, 240.0, 255.0, a * 0.5);
        }
    }
    // shooting star
    for i in 0..26 {
        put(buf, 70 + i, 32 + (i as f32 * 0.45) as i32, 255.0, 250.0, 230.0, (1.0 - i as f32 / 26.0) * 0.85);
    }
    // mountains
    for x in 0..W {
        let fx = x as f32;
        let h = 132.0 - (fx * 0.044 + 0.4).sin() * 18.0 - (fx * 0.017).sin() * 9.0;
        for y in h as i32..H as i32 {
            let depth = (y as f32 - h) / 42.0;
            set_rgb(buf, x as i32, y, lerp3([14.0, 22.0, 46.0], [4.0, 7.0, 16.0], depth));
        }
    }
}

pub fn pick_image_file() -> Option<PathBuf> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    unsafe {
        let mut buf = vec![0u16; 1024];
        let filter: Vec<u16> = "图片 (PNG / JPEG / GIF)\0*.png;*.jpg;*.jpeg;*.gif\0所有文件\0*.*\0\0"
            .encode_utf16()
            .collect();
        let mut ofn = OPENFILENAMEW::default();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = PCWSTR(filter.as_ptr());
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = PWSTR(buf.as_mut_ptr());
        ofn.nMaxFile = buf.len() as u32;
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut ofn).as_bool() {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
            if len > 0 {
                return Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])));
            }
        }
        None
    }
}

/// Lazily rendered 640×344 previews for the six built-in wallpapers.
pub fn preset_previews() -> &'static [Vec<u32>] {
    static CACHE: std::sync::OnceLock<Vec<Vec<u32>>> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        (0..PRESETS.len())
            .map(|i| {
                let src = preset_source(i);
                preview_from_rgba(&fit_frame_to(
                    &src.frames[0],
                    src.width,
                    src.height,
                    Fit::Stretch,
                    PW,
                    PH,
                ))
            })
            .collect()
    })
}
