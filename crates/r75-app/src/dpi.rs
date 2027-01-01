//! DPI 相关 API 的运行期装载。
//!
//! 为什么要绕这一层：`SetProcessDpiAwarenessContext` 是 Windows 10 **1703** 才加入 user32 的导出，
//! `GetDpiForSystem` / `GetDpiForWindow` / `AdjustWindowRectExForDpi` 是 **1607** 才有的。
//! 如果直接静态调用，在老一点的 Win10 上加载器会拒绝启动，表现就是「双击完全没反应、也不留日志」。
//! 所以这 4 个入口全部在运行期 `GetProcAddress` 取，取不到就逐级回退：
//!
//! | 能力 | 首选 | 回退 |
//! | --- | --- | --- |
//! | DPI 感知 | `SetProcessDpiAwarenessContext(PerMonitorV2)` (1703+) | shcore `SetProcessDpiAwareness`(PerMonitor) → `SetProcessDPIAware`(System) |
//! | 系统 DPI | `GetDpiForSystem` (1607+) | GDI `GetDeviceCaps(LOGPIXELSX)` |
//! | 窗口 DPI | `GetDpiForWindow` (1607+) | 系统 DPI |
//! | 窗口外框 | `AdjustWindowRectExForDpi` (1607+) | `AdjustWindowRectEx` |
//!
//! 导入表里因此只剩下 Vista 时代就有的 user32 函数。

use std::ffi::c_void;

use windows::core::{s, w, PCSTR, PCWSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, LOGPIXELSX};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::{AdjustWindowRectEx, SetProcessDPIAware, WINDOW_EX_STYLE, WINDOW_STYLE};

type FnSetCtx = unsafe extern "system" fn(i32) -> i32;
type FnSetAwareness = unsafe extern "system" fn(u32) -> i32;
type FnGetDpiForSystem = unsafe extern "system" fn() -> u32;
type FnGetDpiForWindow = unsafe extern "system" fn(HWND) -> u32;
type FnAdjust = unsafe extern "system" fn(*mut RECT, u32, i32, u32, u32) -> i32;

fn proc_in(dll: PCWSTR, name: PCSTR) -> *const c_void {
    unsafe {
        if let Ok(m) = LoadLibraryW(dll) {
            if let Some(f) = GetProcAddress(m, name) {
                return f as *const c_void;
            }
        }
        if let Ok(m) = GetModuleHandleW(dll) {
            if let Some(f) = GetProcAddress(m, name) {
                return f as *const c_void;
            }
        }
        std::ptr::null()
    }
}

fn proc_user32<T>(name: PCSTR) -> Option<T> {
    let p = proc_in(w!("user32.dll"), name);
    if p.is_null() {
        None
    } else {
        Some(unsafe { std::mem::transmute_copy::<*const c_void, T>(&p) })
    }
}

fn proc_shcore<T>(name: PCSTR) -> Option<T> {
    let p = proc_in(w!("shcore.dll"), name);
    if p.is_null() {
        None
    } else {
        Some(unsafe { std::mem::transmute_copy::<*const c_void, T>(&p) })
    }
}

/// DPI 感知的入口可用性（`--compat` 与日志用）
pub struct Caps {
    pub ctx: bool,
    pub awareness_shcore: bool,
    pub get_sys: bool,
    pub get_win: bool,
    pub adjust: bool,
}

pub fn caps() -> Caps {
    Caps {
        ctx: proc_user32::<FnSetCtx>(s!("SetProcessDpiAwarenessContext")).is_some(),
        awareness_shcore: proc_shcore::<FnSetAwareness>(s!("SetProcessDpiAwareness")).is_some(),
        get_sys: proc_user32::<FnGetDpiForSystem>(s!("GetDpiForSystem")).is_some(),
        get_win: proc_user32::<FnGetDpiForWindow>(s!("GetDpiForWindow")).is_some(),
        adjust: proc_user32::<FnAdjust>(s!("AdjustWindowRectExForDpi")).is_some(),
    }
}

