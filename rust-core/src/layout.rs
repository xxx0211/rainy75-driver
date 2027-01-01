//! Authoritative 75% ANSI geometry and key/light index tables, extracted from
//! the official Rainy75 V2 descriptor (`name,x,y,w,h,defaultCode,keyIndex,lightIndex`).

#[derive(Clone, Copy)]
pub struct KeyDef {
    pub name: &'static str,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Firmware key-map slot (0..83).
    pub index: u8,
    /// LED slot (0..81, 46 is the Caps indicator and is skipped).
    pub light: u8,
}

pub const TITLE: &str = "Rainy75 V2";
pub const FIRMWARE_KEYS: usize = 84;
pub const PHYS_KEYS: usize = 81;
pub const LIGHTS: usize = 82;
pub const LAYERS: usize = 6;
pub const KEY_ROWS: usize = 6;
pub const KEY_COLS: f32 = 16.0;
pub const ROW_PITCH: f32 = 1.25;

/// Empty slot marker used by the firmware key map.
pub const KEY_NONE: u16 = 1000;

macro_rules! k {
    ($name:literal, $x:expr, $y:expr, $w:expr, $h:expr, $idx:expr, $light:expr) => {
        KeyDef { name: $name, x: $x, y: $y, w: $w, h: $h, index: $idx, light: $light }
    };
}

