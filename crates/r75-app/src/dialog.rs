//! 原生「打开文件」对话框（屏幕素材用），不调用任何浏览器或第三方 UI。

/// 选一个素材文件；取消返回 None
#[cfg(windows)]
pub fn pick_screen_asset(title: &str) -> Option<std::path::PathBuf> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW};

    let mut buf = [0u16; 1024];
    let filter: Vec<u16> = "屏幕素材 (*.gif;*.bin;*.png)\0*.gif;*.bin;*.png\0所有文件\0*.*\0\0".encode_utf16().collect();
    let title_w: Vec<u16> = format!("{title}\0").encode_utf16().collect();
    let mut ofn = OPENFILENAMEW::default();
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.lpstrFilter = PCWSTR(filter.as_ptr());
    ofn.lpstrFile = windows::core::PWSTR(buf.as_mut_ptr());
    ofn.nMaxFile = buf.len() as u32;
    ofn.lpstrTitle = PCWSTR(title_w.as_ptr());
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if !ok.as_bool() {
        return None;
    }
    let len = buf.iter().position(|c| *c == 0).unwrap_or(0);
    let s = String::from_utf16_lossy(&buf[..len]);
    Some(std::path::PathBuf::from(s))
}

#[cfg(not(windows))]
pub fn pick_screen_asset(_title: &str) -> Option<std::path::PathBuf> {
    None
}
