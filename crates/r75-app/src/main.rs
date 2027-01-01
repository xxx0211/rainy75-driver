//! 雨 75 V2 原生驱动（Windows）。
//!
//! 用法：
//!   Rainy75V2Driver.exe                 打开图形界面
//!   Rainy75V2Driver.exe --demo          演示数据模式（不连接键盘，用于验收交互）
//!   Rainy75V2Driver.exe --preview DIR   无窗口渲染预览 PNG 到 DIR
//!   Rainy75V2Driver.exe --version       打印版本
//!   Rainy75V2Driver.exe --selftest      跑一遍稳定性自检（不接键盘也能跑）
//!   Rainy75V2Driver.exe --safe          安全模式（不连键盘、不装键盘监听，只起界面）
//!   Rainy75V2Driver.exe --log           打印日志文件路径

#![cfg_attr(all(windows, not(feature = "console")), windows_subsystem = "windows")]

#[cfg(windows)]
mod capture;
mod audio;
mod diag;
#[cfg(windows)]
mod dpi;
mod dialog;
mod input;
#[cfg(windows)]
mod selftest;
mod gfx;
#[cfg(windows)]
mod preview;
#[cfg(windows)]
mod theme;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod win32;

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    diag::log(&format!("==== 启动 v{} args={:?} ====", env!("CARGO_PKG_VERSION"), args));
    if args.iter().any(|a| a == "--compat") {
        println!("雨 75 V2 驱动 v{}", env!("CARGO_PKG_VERSION"));
        println!("{}", dpi::compat_text());
        return;
    }
    if args.iter().any(|a| a == "--log" || a == "--logpath") {
        println!("日志：{}", diag::log_path().display());
        return;
    }
    // 任何 panic 都写日志并弹窗，不再静默退出（Windows 下没有控制台，看起来就是「打不开」）
    std::panic::set_hook(Box::new(|info| {
        let path = diag::log_path();
        diag::log(&format!("panic: {info}"));
        win32::fatal(&format!("Rainy 75 V2 驱动启动失败：\n\n{info}\n\n日志：{}", path.display()));
    }));
    if let Some(pos) = args.iter().position(|a| a == "--preview") {
        let dir = args.get(pos + 1).cloned().unwrap_or_else(|| "preview".to_string());
        if let Err(e) = preview::render_previews(std::path::Path::new(&dir)) {
            eprintln!("预览生成失败：{e}");
            std::process::exit(1);
        }
        return;
    }
    if args.iter().any(|a| a == "--selftest") {
        std::process::exit(selftest::run());
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("雨 75 V2 驱动 v{}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let demo = args.iter().any(|a| a == "--demo");
    let safe = args.iter().any(|a| a == "--safe");
    std::process::exit(win32::run(demo, safe));
}

#[cfg(not(windows))]
fn main() {
    println!("雨 75 V2 驱动仅支持 Windows 10/11（Win32 + GDI+ 原生界面）；协议与命令行工具 r75ctl 可跨平台使用。");
}
