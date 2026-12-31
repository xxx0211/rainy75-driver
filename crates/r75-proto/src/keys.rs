//! 键位布局与键码表（逆向自官方驱动的 `RAINYRT_BOARD_GEOMETRY` / `KEYS` / 键码分组表）。
//!
//! 雨 75 V2 是 75% 配列：81 颗物理键 + 3 个旋钮动作槽（按下 / 顺时针 / 逆时针），
//! 键位槽共 84 个（`key_index` 0..=83），灯位共 82 个（0..=81，Caps 与旋钮共用 45/46 号灯）。

/// 键盘画布逻辑尺寸与键距（官方几何参数）
pub const BOARD_WIDTH: f32 = 1160.0;
pub const BOARD_HEIGHT: f32 = 470.0;
pub const KEY_UNIT: f32 = 70.0;
pub const BOARD_INSET: f32 = 16.0;
pub const KEY_GAP: f32 = 6.0;

/// 一颗物理键
#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub name: &'static str,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// 出厂默认键码
    pub default_code: i16,
    /// 键位槽（协议里的 key index）
    pub key_index: usize,
    /// 灯位号
    pub light_index: usize,
}

/// 81 颗物理键
pub static KEYS: [Key; 81] = [
    Key { name: "Esc", x: 0.0, y: 0.0, w: 1.0, h: 1.0, default_code: 41, key_index: 0, light_index: 0 },
    Key { name: "F1", x: 1.25, y: 0.0, w: 1.0, h: 1.0, default_code: 58, key_index: 1, light_index: 1 },
    Key { name: "F2", x: 2.25, y: 0.0, w: 1.0, h: 1.0, default_code: 59, key_index: 2, light_index: 2 },
    Key { name: "F3", x: 3.25, y: 0.0, w: 1.0, h: 1.0, default_code: 60, key_index: 3, light_index: 3 },
    Key { name: "F4", x: 4.25, y: 0.0, w: 1.0, h: 1.0, default_code: 61, key_index: 4, light_index: 4 },
    Key { name: "F5", x: 5.5, y: 0.0, w: 1.0, h: 1.0, default_code: 62, key_index: 5, light_index: 5 },
    Key { name: "F6", x: 6.5, y: 0.0, w: 1.0, h: 1.0, default_code: 63, key_index: 6, light_index: 6 },
    Key { name: "F7", x: 7.5, y: 0.0, w: 1.0, h: 1.0, default_code: 64, key_index: 7, light_index: 7 },
    Key { name: "F8", x: 8.5, y: 0.0, w: 1.0, h: 1.0, default_code: 65, key_index: 8, light_index: 8 },
    Key { name: "F9", x: 9.75, y: 0.0, w: 1.0, h: 1.0, default_code: 66, key_index: 9, light_index: 9 },
    Key { name: "F10", x: 10.75, y: 0.0, w: 1.0, h: 1.0, default_code: 67, key_index: 10, light_index: 10 },
    Key { name: "F11", x: 11.75, y: 0.0, w: 1.0, h: 1.0, default_code: 68, key_index: 11, light_index: 11 },
    Key { name: "F12", x: 12.75, y: 0.0, w: 1.0, h: 1.0, default_code: 69, key_index: 12, light_index: 12 },
    Key { name: "Home", x: 14.0, y: 0.0, w: 1.0, h: 1.0, default_code: 74, key_index: 13, light_index: 13 },
    Key { name: "End", x: 15.0, y: 0.0, w: 1.0, h: 1.0, default_code: 77, key_index: 14, light_index: 14 },
    Key { name: "~", x: 0.0, y: 1.25, w: 1.0, h: 1.0, default_code: 53, key_index: 15, light_index: 15 },
    Key { name: "1", x: 1.0, y: 1.25, w: 1.0, h: 1.0, default_code: 30, key_index: 16, light_index: 16 },
    Key { name: "2", x: 2.0, y: 1.25, w: 1.0, h: 1.0, default_code: 31, key_index: 17, light_index: 17 },
    Key { name: "3", x: 3.0, y: 1.25, w: 1.0, h: 1.0, default_code: 32, key_index: 18, light_index: 18 },
    Key { name: "4", x: 4.0, y: 1.25, w: 1.0, h: 1.0, default_code: 33, key_index: 19, light_index: 19 },
    Key { name: "5", x: 5.0, y: 1.25, w: 1.0, h: 1.0, default_code: 34, key_index: 20, light_index: 20 },
    Key { name: "6", x: 6.0, y: 1.25, w: 1.0, h: 1.0, default_code: 35, key_index: 21, light_index: 21 },
    Key { name: "7", x: 7.0, y: 1.25, w: 1.0, h: 1.0, default_code: 36, key_index: 22, light_index: 22 },
    Key { name: "8", x: 8.0, y: 1.25, w: 1.0, h: 1.0, default_code: 37, key_index: 23, light_index: 23 },
    Key { name: "9", x: 9.0, y: 1.25, w: 1.0, h: 1.0, default_code: 38, key_index: 24, light_index: 24 },
    Key { name: "0", x: 10.0, y: 1.25, w: 1.0, h: 1.0, default_code: 39, key_index: 25, light_index: 25 },
    Key { name: "-", x: 11.0, y: 1.25, w: 1.0, h: 1.0, default_code: 45, key_index: 26, light_index: 26 },
    Key { name: "+", x: 12.0, y: 1.25, w: 1.0, h: 1.0, default_code: 46, key_index: 27, light_index: 27 },
    Key { name: "Backspace", x: 13.0, y: 1.25, w: 2.0, h: 1.0, default_code: 42, key_index: 28, light_index: 28 },
    Key { name: "Delete", x: 15.0, y: 1.25, w: 1.0, h: 1.0, default_code: 76, key_index: 29, light_index: 29 },
    Key { name: "Tab", x: 0.0, y: 2.25, w: 1.5, h: 1.0, default_code: 43, key_index: 30, light_index: 30 },
    Key { name: "Q", x: 1.5, y: 2.25, w: 1.0, h: 1.0, default_code: 20, key_index: 31, light_index: 31 },
    Key { name: "W", x: 2.5, y: 2.25, w: 1.0, h: 1.0, default_code: 26, key_index: 32, light_index: 32 },
    Key { name: "E", x: 3.5, y: 2.25, w: 1.0, h: 1.0, default_code: 8, key_index: 33, light_index: 33 },
    Key { name: "R", x: 4.5, y: 2.25, w: 1.0, h: 1.0, default_code: 21, key_index: 34, light_index: 34 },
    Key { name: "T", x: 5.5, y: 2.25, w: 1.0, h: 1.0, default_code: 23, key_index: 35, light_index: 35 },
    Key { name: "Y", x: 6.5, y: 2.25, w: 1.0, h: 1.0, default_code: 28, key_index: 36, light_index: 36 },
    Key { name: "U", x: 7.5, y: 2.25, w: 1.0, h: 1.0, default_code: 24, key_index: 37, light_index: 37 },
    Key { name: "I", x: 8.5, y: 2.25, w: 1.0, h: 1.0, default_code: 12, key_index: 38, light_index: 38 },
    Key { name: "O", x: 9.5, y: 2.25, w: 1.0, h: 1.0, default_code: 18, key_index: 39, light_index: 39 },
    Key { name: "P", x: 10.5, y: 2.25, w: 1.0, h: 1.0, default_code: 19, key_index: 40, light_index: 40 },
    Key { name: "[", x: 11.5, y: 2.25, w: 1.0, h: 1.0, default_code: 47, key_index: 41, light_index: 41 },
    Key { name: "]", x: 12.5, y: 2.25, w: 1.0, h: 1.0, default_code: 48, key_index: 42, light_index: 42 },
    Key { name: "\\", x: 13.5, y: 2.25, w: 1.5, h: 1.0, default_code: 49, key_index: 43, light_index: 43 },
    Key { name: "PgUp", x: 15.0, y: 2.25, w: 1.0, h: 1.0, default_code: 75, key_index: 44, light_index: 44 },
    Key { name: "Caps", x: 0.0, y: 3.25, w: 1.75, h: 1.0, default_code: 57, key_index: 45, light_index: 45 },
    Key { name: "A", x: 1.75, y: 3.25, w: 1.0, h: 1.0, default_code: 4, key_index: 46, light_index: 47 },
    Key { name: "S", x: 2.75, y: 3.25, w: 1.0, h: 1.0, default_code: 22, key_index: 47, light_index: 48 },
    Key { name: "D", x: 3.75, y: 3.25, w: 1.0, h: 1.0, default_code: 7, key_index: 48, light_index: 49 },
    Key { name: "F", x: 4.75, y: 3.25, w: 1.0, h: 1.0, default_code: 9, key_index: 49, light_index: 50 },
    Key { name: "G", x: 5.75, y: 3.25, w: 1.0, h: 1.0, default_code: 10, key_index: 50, light_index: 51 },
    Key { name: "H", x: 6.75, y: 3.25, w: 1.0, h: 1.0, default_code: 11, key_index: 51, light_index: 52 },
    Key { name: "J", x: 7.75, y: 3.25, w: 1.0, h: 1.0, default_code: 13, key_index: 52, light_index: 53 },
    Key { name: "K", x: 8.75, y: 3.25, w: 1.0, h: 1.0, default_code: 14, key_index: 53, light_index: 54 },
    Key { name: "L", x: 9.75, y: 3.25, w: 1.0, h: 1.0, default_code: 15, key_index: 54, light_index: 55 },
    Key { name: ";", x: 10.75, y: 3.25, w: 1.0, h: 1.0, default_code: 51, key_index: 55, light_index: 56 },
    Key { name: "'", x: 11.75, y: 3.25, w: 1.0, h: 1.0, default_code: 52, key_index: 56, light_index: 57 },
    Key { name: "Enter", x: 12.75, y: 3.25, w: 2.25, h: 1.0, default_code: 40, key_index: 57, light_index: 58 },
    Key { name: "PgDn", x: 15.0, y: 3.25, w: 1.0, h: 1.0, default_code: 78, key_index: 58, light_index: 59 },
    Key { name: "L-Shift", x: 0.0, y: 4.25, w: 2.25, h: 1.0, default_code: -7, key_index: 59, light_index: 60 },
    Key { name: "Z", x: 2.25, y: 4.25, w: 1.0, h: 1.0, default_code: 29, key_index: 60, light_index: 61 },
    Key { name: "X", x: 3.25, y: 4.25, w: 1.0, h: 1.0, default_code: 27, key_index: 61, light_index: 62 },
    Key { name: "C", x: 4.25, y: 4.25, w: 1.0, h: 1.0, default_code: 6, key_index: 62, light_index: 63 },
    Key { name: "V", x: 5.25, y: 4.25, w: 1.0, h: 1.0, default_code: 25, key_index: 63, light_index: 64 },
    Key { name: "B", x: 6.25, y: 4.25, w: 1.0, h: 1.0, default_code: 5, key_index: 64, light_index: 65 },
    Key { name: "N", x: 7.25, y: 4.25, w: 1.0, h: 1.0, default_code: 17, key_index: 65, light_index: 66 },
    Key { name: "M", x: 8.25, y: 4.25, w: 1.0, h: 1.0, default_code: 16, key_index: 66, light_index: 67 },
    Key { name: "<", x: 9.25, y: 4.25, w: 1.0, h: 1.0, default_code: 54, key_index: 67, light_index: 68 },
    Key { name: ">", x: 10.25, y: 4.25, w: 1.0, h: 1.0, default_code: 55, key_index: 68, light_index: 69 },
    Key { name: "?", x: 11.25, y: 4.25, w: 1.0, h: 1.0, default_code: 56, key_index: 69, light_index: 70 },
    Key { name: "R-Shift", x: 12.25, y: 4.25, w: 1.75, h: 1.0, default_code: -3, key_index: 70, light_index: 71 },
    Key { name: "↑", x: 14.0, y: 4.25, w: 1.0, h: 1.0, default_code: 82, key_index: 71, light_index: 72 },
    Key { name: "L-Ctrl", x: 0.0, y: 5.25, w: 1.25, h: 1.0, default_code: -8, key_index: 72, light_index: 73 },
    Key { name: "L-Win", x: 1.25, y: 5.25, w: 1.25, h: 1.0, default_code: -5, key_index: 73, light_index: 74 },
    Key { name: "L-Alt", x: 2.5, y: 5.25, w: 1.25, h: 1.0, default_code: -6, key_index: 74, light_index: 75 },
    Key { name: "Space", x: 3.75, y: 5.25, w: 6.25, h: 1.0, default_code: 44, key_index: 75, light_index: 76 },
    Key { name: "Fn", x: 10.0, y: 5.25, w: 1.25, h: 1.0, default_code: 401, key_index: 76, light_index: 77 },
    Key { name: "R-Ctrl", x: 11.25, y: 5.25, w: 1.25, h: 1.0, default_code: -4, key_index: 77, light_index: 78 },
    Key { name: "←", x: 13.0, y: 5.25, w: 1.0, h: 1.0, default_code: 80, key_index: 78, light_index: 79 },
    Key { name: "↓", x: 14.0, y: 5.25, w: 1.0, h: 1.0, default_code: 81, key_index: 79, light_index: 80 },
    Key { name: "→", x: 15.0, y: 5.25, w: 1.0, h: 1.0, default_code: 79, key_index: 80, light_index: 81 },];

