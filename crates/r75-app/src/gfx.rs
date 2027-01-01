//! 极简 GDI+ 自绘封装：圆角矩形、文字、圆、线、裁剪。
//!
//! 所有坐标都是逻辑像素（96 DPI），通过 GDI+ 世界变换按 DPI 缩放，
//! 字体使用系统自带的「Microsoft YaHei UI」（不内嵌字体，控制体积）。

#![allow(dead_code, non_snake_case)]

use std::collections::HashMap;
use std::ptr::null_mut;
use std::sync::{Mutex, Once, OnceLock};

use windows::core::PCWSTR;
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::Graphics::GdiPlus::*;

static INIT: Once = Once::new();

/// 进程级初始化 GDI+
/// 初始化 GDI+；返回 false 表示 startup 失败（界面无法绘制）
pub fn init() -> bool {
    static OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    INIT.call_once(|| unsafe {
        let mut input = GdiplusStartupInput::default();
        input.GdiplusVersion = 1;
        let mut token: usize = 0;
        let st = GdiplusStartup(&mut token, &input, null_mut());
        OK.store(st.0 == 0, std::sync::atomic::Ordering::Relaxed);
    });
    OK.load(std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Color(pub u32);

impl Color {
    pub const TRANSPARENT: Color = Color(0x0000_0000);
    pub const WHITE: Color = Color(0xFFFF_FFFF);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color(0xFF00_0000 | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
    }
    pub const fn hex(v: u32) -> Color {
        Color(0xFF00_0000 | (v & 0x00FF_FFFF))
    }
    pub const fn argb(a: u8, r: u8, g: u8, b: u8) -> Color {
        Color(((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
    }
    pub const fn with_alpha(self, a: u8) -> Color {
        Color((self.0 & 0x00FF_FFFF) | ((a as u32) << 24))
    }
    pub fn mix(self, other: Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        let ch = |sh: u32| -> u32 {
            let a = ((self.0 >> sh) & 0xFF) as f32;
            let b = ((other.0 >> sh) & 0xFF) as f32;
            (a * (1.0 - t) + b * t) as u32
        };
        Color((ch(24) << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0))
    }
    pub fn r(self) -> u8 {
        ((self.0 >> 16) & 0xFF) as u8
    }
    pub fn g(self) -> u8 {
        ((self.0 >> 8) & 0xFF) as u8
    }
    pub fn b(self) -> u8 {
        (self.0 & 0xFF) as u8
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn inset(&self, dx: f32, dy: f32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, (self.w - dx * 2.0).max(0.0), (self.h - dy * 2.0).max(0.0))
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px <= self.x + self.w && py <= self.y + self.h
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VAlign {
    Top,
    Middle,
    Bottom,
}

type FontKey = (i32, bool); // (size*10, bold)

struct FontCache {
    family: *mut GpFontFamily,
    fonts: HashMap<FontKey, *mut GpFont>,
    formats: HashMap<(i32, i32, i32), *mut GpStringFormat>, // (h_align, v_align, flags)
    measures: HashMap<(String, i32, bool), (f32, f32)>,
}

unsafe impl Send for FontCache {}

fn cache() -> &'static Mutex<FontCache> {
    static CACHE: OnceLock<Mutex<FontCache>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let family = unsafe {
            let mut f: *mut GpFontFamily = null_mut();
            // 优先系统自带的雅黑；预览环境（wine）里没有雅黑，退到 Noto CJK 等
            for name in [
                "Microsoft YaHei UI",
                "Microsoft YaHei",
                "Segoe UI",
                "Noto Sans CJK SC",
                "Noto Sans SC",
                "WenQuanYi Micro Hei",
                "SimSun",
                "Arial",
            ] {
                let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
                if GdipCreateFontFamilyFromName(PCWSTR(wide.as_ptr()), null_mut(), &mut f).0 == 0 && !f.is_null() {
                    break;
                }
                f = null_mut();
            }
            f
        };
        Mutex::new(FontCache { family, fonts: HashMap::new(), formats: HashMap::new(), measures: HashMap::new() })
    })
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 画布：包一层 GDI+ Graphics，退出作用域自动释放
pub struct Canvas {
    g: *mut GpGraphics,
    pub scale: f32,
}

impl Canvas {
    pub fn new(hdc: HDC, scale: f32) -> Option<Canvas> {
        init();
        unsafe {
            let mut g: *mut GpGraphics = null_mut();
            if GdipCreateFromHDC(hdc, &mut g).0 != 0 || g.is_null() {
                return None;
            }
            let _ = GdipSetPageUnit(g, UnitPixel);
            let _ = GdipSetSmoothingMode(g, SmoothingModeHighQuality);
            let _ = GdipSetTextRenderingHint(g, TextRenderingHint(3)); // AntiAliasGridFit，小字号更锐
            let _ = GdipSetTextContrast(g, 0);
            if (scale - 1.0).abs() > 0.001 {
                let _ = GdipScaleWorldTransform(g, scale, scale, MatrixOrder(0));
            }
            Some(Canvas { g, scale })
        }
    }

    fn font_ptr(&self, size: f32, bold: bool) -> *mut GpFont {
        let key = ((size * 10.0).round() as i32, bold);
        let mut c = cache().lock().unwrap();
        if let Some(f) = c.fonts.get(&key) {
            return *f;
        }
        unsafe {
            let mut f: *mut GpFont = null_mut();
            let style = if bold { 1 } else { 0 };
            if GdipCreateFont(c.family, size.max(1.0), style, UnitPixel, &mut f).0 != 0 {
                return null_mut();
            }
            c.fonts.insert(key, f);
            f
        }
    }

    fn format_ptr(&self, align: Align, valign: VAlign) -> *mut GpStringFormat {
        let ha = match align {
            Align::Left => 0,
            Align::Center => 1,
            Align::Right => 2,
        };
        let va = match valign {
            VAlign::Top => 0,
            VAlign::Middle => 1,
            VAlign::Bottom => 2,
        };
        let key = (ha, va, 0);
        let mut c = cache().lock().unwrap();
        if let Some(f) = c.formats.get(&key) {
            return *f;
        }
        unsafe {
            let mut fmt: *mut GpStringFormat = null_mut();
            // NoWrap(0x1000) | NoClip(0x4000)，避免被自动换行/省略号裁切
            if GdipCreateStringFormat(0x1000 | 0x4000, 0, &mut fmt).0 != 0 {
                return null_mut();
            }
            let _ = GdipSetStringFormatAlign(fmt, StringAlignment(ha));
            let _ = GdipSetStringFormatLineAlign(fmt, StringAlignment(va));
            c.formats.insert(key, fmt);
            fmt
        }
    }

    /// 测量文字尺寸（缓存）
    pub fn measure(&self, s: &str, size: f32, bold: bool) -> (f32, f32) {
        let key = (s.to_string(), (size * 10.0).round() as i32, bold);
        {
            let c = cache().lock().unwrap();
            if let Some(v) = c.measures.get(&key) {
                return *v;
            }
        }
        let f = self.font_ptr(size, bold);
        let fmt = self.format_ptr(Align::Left, VAlign::Top);
        if f.is_null() || fmt.is_null() {
            return (0.0, 0.0);
        }
        let w: Vec<u16> = to_wide(s);
        let layout = RectF { X: 0.0, Y: 0.0, Width: 4000.0, Height: 4000.0 };
        let mut bounds = RectF::default();
        let mut fitted: i32 = 0;
        let mut lines: i32 = 0;
        let wpx;
        let hpx;
        unsafe {
            let st = GdipMeasureString(self.g, PCWSTR(w.as_ptr()), (w.len() - 1) as i32, f, &layout, fmt, &mut bounds, &mut fitted, &mut lines);
            if st.0 != 0 {
                return (0.0, 0.0);
            }
            wpx = bounds.Width;
            hpx = bounds.Height;
        }
        let mut c = cache().lock().unwrap();
        c.measures.insert(key, (wpx, hpx));
        (wpx, hpx)
    }

    pub fn fill_rect(&self, r: Rect, color: Color) {
        if color.0 >> 24 == 0 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        unsafe {
            let mut brush: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(color.0, &mut brush).0 != 0 {
                return;
            }
            let _ = GdipFillRectangle(self.g, brush as *mut GpBrush, r.x, r.y, r.w, r.h);
            let _ = GdipDeleteBrush(brush as *mut GpBrush);
        }
    }

    pub fn fill_round_rect(&self, r: Rect, radius: f32, color: Color) {
        if color.0 >> 24 == 0 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let rad = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
        if rad < 0.25 {
            self.fill_rect(r, color);
            return;
        }
        let (x, y, w, h) = (r.x, r.y, r.w, r.h);
        let d = rad * 2.0;
        unsafe {
            let mut path: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path).0 != 0 {
                return;
            }
            let _ = GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            let _ = GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            let _ = GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            let _ = GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            let _ = GdipClosePathFigure(path);
            let mut brush: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(color.0, &mut brush).0 == 0 {
                let _ = GdipFillPath(self.g, brush as *mut GpBrush, path);
                let _ = GdipDeleteBrush(brush as *mut GpBrush);
            }
            let _ = GdipDeletePath(path);
        }
    }

    pub fn stroke_round_rect(&self, r: Rect, radius: f32, width: f32, color: Color) {
        if color.0 >> 24 == 0 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let rad = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
        let (x, y, w, h) = (r.x, r.y, r.w, r.h);
        let mut path: *mut GpPath = null_mut();
        unsafe {
            if GdipCreatePath(FillModeAlternate, &mut path).0 != 0 {
                return;
            }
            if rad < 0.25 {
                let _ = GdipAddPathRectangle(path, x, y, w, h);
            } else {
                let d = rad * 2.0;
                let _ = GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
                let _ = GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
                let _ = GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
                let _ = GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
                let _ = GdipClosePathFigure(path);
            }
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(color.0, width, UnitPixel, &mut pen).0 == 0 {
                let _ = GdipDrawPath(self.g, pen, path);
                let _ = GdipDeletePen(pen);
            }
            let _ = GdipDeletePath(path);
        }
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, radius: f32, color: Color) {
        if color.0 >> 24 == 0 {
            return;
        }
        unsafe {
            let mut brush: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(color.0, &mut brush).0 != 0 {
                return;
            }
            let _ = GdipFillEllipse(self.g, brush as *mut GpBrush, cx - radius, cy - radius, radius * 2.0, radius * 2.0);
            let _ = GdipDeleteBrush(brush as *mut GpBrush);
        }
    }

    /// 圆形描边
    pub fn fill_circle_ring(&self, cx: f32, cy: f32, radius: f32, color: Color) {
        if color.0 >> 24 == 0 {
            return;
        }
        unsafe {
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(color.0, 1.5, UnitPixel, &mut pen).0 != 0 {
                return;
            }
            let _ = GdipDrawEllipse(self.g, pen, cx - radius, cy - radius, radius * 2.0, radius * 2.0);
            let _ = GdipDeletePen(pen);
        }
    }

    pub fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Color) {
        unsafe {
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(color.0, width, UnitPixel, &mut pen).0 != 0 {
                return;
            }
            let _ = GdipDrawLine(self.g, pen, x1, y1, x2, y2);
            let _ = GdipDeletePen(pen);
        }
    }

    /// 画文字，返回文字实际宽度
    #[allow(clippy::too_many_arguments)]
    pub fn text(&self, s: &str, r: Rect, size: f32, bold: bool, color: Color, align: Align, valign: VAlign) -> f32 {
        if s.is_empty() {
            return 0.0;
        }
        let f = self.font_ptr(size, bold);
        let fmt = self.format_ptr(align, valign);
        if f.is_null() || fmt.is_null() {
            return 0.0;
        }
        let w: Vec<u16> = to_wide(s);
        let layout = RectF { X: r.x, Y: r.y, Width: r.w.max(1.0), Height: r.h.max(1.0) };
        unsafe {
            let mut brush: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(color.0, &mut brush).0 != 0 {
                return 0.0;
            }
            let _ = GdipDrawString(self.g, PCWSTR(w.as_ptr()), (w.len() - 1) as i32, f, &layout, fmt, brush as *const GpBrush);
            let _ = GdipDeleteBrush(brush as *mut GpBrush);
        }
        self.measure(s, size, bold).0
    }

    /// 进入裁剪区，返回状态句柄（配 `restore`）
    pub fn clip(&self, r: Rect) -> u32 {
        let mut st: u32 = 0;
        unsafe {
            let _ = GdipSaveGraphics(self.g, &mut st);
            let _ = GdipSetClipRect(self.g, r.x, r.y, r.w, r.h, CombineModeReplace);
        }
        st
    }

    pub fn restore(&self, state: u32) {
        unsafe {
            let _ = GdipRestoreGraphics(self.g, state);
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            let _ = GdipFlush(self.g, FlushIntention(0));
            let _ = GdipDeleteGraphics(self.g);
        }
    }
}
