//! 屏幕/窗口捕获与 GIF 编码：给 IPS 屏幕做素材用。
//!
//! 屏幕只认 320×172，所以抓到的画面统一等比缩放进这个画布（多余部分补黑边）。
//! GIF 用每帧独立的 256 色调色板（NeuQuant 量化），帧延迟由调用方按帧率换算。

use r75_proto::ips::{LCD_H, LCD_W};

/// 一个可录制的窗口
#[derive(Clone, Debug)]
pub struct WinInfo {
    pub handle: isize,
    pub title: String,
}

#[cfg(windows)]
mod sys {
    use super::WinInfo;
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ, SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsIconic, IsWindowVisible,
    };

    pub fn list_windows() -> Vec<WinInfo> {
        let mut out: Vec<WinInfo> = Vec::new();
        unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let out = &mut *(lparam.0 as *mut Vec<WinInfo>);
            unsafe {
                if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                    return BOOL(1);
                }
                let n = GetWindowTextLengthW(hwnd);
                if n <= 0 {
                    return BOOL(1);
                }
                let mut buf = vec![0u16; n as usize + 1];
                let got = GetWindowTextW(hwnd, &mut buf);
                if got <= 0 {
                    return BOOL(1);
                }
                buf.truncate(got as usize);
                let title = String::from_utf16_lossy(&buf);
                let title = title.trim().to_string();
                if title.is_empty() || title == "Program Manager" {
                    return BOOL(1);
                }
                out.push(WinInfo { handle: hwnd.0 as isize, title });
            }
            BOOL(1)
        }
        unsafe {
            let _ = EnumWindows(Some(cb), LPARAM(&mut out as *mut Vec<WinInfo> as isize));
        }
        out.sort_by(|a, b| a.title.cmp(&b.title));
        out.dedup_by(|a, b| a.title == b.title);
        out
    }

    /// 抓一块屏幕区域（`handle == 0` 为整个桌面），返回 BGRA 像素
    fn grab_bgra(handle: isize, x: i32, y: i32, w: i32, h: i32) -> Result<Vec<u8>, String> {
        if w <= 0 || h <= 0 {
            return Err("抓取区域为空".into());
        }
        unsafe {
            let _ = handle;
            let src = GetDC(None);
            if src.is_invalid() {
                return Err("拿不到屏幕句柄".into());
            }
            let mem = CreateCompatibleDC(Some(src));
            let bmp = CreateCompatibleBitmap(src, w, h);
            let old = SelectObject(mem, HGDIOBJ(bmp.0));
            let ok = BitBlt(mem, 0, 0, w, h, Some(src), x, y, SRCCOPY).is_ok();
            let mut buf = vec![0u8; (w * h * 4) as usize];
            let mut bi = BITMAPINFO::default();
            bi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let lines = GetDIBits(mem, bmp, 0, h as u32, Some(buf.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
            SelectObject(mem, old);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            let _ = DeleteDC(mem);
            ReleaseDC(None, src);
            if !ok || lines == 0 {
                return Err("抓屏失败（窗口可能被遮挡或受保护）".into());
            }
            Ok(buf)
        }
    }

    pub fn window_rect(handle: isize) -> Option<(i32, i32, i32, i32)> {
        let mut r = RECT::default();
        unsafe {
            GetWindowRect(HWND(handle as *mut core::ffi::c_void), &mut r).ok()?;
        }
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        if w <= 0 || h <= 0 {
            return None;
        }
        Some((r.left, r.top, w, h))
    }

    pub fn desktop_rect() -> (i32, i32, i32, i32) {
        unsafe {
            (
                0,
                0,
                windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
                    windows::Win32::UI::WindowsAndMessaging::SM_CXSCREEN,
                ) as i32,
                windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
                    windows::Win32::UI::WindowsAndMessaging::SM_CYSCREEN,
                ) as i32,
            )
        }
    }

    pub fn grab_screen(handle: isize) -> Result<Vec<u8>, String> {
        let (x, y, w, h) = if handle == 0 {
            desktop_rect()
        } else {
            window_rect(handle).ok_or_else(|| "窗口已经关了".to_string())?
        };
        grab_bgra(handle, x, y, w, h)
    }
}

#[cfg(not(windows))]
mod sys {
    use super::WinInfo;

    pub fn list_windows() -> Vec<WinInfo> {
        Vec::new()
    }

    pub fn grab_screen(_handle: isize) -> Result<Vec<u8>, String> {
        Err("只有 Windows 版能抓屏".into())
    }
}

#[allow(unused_imports)]
pub use sys::list_windows;

/// 抓一帧并等比缩放到屏幕画布，返回 RGBA
pub fn grab_frame(handle: isize) -> Result<Vec<u8>, String> {
    let (src, sw, sh) = match handle {
        0 => {
            #[cfg(windows)]
            {
                let (_, _, w, h) = sys::desktop_rect();
                (sys::grab_screen(0)?, w as usize, h as usize)
            }
            #[cfg(not(windows))]
            {
                return Err("只有 Windows 版能抓屏".into());
            }
        }
        h => {
            #[cfg(windows)]
            {
                let (_, _, w, hh) = sys::window_rect(h).ok_or_else(|| "窗口已经关了".to_string())?;
                (sys::grab_screen(h)?, w as usize, hh as usize)
            }
            #[cfg(not(windows))]
            {
                let _ = h;
                return Err("只有 Windows 版能抓屏".into());
            }
        }
    };
    if sw == 0 || sh == 0 {
        return Err("抓到的画面是空的".into());
    }
    Ok(scale_bgra_to_rgba(&src, sw, sh))
}