/// 旋钮的三个动作槽（键位槽 81/82/83）
#[derive(Clone, Copy, Debug)]
pub struct KnobSlot {
    pub name: &'static str,
    pub key_index: usize,
}

pub static KNOBS: [KnobSlot; 3] = [
    KnobSlot { name: "旋钮按下", key_index: 81 },
    KnobSlot { name: "旋钮顺时针", key_index: 82 },
    KnobSlot { name: "旋钮逆时针", key_index: 83 },
];

/// 按 key_index 取键名（含旋钮）
pub fn slot_name(key_index: usize) -> &'static str {
    if let Some(k) = KEYS.iter().find(|k| k.key_index == key_index) {
        return k.name;
    }
    KNOBS.iter().find(|k| k.key_index == key_index).map(|k| k.name).unwrap_or("?")
}

/// 按 key_index 取灯位（旋钮无独立灯位，返回 None）
pub fn slot_light(key_index: usize) -> Option<usize> {
    KEYS.iter().find(|k| k.key_index == key_index).map(|k| k.light_index)
}

// —— 键码分组表 ——

/// 一组键码
#[derive(Clone, Copy, Debug)]
pub struct KeyGroup {
    pub name: &'static str,
    pub base: i16,
    pub labels: &'static [&'static str],
}

const ALPHA: &[&str] = &["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z"];
const DIGITS: &[&str] = &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
const F1_12: &[&str] = &["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"];
const F13_24: &[&str] = &["F13", "F14", "F15", "F16", "F17", "F18", "F19", "F20", "F21", "F22", "F23", "F24"];
const MODS: &[&str] = &["L-Ctrl", "L-Shift", "L-Alt", "L-Win", "R-Ctrl", "R-Shift", "R-Alt", "R-Win"];
const BASIC_40: &[&str] = &["Enter", "Esc", "Backspace", "Tab", "Space", "-", "=", "[", "]", "\\"];
const BASIC_51: &[&str] = &[";", "'", "`", ",", ".", "/", "CapsLock"];
const NAV: &[&str] = &["PrintScreen", "ScrollLock", "Pause", "Insert", "Home", "PageUp", "Delete", "End", "PageDown", "→", "←", "↓", "↑"];
const PAD: &[&str] = &["NumLock", "Num /", "Num *", "Num -", "Num +", "Num Enter", "Num 1", "Num 2", "Num 3", "Num 4", "Num 5", "Num 6", "Num 7", "Num 8", "Num 9", "Num 0", "Num ."];
const MEDIA: &[&str] = &["音量 +", "音量 -", "静音", "播放 / 暂停", "停止播放", "上一曲", "下一曲", "计算器", "邮件", "Explorer", "浏览器搜索", "浏览器主页", "浏览器后退", "浏览器停止", "浏览器前进", "浏览器刷新", "浏览器书签", "控制面板", "媒体播放器", "屏幕亮度 +", "屏幕亮度 -", "Mac Launchpad", "Mac Mission Control", "Mac Assistant"];
const MOUSE: &[&str] = &["鼠标左键", "鼠标右键", "鼠标中键", "鼠标侧键 4", "鼠标侧键 5"];
const DEVICE_306: &[&str] = &["Esc / ~", "配置 1", "配置 2", "配置 3", "配置 4", "键灯亮度 +", "键灯亮度 -", "下一灯效", "上一灯效", "键灯开关", "Win 锁", "灯效速度 +", "灯效速度 -"];
const DEVICE_351: &[&str] = &["Win 模式", "Mac 模式", "显示电量", "蓝牙 1", "蓝牙 2", "蓝牙 3", "2.4G 模式", "USB 模式"];
const FN_LAYERS: &[&str] = &["Fn 1", "Fn 2", "Fn 3", "Fn 4", "Fn 5"];
const DEVICE_322: &[&str] = &["键灯颜色切换"];
const DEVICE_339: &[&str] = &["旋钮功能切换"];
const DEVICE_370: &[&str] = &["USB 回报率切换"];
const APP_KEY: &[&str] = &["Application"];
const MENU_KEY: &[&str] = &["Menu"];
const EMPTY_KEY: &[&str] = &["空键"];
const MACRO_STOP: &[&str] = &["中止宏"];

