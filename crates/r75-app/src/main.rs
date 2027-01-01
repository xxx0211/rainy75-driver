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

#![cfg_attr(all(windows, not(any(feature = "console", feature = "diag"))), windows_subsystem = "windows")]

#[cfg(windows)]
mod capture;
mod audio;
mod diag;
#[cfg(windows)]
mod dpi;
mod dialog;
mod input;
#[cfg(windows)]
mod light_stream;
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
    #[cfg(feature = "diag")]
    {
        diag::set_console_mirror(true);
        println!("==== 雨 75 V2 驱动 · 诊断版 v{} ====", env!("CARGO_PKG_VERSION"));
        println!("启动每一步都会打印在这里，同时写入日志：");
        println!("  {}", diag::log_path().display());
        println!("窗口关闭后程序会停住等回车，方便复制输出。\n");
    }
    diag::log(&format!("==== 启动 v{} args={:?} ====", env!("CARGO_PKG_VERSION"), args));
    diag::log(&format!(
        "exe={} cwd={}",
        std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "?".into()),
        std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_else(|_| "?".into()),
    ));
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
    // 跑在临时目录（压缩包预览里直接双击）是最常见的「打不开」之一：旁边没有别的文件、日志也写不进
    if !demo && !safe {
        if let Some(p) = win32::running_from_temp() {
            diag::log(&format!("检测到从临时目录运行：{p}"));
            let go = win32::confirm_yes_no(&format!(
                "这个程序现在是从临时目录运行的：\n{p}\n\n压缩包预览窗口里直接双击就会这样 —— 旁边缺文件、退出就被删掉，很容易启动失败。\n\n建议：右键压缩包 →「全部解压缩」到一个本地目录（例如 D:\\Rainy75V2Driver），再进那个目录双击。\n\n仍然要继续运行吗？（选「否」退出，先解压）"
            ));
            if !go {
                diag::log("用户选择先解压，退出");
                std::process::exit(0);
            }
        }
    }
    let code = win32::run(demo, safe);
    #[cfg(feature = "diag")]
    {
        pause_console();
    }
    std::process::exit(code);
}

/// 诊断版退出前停住，让用户能看清 / 复制命令行输出
#[cfg(all(windows, feature = "diag"))]
fn pause_console() {
    use std::io::Write;
    println!("\n程序已退出。按回车关闭这个窗口（先复制上面的输出发我）。");
    let _ = std::io::stdout().flush();
    let mut s = String::new();
    let _ = std::io::stdin().read_line(&mut s);
}

#[cfg(not(windows))]
fn main() {
    println!("雨 75 V2 驱动仅支持 Windows 10/11（Win32 + GDI+ 原生界面）；协议与命令行工具 r75ctl 可跨平台使用。");
}
