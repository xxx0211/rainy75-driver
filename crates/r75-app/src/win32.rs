//! Win32 窗口外壳：注册窗口类、消息循环、双缓冲 GDI+ 自绘、鼠标 / DPI 处理。

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, COLORREF, ERROR_ALREADY_EXISTS, HINSTANCE, HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC, DeleteObject, EndPaint,
    GetDC, InvalidateRect, ReleaseDC, SelectObject, UpdateWindow, HBITMAP, HDC, HGDIOBJ, PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::gfx::{self, Canvas, Rect};
use crate::ui::Ui;

const LOGICAL_W: f32 = 1240.0;
const LOGICAL_H: f32 = 820.0;
const MIN_W: f32 = 1120.0;
const MIN_H: f32 = 740.0;

struct AppState {
    ui: Ui,
    safe: bool,
    dpi: f32,
    arrow: HCURSOR,
    hand: HCURSOR,
    ibeam: HCURSOR,
    buf_dc: HDC,
    buf_bmp: HBITMAP,
    old_bmp: HGDIOBJ,
    buf_w: i32,
    buf_h: i32,
    /// 下一次 WM_PAINT 只重绘这块（逻辑坐标）；None = 整窗
    dirty: Option<Rect>,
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
        let partial = self.dirty.take();
        if let Some(c) = Canvas::new(self.buf_dc, self.dpi) {
            let lw = w as f32 / self.dpi;
            let lh = h as f32 / self.dpi;
            match partial {
                Some(r) => {
                    // 只画进这块（缓冲区其余部分保留上一帧内容），后面也只拷这块
                    let st = c.clip(r);
                    self.ui.paint(&c, lw, lh);
                    c.restore(st);
                }
                None => self.ui.paint(&c, lw, lh),
            }
        }
        match partial {
            Some(r) => {
                let d = self.dpi;
                let x0 = (r.x * d).floor() as i32 - 2;
                let y0 = (r.y * d).floor() as i32 - 2;
                let x1 = ((r.x + r.w) * d).ceil() as i32 + 2;
                let y1 = ((r.y + r.h) * d).ceil() as i32 + 2;
                let bw = (x1 - x0).max(1).min(w);
                let bh = (y1 - y0).max(1).min(h);
                let _ = BitBlt(hdc, x0, y0, bw, bh, Some(self.buf_dc), x0, y0, SRCCOPY);
            }
            None => {
                let _ = BitBlt(hdc, 0, 0, w, h, Some(self.buf_dc), 0, 0, SRCCOPY);
            }
        }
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
            // 后台键盘监听（打字响应类灯效要用）；安全模式下不装，避免个别机器注册失败卡住
            if !st.safe {
                st.ui.attach_keys(hwnd);
            }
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
                // 灯效推流只刷预览卡那块（真机上整窗重绘会把消息循环拖住，看着就是卡顿）
                match st.ui.take_dirty() {
                    Some(r) => {
                        st.dirty = Some(r);
                        let d = st.dpi;
                        let pr = RECT {
                            left: (r.x * d).floor() as i32 - 2,
                            top: (r.y * d).floor() as i32 - 2,
                            right: ((r.x + r.w) * d).ceil() as i32 + 2,
                            bottom: ((r.y + r.h) * d).ceil() as i32 + 2,
                        };
                        let _ = InvalidateRect(Some(hwnd), Some(&pr), false);
                    }
                    None => {
                        st.dirty = None;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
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

/// 启动失败时弹窗（已先写入日志），避免 Windows 下静默退出被当成「打不开」
pub fn fatal(msg: &str) {
    crate::diag::log(&format!("fatal: {msg}"));
    let text: Vec<u16> = msg.encode_utf16().chain(std::iter::once(0)).collect();
    let cap: Vec<u16> = "Rainy 75 V2 驱动".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = MessageBoxW(None, PCWSTR(text.as_ptr()), PCWSTR(cap.as_ptr()), MB_OK | MB_ICONERROR);
    }
}

/// 是/否确认框（返回 true = 选了「是」）
pub fn confirm_yes_no(msg: &str) -> bool {
    let text: Vec<u16> = msg.encode_utf16().chain(std::iter::once(0)).collect();
    let cap: Vec<u16> = "Rainy 75 V2 驱动".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        MessageBoxW(None, PCWSTR(text.as_ptr()), PCWSTR(cap.as_ptr()), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON1)
            == IDYES
    }
}

/// exe 是否跑在临时目录里（压缩包预览双击、下载器直接运行、解压到 %TEMP%）
/// 这种情况旁边没有 r75ctl.exe、退出即被清掉、日志也可能写不进去，是最常见的「打不开」之一
pub fn running_from_temp() -> Option<String> {
    let path = std::env::current_exe().ok()?;
    let s = path.to_string_lossy().to_lowercase();
    let hits = ["\\temp\\", "/temp/", "\\rar$", "\\7zo", "\\wz", "\\appdata\\local\\temp"];
    if hits.iter().any(|h| s.contains(h)) {
        Some(path.display().to_string())
    } else {
        None
    }
}

/// 单实例：已经有窗口就把它叫到前面；互斥体异常时放行，绝不让「残留互斥体」导致双击打不开
enum Instance {
    First(HANDLE),
    Running,
    Unavailable,
}

fn acquire_single() -> Instance {
    unsafe {
        match CreateMutexW(None, false, w!("Local\\Rainy75V2Driver_SingleInstance")) {
            Ok(h) => {
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let _ = CloseHandle(h);
                    Instance::Running
                } else {
                    Instance::First(h)
                }
            }
            Err(_) => Instance::Unavailable,
        }
    }
}