pub static GROUPS: &[KeyGroup] = &[
    KeyGroup { name: "字母", base: 4, labels: ALPHA },
    KeyGroup { name: "数字", base: 30, labels: DIGITS },
    KeyGroup { name: "基础", base: 40, labels: BASIC_40 },
    KeyGroup { name: "功能键", base: 58, labels: F1_12 },
    KeyGroup { name: "导航", base: 70, labels: NAV },
    KeyGroup { name: "小键盘", base: 83, labels: PAD },
    KeyGroup { name: "修饰键", base: -8, labels: MODS },
    KeyGroup { name: "功能键", base: 104, labels: F13_24 },
    KeyGroup { name: "基础", base: 101, labels: APP_KEY },
    KeyGroup { name: "基础", base: 118, labels: MENU_KEY },
    KeyGroup { name: "媒体与系统", base: 201, labels: MEDIA },
    KeyGroup { name: "鼠标", base: 251, labels: MOUSE },
    KeyGroup { name: "设备功能", base: 306, labels: DEVICE_306 },
    KeyGroup { name: "设备功能", base: 322, labels: DEVICE_322 },
    KeyGroup { name: "设备功能", base: 339, labels: DEVICE_339 },
    KeyGroup { name: "设备功能", base: 351, labels: DEVICE_351 },
    KeyGroup { name: "设备功能", base: 370, labels: DEVICE_370 },
    KeyGroup { name: "层功能", base: 401, labels: FN_LAYERS },
    KeyGroup { name: "基础", base: 1000, labels: EMPTY_KEY },
    KeyGroup { name: "宏控制", base: 171, labels: MACRO_STOP },
    KeyGroup { name: "基础", base: 51, labels: BASIC_51 },
];