pub const KEYS: [KeyDef; PHYS_KEYS] = [
    k!("Esc", 0.0, 0.0, 1.0, 1.0, 0, 0),
    k!("F1", 1.25, 0.0, 1.0, 1.0, 1, 1),
    k!("F2", 2.25, 0.0, 1.0, 1.0, 2, 2),
    k!("F3", 3.25, 0.0, 1.0, 1.0, 3, 3),
    k!("F4", 4.25, 0.0, 1.0, 1.0, 4, 4),
    k!("F5", 5.5, 0.0, 1.0, 1.0, 5, 5),
    k!("F6", 6.5, 0.0, 1.0, 1.0, 6, 6),
    k!("F7", 7.5, 0.0, 1.0, 1.0, 7, 7),
    k!("F8", 8.5, 0.0, 1.0, 1.0, 8, 8),
    k!("F9", 9.75, 0.0, 1.0, 1.0, 9, 9),
    k!("F10", 10.75, 0.0, 1.0, 1.0, 10, 10),
    k!("F11", 11.75, 0.0, 1.0, 1.0, 11, 11),
    k!("F12", 12.75, 0.0, 1.0, 1.0, 12, 12),
    k!("Home", 14.0, 0.0, 1.0, 1.0, 13, 13),
    k!("End", 15.0, 0.0, 1.0, 1.0, 14, 14),
    k!("~", 0.0, 1.25, 1.0, 1.0, 15, 15),
    k!("1", 1.0, 1.25, 1.0, 1.0, 16, 16),
    k!("2", 2.0, 1.25, 1.0, 1.0, 17, 17),
    k!("3", 3.0, 1.25, 1.0, 1.0, 18, 18),
    k!("4", 4.0, 1.25, 1.0, 1.0, 19, 19),
    k!("5", 5.0, 1.25, 1.0, 1.0, 20, 20),
    k!("6", 6.0, 1.25, 1.0, 1.0, 21, 21),
    k!("7", 7.0, 1.25, 1.0, 1.0, 22, 22),
    k!("8", 8.0, 1.25, 1.0, 1.0, 23, 23),
    k!("9", 9.0, 1.25, 1.0, 1.0, 24, 24),
    k!("0", 10.0, 1.25, 1.0, 1.0, 25, 25),
    k!("-", 11.0, 1.25, 1.0, 1.0, 26, 26),
    k!("+", 12.0, 1.25, 1.0, 1.0, 27, 27),
    k!("Backspace", 13.0, 1.25, 2.0, 1.0, 28, 28),
    k!("Delete", 15.0, 1.25, 1.0, 1.0, 29, 29),
    k!("Tab", 0.0, 2.25, 1.5, 1.0, 30, 30),
    k!("Q", 1.5, 2.25, 1.0, 1.0, 31, 31),
    k!("W", 2.5, 2.25, 1.0, 1.0, 32, 32),
    k!("E", 3.5, 2.25, 1.0, 1.0, 33, 33),
    k!("R", 4.5, 2.25, 1.0, 1.0, 34, 34),
    k!("T", 5.5, 2.25, 1.0, 1.0, 35, 35),
    k!("Y", 6.5, 2.25, 1.0, 1.0, 36, 36),
    k!("U", 7.5, 2.25, 1.0, 1.0, 37, 37),
    k!("I", 8.5, 2.25, 1.0, 1.0, 38, 38),
    k!("O", 9.5, 2.25, 1.0, 1.0, 39, 39),
    k!("P", 10.5, 2.25, 1.0, 1.0, 40, 40),
    k!("[", 11.5, 2.25, 1.0, 1.0, 41, 41),
    k!("]", 12.5, 2.25, 1.0, 1.0, 42, 42),
    k!("\\", 13.5, 2.25, 1.5, 1.0, 43, 43),
    k!("PgUp", 15.0, 2.25, 1.0, 1.0, 44, 44),
    k!("Caps", 0.0, 3.25, 1.75, 1.0, 45, 45),
    k!("A", 1.75, 3.25, 1.0, 1.0, 46, 47),
    k!("S", 2.75, 3.25, 1.0, 1.0, 47, 48),
    k!("D", 3.75, 3.25, 1.0, 1.0, 48, 49),
    k!("F", 4.75, 3.25, 1.0, 1.0, 49, 50),
    k!("G", 5.75, 3.25, 1.0, 1.0, 50, 51),
    k!("H", 6.75, 3.25, 1.0, 1.0, 51, 52),
    k!("J", 7.75, 3.25, 1.0, 1.0, 52, 53),
    k!("K", 8.75, 3.25, 1.0, 1.0, 53, 54),
    k!("L", 9.75, 3.25, 1.0, 1.0, 54, 55),
    k!(";", 10.75, 3.25, 1.0, 1.0, 55, 56),
    k!("'", 11.75, 3.25, 1.0, 1.0, 56, 57),
    k!("Enter", 12.75, 3.25, 2.25, 1.0, 57, 58),
    k!("PgDn", 15.0, 3.25, 1.0, 1.0, 58, 59),
    k!("L-Shift", 0.0, 4.25, 2.25, 1.0, 59, 60),
    k!("Z", 2.25, 4.25, 1.0, 1.0, 60, 61),
    k!("X", 3.25, 4.25, 1.0, 1.0, 61, 62),
    k!("C", 4.25, 4.25, 1.0, 1.0, 62, 63),
    k!("V", 5.25, 4.25, 1.0, 1.0, 63, 64),
    k!("B", 6.25, 4.25, 1.0, 1.0, 64, 65),
    k!("N", 7.25, 4.25, 1.0, 1.0, 65, 66),
    k!("M", 8.25, 4.25, 1.0, 1.0, 66, 67),
    k!("<", 9.25, 4.25, 1.0, 1.0, 67, 68),
    k!(">", 10.25, 4.25, 1.0, 1.0, 68, 69),
    k!("?", 11.25, 4.25, 1.0, 1.0, 69, 70),
    k!("R-Shift", 12.25, 4.25, 1.75, 1.0, 70, 71),
    k!("↑", 14.0, 4.25, 1.0, 1.0, 71, 72),
    k!("L-Ctrl", 0.0, 5.25, 1.25, 1.0, 72, 73),
    k!("L-Win", 1.25, 5.25, 1.25, 1.0, 73, 74),
    k!("L-Alt", 2.5, 5.25, 1.25, 1.0, 74, 75),
    k!("Space", 3.75, 5.25, 6.25, 1.0, 75, 76),
    k!("Fn", 10.0, 5.25, 1.25, 1.0, 76, 77),
    k!("R-Ctrl", 11.25, 5.25, 1.25, 1.0, 77, 78),
    k!("←", 13.0, 5.25, 1.0, 1.0, 78, 79),
    k!("↓", 14.0, 5.25, 1.0, 1.0, 79, 80),
    k!("→", 15.0, 5.25, 1.0, 1.0, 80, 81),
];

pub fn key_by_index(idx: usize) -> Option<&'static KeyDef> {
    KEYS.iter().find(|k| k.index as usize == idx)
}

pub fn key_by_light(light: usize) -> Option<&'static KeyDef> {
    KEYS.iter().find(|k| k.light as usize == light)
}