/// 设置进程 DPI 感知，返回实际生效的层级名
pub fn set_awareness() -> &'static str {
    // 排查开关：RAINY75_DPI_LEGACY=1 强制只走最老的 SetProcessDPIAware（怀疑 DPI 相关问题时对比用）
    if std::env::var("RAINY75_DPI_LEGACY").map(|v| v.trim() == "1").unwrap_or(false) {
        unsafe {
            let _ = SetProcessDPIAware();
        }
        return "System（RAINY75_DPI_LEGACY 强制）";
    }
    unsafe {
        if let Some(f) = proc_user32::<FnSetCtx>(s!("SetProcessDpiAwarenessContext")) {
            if f(-4) != 0 {
                return "PerMonitorV2";
            }
        }
        if let Some(f) = proc_shcore::<FnSetAwareness>(s!("SetProcessDpiAwareness")) {
            if f(2) == 0 {
                return "PerMonitor";
            }
        }
        let _ = SetProcessDPIAware();
        "System"
    }
}

fn device_dpi() -> u32 {
    unsafe {
        let dc = GetDC(None);
        let v = GetDeviceCaps(Some(dc), LOGPIXELSX) as u32;
        ReleaseDC(None, dc);
        if v >= 48 {
            v
        } else {
            96
        }
    }
}

pub fn system_dpi() -> u32 {
    if let Some(f) = proc_user32::<FnGetDpiForSystem>(s!("GetDpiForSystem")) {
        let v = unsafe { f() };
        if v >= 48 {
            return v;
        }
    }
    device_dpi()
}

pub fn window_dpi(hwnd: HWND) -> u32 {
    if let Some(f) = proc_user32::<FnGetDpiForWindow>(s!("GetDpiForWindow")) {
        let v = unsafe { f(hwnd) };
        if v >= 48 {
            return v;
        }
    }
    system_dpi()
}

pub fn adjust_window_rect(rc: &mut RECT, style: WINDOW_STYLE, menu: bool, exstyle: WINDOW_EX_STYLE, dpi: u32) {
    if let Some(f) = proc_user32::<FnAdjust>(s!("AdjustWindowRectExForDpi")) {
        if unsafe { f(rc, style.0, menu as i32, exstyle.0, dpi) } != 0 {
            return;
        }
    }
    unsafe {
        let _ = AdjustWindowRectEx(rc, style, menu, exstyle);
    }
}

/// `--compat` 单行摘要：系统版本 + 各入口可用性 + 实际生效的 DPI + 日志路径
pub fn compat_text() -> String {
    let c = caps();
    format!(
        "系统 {} · user32.SetProcessDpiAwarenessContext={} shcore.SetProcessDpiAwareness={} GetDpiForSystem={} GetDpiForWindow={} AdjustWindowRectExForDpi={} · 系统 DPI={} · 日志 {}",
        os_version(),
        c.ctx,
        c.awareness_shcore,
        c.get_sys,
        c.get_win,
        c.adjust,
        system_dpi(),
        crate::diag::log_path().display()
    )
}

/// 系统版本（RtlGetVersion，比 GetVersionExW 可靠，不受兼容性清单影响）
pub fn os_version() -> String {
    #[repr(C)]
    struct OsVersionInfoW {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        csd: [u16; 128],
    }
    type FnRtlGetVersion = unsafe extern "system" fn(*mut OsVersionInfoW) -> i32;
    unsafe {
        let p = proc_in(w!("ntdll.dll"), s!("RtlGetVersion"));
        if p.is_null() {
            return "未知".to_string();
        }
        let f: FnRtlGetVersion = std::mem::transmute(p);
        let mut v = OsVersionInfoW {
            size: std::mem::size_of::<OsVersionInfoW>() as u32,
            major: 0,
            minor: 0,
            build: 0,
            platform: 0,
            csd: [0; 128],
        };
        if f(&mut v) == 0 {
            let name = if v.major >= 11 || (v.major == 10 && v.build >= 22000) {
                "Windows 11"
            } else if v.major == 10 {
                "Windows 10"
            } else if v.major == 6 {
                "Windows 8/8.1"
            } else {
                "更旧的 Windows"
            };
            format!("{name} {}.{}.{}", v.major, v.minor, v.build)
        } else {
            "未知".to_string()
        }
    }
}
