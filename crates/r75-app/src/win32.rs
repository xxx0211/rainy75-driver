//! Win32 窗口外壳：注册窗口类、消息循环、双缓冲 GDI+ 自绘、鼠标 / DPI 处理。

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC, DeleteObject, EndPaint,
    GetDC, InvalidateRect, ReleaseDC, SelectObject, UpdateWindow, HBITMAP, HDC, HGDIOBJ, PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::gfx::{self, Canvas};
use crate::ui::Ui;

const LOGICAL_W: f32 = 1240.0;
const LOGICAL_H: f32 = 820.0;
const MIN_W: f32 = 1120.0;
const MIN_H: f32 = 740.0;

struct AppState {
    ui: Ui,
    dpi: f32,
    arrow: HCURSOR,
    hand: HCURSOR,
    ibeam: HCURSOR,
    buf_dc: HDC,
    buf_bmp: HBITMAP,
    old_bmp: HGDIOBJ,
    buf_w: i32,
    buf_h: i32,
}

fn load_cursor(id: PCWSTR) -> HCURSOR {
    unsafe { LoadCursorW(None, id).unwrap_or_default() }
}

impl AppState {
    unsafe fn paint(&mut self, hwnd: HWND) {
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let w = rc.right.max(1);
        let h = rc.bottom.max(1);
        if self.buf_bmp.0.is_null() || self.buf_w != w || self.buf_h != h {
            if self.buf_dc.0.is_null() {
                self.buf_dc = CreateCompatibleDC(None);
            }
            if !self.buf_bmp.0.is_null() {
                let _ = SelectObject(self.buf_dc, self.old_bmp);
                let _ = DeleteObject(HGDIOBJ(self.buf_bmp.0));
            }
            let screen = GetDC(None);
            let bmp = CreateCompatibleBitmap(screen, w, h);
            ReleaseDC(None, screen);
            self.old_bmp = SelectObject(self.buf_dc, HGDIOBJ(bmp.0));
            self.buf_bmp = bmp;
            self.buf_w = w;
            self.buf_h = h;
        }
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        if let Some(c) = Canvas::new(self.buf_dc, self.dpi) {
            let lw = w as f32 / self.dpi;
            let lh = h as f32 / self.dpi;
            self.ui.paint(&c, lw, lh);
        }
        let _ = BitBlt(hdc, 0, 0, w, h, Some(self.buf_dc), 0, 0, SRCCOPY);
        let _ = EndPaint(hwnd, &ps);
    }

    unsafe fn cleanup(&mut self) {
        // 退出前停止实时灯效推流并把键盘恢复成原固件灯效
        self.ui.shutdown();
        if !self.buf_dc.0.is_null() {
            if !self.buf_bmp.0.is_null() {
                let _ = SelectObject(self.buf_dc, self.old_bmp);
                let _ = DeleteObject(HGDIOBJ(self.buf_bmp.0));
            }
            let _ = DeleteDC(self.buf_dc);
        }
        self.buf_dc = HDC::default();
        self.buf_bmp = HBITMAP::default();
    }
}