/// 宏引用键码区间：151..=170 对应宏 1..20
pub const MACRO_CODE_BASE: i16 = 151;
pub const MACRO_SLOTS: usize = 20;

/// 键码 → 显示名
pub fn label(code: i16) -> String {
    if code == 1000 {
        return "空键".to_string();
    }
    if (151..=170).contains(&code) {
        return format!("宏 {}", code - 150);
    }
    for g in GROUPS {
        let idx = code - g.base;
        if idx >= 0 && (idx as usize) < g.labels.len() {
            return g.labels[idx as usize].to_string();
        }
    }
    if code == 0 {
        return "未设置".to_string();
    }
    format!("键码 {code}")
}

/// 是否可以写入到键盘（官方校验的可输出键码集合）
pub fn is_assignable(code: i16) -> bool {
    if code == 1000 || code == 171 {
        return true;
    }
    if (151..=170).contains(&code) {
        return true;
    }
    code != 0 && label(code).starts_with("键码 ") == false
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_count_and_unique() {
        assert_eq!(KEYS.len(), 81);
        let mut idx: Vec<usize> = KEYS.iter().map(|k| k.key_index).collect();
        idx.sort_unstable();
        idx.dedup();
        assert_eq!(idx.len(), 81);
        assert_eq!(idx[0], 0);
        assert_eq!(*idx.last().unwrap(), 80);
        let mut li: Vec<usize> = KEYS.iter().map(|k| k.light_index).collect();
        li.sort_unstable();
        li.dedup();
        assert_eq!(li.len(), 81);
        assert!(!li.contains(&46), "46 号灯留给 Caps 联动位");
    }

    #[test]
    fn labels() {
        assert_eq!(label(41), "Esc");
        assert_eq!(label(-8), "L-Ctrl");
        assert_eq!(label(401), "Fn 1");
        assert_eq!(label(1000), "空键");
        assert_eq!(label(160), "宏 10");
        assert_eq!(slot_name(75), "Space");
        assert_eq!(slot_name(83), "旋钮逆时针");
    }

    #[test]
    fn defaults_match_layout() {
        let esc = KEYS.iter().find(|k| k.name == "Esc").unwrap();
        assert_eq!(esc.default_code, 41);
        let caps = KEYS.iter().find(|k| k.name == "Caps").unwrap();
        assert_eq!((caps.key_index, caps.light_index), (45, 45));
    }
}