/// BGRA 原图 → 320×172 RGBA，等比缩放居中，空白补黑
pub fn scale_bgra_to_rgba(src: &[u8], sw: usize, sh: usize) -> Vec<u8> {
    let mut out = vec![0u8; LCD_W * LCD_H * 4];
    for p in out.chunks_mut(4) {
        p[3] = 255;
    }
    let (sw_f, sh_f) = (sw as f32, sh as f32);
    let scale = (LCD_W as f32 / sw_f).min(LCD_H as f32 / sh_f);
    let dw = (sw_f * scale).round().max(1.0) as usize;
    let dh = (sh_f * scale).round().max(1.0) as usize;
    let ox = (LCD_W - dw) / 2;
    let oy = (LCD_H - dh) / 2;
    for y in 0..dh {
        let sy = (y as f32 / dh as f32 * sh_f) as usize;
        let sy = sy.min(sh - 1);
        for x in 0..dw {
            let sx = (x as f32 / dw as f32 * sw_f) as usize;
            let sx = sx.min(sw - 1);
            let si = (sy * sw + sx) * 4;
            let di = ((oy + y) * LCD_W + ox + x) * 4;
            out[di] = src[si + 2];
            out[di + 1] = src[si + 1];
            out[di + 2] = src[si];
            out[di + 3] = 255;
        }
    }
    out
}

/// 一组 320×172 RGBA 帧 → GIF（每帧独立 256 色调色板）
pub fn encode_gif(frames: &[Vec<u8>], delay_cs: u16) -> Result<Vec<u8>, String> {
    use std::borrow::Cow;
    if frames.is_empty() {
        return Err("没有录到画面".into());
    }
    if frames.len() > 500 {
        return Err(format!("{} 帧超过屏幕 500 帧上限", frames.len()));
    }
    let mut buf: Vec<u8> = Vec::new();
    {
        let mut enc = gif::Encoder::new(&mut buf, LCD_W as u16, LCD_H as u16, &[]).map_err(|e| format!("GIF 初始化失败：{e}"))?;
        enc.set_repeat(gif::Repeat::Infinite).map_err(|e| format!("GIF 循环设置失败：{e}"))?;
        for (i, rgba) in frames.iter().enumerate() {
            if rgba.len() != LCD_W * LCD_H * 4 {
                return Err(format!("第 {i} 帧尺寸不对"));
            }
            let nq = color_quant::NeuQuant::new(10, 256, rgba);
            let idx: Vec<u8> = rgba.chunks(4).map(|p| nq.index_of(p) as u8).collect();
            let pal = nq.color_map_rgb();
            let mut frame = gif::Frame::default();
            frame.width = LCD_W as u16;
            frame.height = LCD_H as u16;
            frame.buffer = Cow::Owned(idx);
            frame.palette = Some(pal);
            frame.delay = delay_cs;
            frame.dispose = gif::DisposalMethod::Background;
            enc.write_frame(&frame).map_err(|e| format!("第 {i} 帧写入失败：{e}"))?;
        }
    }
    if buf.len() > r75_proto::ips::MAX_FILE {
        return Err(format!("录出来的 GIF {} 字节，超过 5 MiB", buf.len()));
    }
    Ok(buf)
}


/// 读 PNG 文件 → 320×172 RGBA（等比居中、补黑）
pub fn load_png_as_frame(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("打不开文件：{e}"))?;
    let dec = png::Decoder::new(file);
    let mut reader = dec.read_info().map_err(|e| format!("不是有效的 PNG：{e}"))?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| format!("PNG 解码失败：{e}"))?;
    buf.truncate(info.buffer_size());
    let (w, h) = (info.width as usize, info.height as usize);
    let bpp = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        _ => return Err("不支持的 PNG 颜色格式".into()),
    };
    // 转成 RGBA 再缩放（复用 BGRA 缩放器的思路，通道顺序手动对齐）
    let mut rgba = vec![255u8; w * h * 4];
    for i in 0..w * h {
        let s = i * bpp;
        let d = i * 4;
        match bpp {
            4 => rgba[d..d + 4].copy_from_slice(&buf[s..s + 4]),
            3 => {
                rgba[d] = buf[s];
                rgba[d + 1] = buf[s + 1];
                rgba[d + 2] = buf[s + 2];
            }
            2 => {
                rgba[d] = buf[s];
                rgba[d + 1] = buf[s];
                rgba[d + 2] = buf[s];
                rgba[d + 3] = buf[s + 1];
            }
            _ => {
                rgba[d] = buf[s];
                rgba[d + 1] = buf[s];
                rgba[d + 2] = buf[s];
            }
        }
    }
    // 缩放：把 RGBA 摆成 BGRA 交给缩放器，再摆回来
    let mut bgra = rgba.clone();
    for p in bgra.chunks_mut(4) {
        p.swap(0, 2);
    }
    let out = scale_bgra_to_rgba(&bgra, w, h);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_keeps_canvas_size() {
        let src = vec![128u8; 640 * 480 * 4];
        let out = scale_bgra_to_rgba(&src, 640, 480);
        assert_eq!(out.len(), LCD_W * LCD_H * 4);
        // 4:3 源放进 320×172：上下补黑边
        assert_eq!(out[3], 255);
    }

    #[test]
    fn gif_encodes() {
        let mut f = vec![0u8; LCD_W * LCD_H * 4];
        for (i, p) in f.chunks_mut(4).enumerate() {
            p[0] = (i % 255) as u8;
            p[3] = 255;
        }
        let gif = encode_gif(&[f.clone(), f], 8).unwrap();
        assert!(gif.starts_with(b"GIF89a"));
        assert!(gif.len() > 100);
    }

    #[test]
    fn empty_frames_rejected() {
        assert!(encode_gif(&[], 8).is_err());
    }
}