/// Display label for a key cap (the descriptor uses ASCII aliases for shifted keys).
pub fn cap_label(name: &str) -> &str {
    match name {
        "+" => "=",
        "~" => "`",
        "<" => ",",
        ">" => ".",
        "?" => "/",
        "\\" => "\\",
        "Backspace" => "退格",
        "Delete" => "Del",
        "Space" => "空格",
        o => o,
    }
}

/// Human readable name for a WOB firmware keycode (HID usages plus their
/// modifier / Fn / knob extensions).
pub fn keycode_name(code: i32) -> String {
    match code {
        -8 => return "左Ctrl".into(),
        -7 => return "左Shift".into(),
        -6 => return "左Alt".into(),
        -5 => return "左Win".into(),
        -4 => return "右Ctrl".into(),
        -3 => return "右Shift".into(),
        -2 => return "右Alt".into(),
        -1 => return "右Win".into(),
        0 => return "禁用".into(),
        4..=29 => return ((b'A' + (code - 4) as u8) as char).to_string(),
        30..=39 => {
            return if code == 39 {
                "0".into()
            } else {
                ((b'1' + (code - 30) as u8) as char).to_string()
            }
        }
        40 => return "Enter".into(),
        41 => return "Esc".into(),
        42 => return "退格".into(),
        43 => return "Tab".into(),
        44 => return "空格".into(),
        45 => return "-".into(),
        46 => return "=".into(),
        47 => return "[".into(),
        48 => return "]".into(),
        49 => return "\\".into(),
        51 => return ";".into(),
        52 => return "'".into(),
        53 => return "`".into(),
        54 => return ",".into(),
        55 => return ".".into(),
        56 => return "/".into(),
        57 => return "Caps".into(),
        58..=69 => return format!("F{}", code - 57),
        70 => return "PrtSc".into(),
        71 => return "ScrLk".into(),
        72 => return "Pause".into(),
        73 => return "Ins".into(),
        74 => return "Home".into(),
        75 => return "PgUp".into(),
        76 => return "Del".into(),
        77 => return "End".into(),
        78 => return "PgDn".into(),
        79 => return "→".into(),
        80 => return "←".into(),
        81 => return "↓".into(),
        82 => return "↑".into(),
        83 => return "NumLk".into(),
        84 => return "小键盘 /".into(),
        85 => return "小键盘 *".into(),
        86 => return "小键盘 -".into(),
        87 => return "小键盘 +".into(),
        88 => return "小键盘 Enter".into(),
        89..=97 => return format!("小键盘 {}", code - 88),
        98 => return "小键盘 0".into(),
        99 => return "小键盘 .".into(),
        101 => return "Menu".into(),
        201 => return "旋钮按下".into(),
        202 => return "旋钮右转".into(),
        203 => return "旋钮左转".into(),
        401 => return "Fn".into(),
        1000 => return "未分配".into(),
        _ => {}
    }
    format!("键码 {}", code)
}

/// Short label used inside a key cap.
pub fn key_label(code: i32) -> String {
    match code {
        -8 => "Ctrl".into(),
        -7 => "Shift".into(),
        -6 => "Alt".into(),
        -5 => "Win".into(),
        -4 => "RCtrl".into(),
        -3 => "RShift".into(),
        -2 => "RAlt".into(),
        -1 => "RWin".into(),
        0 => "·".into(),
        401 => "Fn".into(),
        c => keycode_name(c),
    }
}

/// Factory key map (84 slots, matching the official descriptor order).
pub const DEFAULT_CODES: [i32; FIRMWARE_KEYS] = [
    41, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 74, 77, 53, 30, 31, 32, 33, 34, 35, 36, 37,
    38, 39, 45, 46, 42, 76, 43, 20, 26, 8, 21, 23, 28, 24, 12, 18, 19, 47, 48, 49, 75, 57, 4, 22, 7,
    9, 10, 11, 13, 14, 15, 51, 52, 40, 78, -7, 29, 27, 6, 25, 5, 17, 16, 54, 55, 56, -3, 82, -8,
    -5, -6, 44, 401, -4, 80, 81, 79, 203, 201, 202,
];

pub fn default_code(idx: usize) -> i32 {
    DEFAULT_CODES.get(idx).copied().unwrap_or(0)
}

/// All assignable keycodes offered by the key picker (HID usages the firmware accepts).
pub const PICK_CODES: &[i32] = &[
    -8, -7, -6, -5, -4, -3, -2, -1, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20,
    21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44,
    45, 46, 47, 48, 49, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69,
    74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97,
    98, 99, 101, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 118, 401, 0,
];
