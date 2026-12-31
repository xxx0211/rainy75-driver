//! 界面主题：Radix Colors 浅色（slate 灰阶 + blue 强调）
//!
//! 按 Radix 使用规范分层：
//! - step 1–2：页面 / 侧栏底色
//! - step 3–5：组件背景（选中底、悬停底、禁用底）
//! - step 6–8：边框（普通边框 6、控件边框 7、选中描边 8）
//! - step 9–10：实心强调色（主按钮）
//! - step 11：次级文字 / 强调文字（≥4.5:1）
//! - step 12：正文最高对比色

//! 设计 token 集中在此，部分色阶暂时没用上也保留，方便后续页面统一。
#![allow(dead_code)]

use crate::gfx::Color;

// —— slate 灰阶 ——
pub const PAGE_BG: Color = Color::hex(0xF9F9FB); // slate 2
pub const SIDEBAR_BG: Color = Color::hex(0xF0F0F3); // slate 3
pub const CARD: Color = Color::WHITE; // white
pub const CARD_BORDER: Color = Color::hex(0xD9D9E0); // slate 6

pub const TEXT: Color = Color::hex(0x1C2024); // slate 12
pub const TEXT_SUB: Color = Color::hex(0x60646C); // slate 11
pub const TEXT_DIM: Color = Color::hex(0x60646C); // slate 11（低对比文字统一用 11）
pub const TEXT_DISABLED: Color = Color::hex(0xB9BBC6); // slate 8

// —— blue 强调色 ——
pub const ACCENT: Color = Color::hex(0x0090FF); // blue 9（唯一实心主色）
pub const ACCENT_HOVER: Color = Color::hex(0x0081F1); // blue 10
pub const ACCENT_SOFT: Color = Color::hex(0xEDF6FF); // blue 3
pub const ACCENT_SOFT_BORDER: Color = Color::hex(0x5EB0EF); // blue 8
pub const ACCENT_TEXT: Color = Color::hex(0x006ADC); // blue 11

// —— 控件 ——
pub const CONTROL_BG: Color = Color::WHITE;
pub const CONTROL_HOVER: Color = Color::hex(0xF0F0F3); // slate 3
pub const CONTROL_BORDER: Color = Color::hex(0xCDCED6); // slate 7

pub const KEY_BG: Color = Color::WHITE;
pub const KEY_BORDER: Color = Color::hex(0xCDCED6); // slate 7
pub const KEY_SHADOW: Color = Color::hex(0xD9D9E0); // slate 6

// —— 状态色 ——
pub const GOOD: Color = Color::hex(0x218358); // green 11
pub const DANGER: Color = Color::hex(0xCE2C31); // red 11
pub const DANGER_SOFT: Color = Color::hex(0xFFEFEF); // red 3