fn mouse_xy(lp: LPARAM, dpi: f32) -> (f32, f32) {
    let raw = lp.0 as u32;
    let x = (raw & 0xFFFF) as u16 as i16 as f32 / dpi;
    let y = ((raw >> 16) & 0xFFFF) as u16 as i16 as f32 / dpi;
    (x, y)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lp.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return LRESULT(1);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let st = &mut *ptr;
    match msg {
        WM_CREATE => {
            let caption: u32 = 0x00F8F7F6; // COLORREF 0x00BBGGRR = 页面背景 #F6F7F8
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR,
                &caption as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
            // 后台键盘监听（打字响应类灯效要用）
            st.ui.attach_keys(hwnd);
            // 30ms 定时器：驱动侧栏/选中高亮的过渡动画与提示条过期
            SetTimer(Some(hwnd), 1, 30, None);
            LRESULT(0)
        }
        WM_INPUT => {
            st.ui.on_raw_input(lp);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            st.paint(hwnd);
            LRESULT(0)
        }
        WM_SIZE => {
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = mouse_xy(lp, st.dpi);
            st.ui.on_mouse_move(x, y);
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = mouse_xy(lp, st.dpi);
            st.ui.on_mouse_down(x, y);
            let _ = SetCapture(hwnd);
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            st.ui.on_mouse_up();
            let _ = ReleaseCapture();
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = (((wp.0 >> 16) & 0xFFFF) as u16 as i16) as f32 / 120.0;
            st.ui.on_wheel(0.0, 0.0, delta);
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if (lp.0 & 0xFFFF) as u32 == HTCLIENT {
                let cur = match st.ui.hover_cursor() {
                    1 => st.hand,
                    2 => st.ibeam,
                    _ => st.arrow,
                };
                SetCursor(Some(cur));
                LRESULT(1)
            } else {
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
        WM_CHAR => {
            // 搜索框输入（退格 / 回车 / 可打印字符）
            st.ui.on_char(wp.0 as u32);
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_KILLFOCUS => {
            // 失焦：结束宏录制并提交未确认的输入框，防止漏掉 key-up 或未提交编辑
            st.ui.on_focus_lost();
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            // 宏录制时把按键交给界面（非录制状态由 on_key_down 直接忽略）
            st.ui.on_key_down(wp.0 as u16);
            if wp.0 == 0x1B {
                // Esc：退出搜索框 / 取消二次确认 / 结束录制
                st.ui.on_escape();
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            } else {
                let _ = InvalidateRect(Some(hwnd), None, false);
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
        WM_KEYUP => {
            st.ui.on_key_up(wp.0 as u16);
            let _ = InvalidateRect(Some(hwnd), None, false);
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_TIMER => {
            // 只有动画进行中或提示条过期需要重绘时才刷新，平时不空转
            if st.ui.on_tick() {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wp.0 >> 16) & 0xFFFF) as u32;
            if new_dpi >= 48 {
                st.dpi = new_dpi as f32 / 96.0;
            }
            let r = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mm = &mut *(lp.0 as *mut MINMAXINFO);
            mm.ptMinTrackSize.x = (MIN_W * st.dpi) as i32;
            mm.ptMinTrackSize.y = (MIN_H * st.dpi) as i32;
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            st.cleanup();
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// 启动 GUI（阻塞到窗口关闭）。`demo` = 演示数据模式（不连接键盘，用于验收交互）。
pub fn run(demo: bool) -> i32 {
    unsafe {
        gfx::init();
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let hmodule = match GetModuleHandleW(None) {
            Ok(h) => h,
            Err(_) => return 1,
        };
        let hinst = HINSTANCE(hmodule.0);
        let arrow = load_cursor(IDC_ARROW);
        let hand = load_cursor(IDC_HAND);
        let ibeam = load_cursor(IDC_IBEAM);
        let brush = CreateSolidBrush(COLORREF(0x00F8F7F6));

        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: LoadIconW(None, IDI_APPLICATION).unwrap_or_default(),
            hCursor: arrow,
            hbrBackground: brush,
            lpszMenuName: PCWSTR::null(),
            lpszClassName: w!("Rainy75V2DriverWnd"),
        };
        if RegisterClassW(&wc) == 0 {
            return 1;
        }

        let dpi_u32 = GetDpiForSystem().max(96);
        let dpi = dpi_u32 as f32 / 96.0;
        let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
        let exstyle = WS_EX_APPWINDOW;
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: (LOGICAL_W * dpi) as i32,
            bottom: (LOGICAL_H * dpi) as i32,
        };
        let _ = AdjustWindowRectExForDpi(&mut rc, style, false, exstyle, dpi_u32);
        let (ww, wh) = (rc.right - rc.left, rc.bottom - rc.top);
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let x = ((sw - ww) / 2).max(0);
        let y = ((sh - wh) / 2).max(0);

        let state = Box::new(AppState {
            ui: if demo { Ui::demo() } else { Ui::new() },
            dpi,
            arrow,
            hand,
            ibeam,
            buf_dc: HDC::default(),
            buf_bmp: HBITMAP::default(),
            old_bmp: HGDIOBJ::default(),
            buf_w: 0,
            buf_h: 0,
        });
        let ptr = Box::into_raw(state);

        let hwnd = match CreateWindowExW(
            exstyle,
            w!("Rainy75V2DriverWnd"),
            w!("雨 75 V2 驱动"),
            style,
            x,
            y,
            ww,
            wh,
            None,
            None,
            Some(hinst),
            Some(ptr as *const core::ffi::c_void),
        ) {
            Ok(h) => h,
            Err(_) => {
                drop(Box::from_raw(ptr));
                return 1;
            }
        };
        // 创建后拿到实际 DPI（可能不同于系统 DPI）
        let real = GetDpiForWindow(hwnd);
        if real >= 48 {
            (*ptr).dpi = real as f32 / 96.0;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        msg.wParam.0 as i32
    }
}