/// 唤起已有窗口；找不到（旧实例已退或还没就绪）返回 false，调用方继续正常启动
fn activate_existing() -> bool {
    unsafe {
        for _ in 0..30 {
            if let Ok(hwnd) = FindWindowW(w!("Rainy75V2DriverWnd"), None) {
                if !hwnd.0.is_null() {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(hwnd);
                    return true;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        false
    }
}

/// 启动阶段编号：看门狗据此告诉用户卡在哪一步
static STAGE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const STAGES: [&str; 7] = [
    "进程启动",
    "初始化绘图库",
    "注册窗口类",
    "创建主窗口",
    "显示窗口",
    "连接键盘",
    "加载界面数据",
];

fn set_stage(n: usize) {
    STAGE.store(n, std::sync::atomic::Ordering::Relaxed);
    crate::diag::log(&format!("阶段：{}", STAGES[n.min(STAGES.len() - 1)]));
}

/// 启动看门狗：20 秒内主窗口还没显示，就弹窗说明卡在哪一步，而不是让用户对着「双击没反应」猜
fn spawn_watchdog() {
    std::thread::spawn(|| {
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if SHOWN.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
        }
        let i = STAGE.load(std::sync::atomic::Ordering::Relaxed).min(STAGES.len() - 1);
        fatal(&format!(
            "启动超时：程序在「{}」这一步停住了 20 秒以上。\n\n请把这个日志文件发给我：\n{}\n\n也可以先试安全模式：命令行运行 Rainy75V2Driver.exe --safe",
            STAGES[i],
            crate::diag::log_path().display()
        ));
    });
}

/// 启动 GUI（阻塞到窗口关闭）。`demo` = 演示数据模式；`safe` = 安全模式（不连键盘、不装键盘监听）
pub fn run(demo: bool, safe: bool) -> i32 {
    crate::diag::log(&format!("run: demo={demo} safe={safe}"));
    set_stage(0);
    spawn_watchdog();
    match acquire_single() {
        Instance::Running => {
            if activate_existing() {
                crate::diag::log("已有实例在运行，已唤起它的窗口，本次退出");
                return 0;
            }
            crate::diag::log("单实例信号在，但找不到窗口（旧实例可能已崩），继续启动新窗口");
        }
        Instance::Unavailable => crate::diag::log("创建单实例互斥体失败，放行本次启动"),
        Instance::First(_h) => {}
    }
    set_stage(1);
    unsafe {
        if !gfx::init() {
            fatal("初始化绘图库（GDI+）失败，程序无法绘制界面。");
            return 1;
        }
        crate::diag::log("gfx 初始化完成");
        let level = crate::dpi::set_awareness();
        crate::diag::log(&format!("DPI 感知：{}", level));

        let hmodule = match GetModuleHandleW(None) {
            Ok(h) => h,
            Err(_) => {
                fatal("取不到程序模块句柄（GetModuleHandle 失败）。");
                return 1;
            }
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
            fatal("注册窗口类失败（RegisterClass 返回 0）。");
            return 1;
        }
        crate::diag::log("窗口类注册完成");
        set_stage(2);

        let dpi_u32 = crate::dpi::system_dpi().max(96);
        let dpi = dpi_u32 as f32 / 96.0;
        let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
        let exstyle = WS_EX_APPWINDOW;
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: (LOGICAL_W * dpi) as i32,
            bottom: (LOGICAL_H * dpi) as i32,
        };
        crate::dpi::adjust_window_rect(&mut rc, style, false, exstyle, dpi_u32);
        let (ww, wh) = (rc.right - rc.left, rc.bottom - rc.top);
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let x = ((sw - ww) / 2).max(0);
        let y = ((sh - wh) / 2).max(0);

        let state = Box::new(AppState {
            ui: if demo { Ui::demo() } else { Ui::new_safe(safe) },
            safe,
            dpi,
            arrow,
            hand,
            ibeam,
            buf_dc: HDC::default(),
            buf_bmp: HBITMAP::default(),
            old_bmp: HGDIOBJ::default(),
            buf_w: 0,
            buf_h: 0,
            dirty: None,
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
                fatal("创建主窗口失败（CreateWindowEx 出错）。");
                return 1;
            }
        };
        crate::diag::log("主窗口创建完成");
        set_stage(3);
        // 创建后拿到实际 DPI（可能不同于系统 DPI）
        let real = crate::dpi::window_dpi(hwnd);
        if real >= 48 {
            (*ptr).dpi = real as f32 / 96.0;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);
        SHOWN.store(true, std::sync::atomic::Ordering::Relaxed);
        set_stage(4);
        crate::diag::log(&format!("窗口已显示 dpi={:.2}", (*ptr).dpi));
        if safe {
            crate::diag::log("安全模式：跳过键盘监听与自动连接");
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        msg.wParam.0 as i32
    }
}
