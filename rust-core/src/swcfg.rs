//! Desktop-level software settings persisted separately from keyboard state.
//! Stored as plain key=value lines in `%LOCALAPPDATA%\Rainy75Driver\software.cfg`.

use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwCfg {
    /// Register the executable under HKCU Run so it starts with Windows.
    pub autostart: bool,
    /// Start without showing the main window (only the tray icon is visible).
    pub start_minimized: bool,
    /// Closing the main window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    /// Restore the previous window position / size / maximized state on launch.
    pub remember_window: bool,
    /// Last visited page (0..8), restored on the next launch for quicker access.
    pub last_page: u8,
}

impl Default for SwCfg {
    fn default() -> Self {
        SwCfg {
            autostart: false,
            start_minimized: false,
            close_to_tray: true,
            remember_window: true,
            last_page: 0,
        }
    }
}

pub fn config_dir() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))
        })?;
    Some(base.join("Rainy75Driver"))
}

fn cfg_path() -> Option<PathBuf> {
    Some(config_dir()?.join("software.cfg"))
}

fn parse_bool(v: &str) -> bool {
    matches!(v.trim(), "1" | "true" | "yes" | "on")
}

/// Parses the persisted key=value text. Unknown or malformed values fall back
/// to defaults so a damaged file can never prevent the app from starting.
pub fn parse_cfg(s: &str) -> SwCfg {
    let mut cfg = SwCfg::default();
    for line in s.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        match k.trim() {
            "autostart" => cfg.autostart = parse_bool(v),
            "start_minimized" => cfg.start_minimized = parse_bool(v),
            "close_to_tray" => cfg.close_to_tray = parse_bool(v),
            "remember_window" => cfg.remember_window = parse_bool(v),
            "last_page" => cfg.last_page = v.trim().parse::<u8>().unwrap_or(0).min(7),
            _ => {}
        }
    }
    cfg
}

pub fn format_cfg(cfg: &SwCfg) -> String {
    format!(
        "autostart={}\nstart_minimized={}\nclose_to_tray={}\nremember_window={}\nlast_page={}\n",
        if cfg.autostart { 1 } else { 0 },
        if cfg.start_minimized { 1 } else { 0 },
        if cfg.close_to_tray { 1 } else { 0 },
        if cfg.remember_window { 1 } else { 0 },
        cfg.last_page.min(7),
    )
}

pub fn load() -> SwCfg {
    let Some(path) = cfg_path() else { return SwCfg::default() };
    let Ok(s) = std::fs::read_to_string(path) else { return SwCfg::default() };
    parse_cfg(&s)
}

pub fn save(cfg: &SwCfg) {
    let Some(path) = cfg_path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let text = format_cfg(cfg);
    let tmp = path.with_extension("cfg.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cfg_roundtrip_keeps_all_preferences() {
        let mut c = SwCfg::default();
        c.autostart = true;
        c.start_minimized = true;
        c.close_to_tray = false;
        c.remember_window = false;
        c.last_page = 6;
        let back = parse_cfg(&format_cfg(&c));
        assert_eq!(back, c);
    }

    #[test]
    fn malformed_cfg_falls_back_to_safe_defaults() {
        let c = parse_cfg("last_page=250\nautostart=maybe\nbroken line\n");
        assert_eq!(c.last_page, 7);
        assert!(!c.autostart);
        assert!(c.close_to_tray);
        assert!(c.remember_window);
    }
}
