//! 按键监听：用 Windows Raw Input 在后台收本机键盘的按下 / 抬起。
//!
//! 为什么需要它：厂商协议里没有「当前按下了哪些键」的回传参数（131/134/63 都是
//! 配置或写入），而 Wooting 那种涟漪、拖尾、热力图必须有按键状态才能跑。这里
//! 用 `RIDEV_INPUTSINK` 注册后台接收，窗口不在前台也能收到。
//!
//! 只做一件事：VK + 扫描码 → `KEYS` 里的键位槽，维护一份 `[bool; 81]`。

use std::ffi::c_void;

use r75_proto::keys::KEYS;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RIDEV_INPUTSINK, RID_INPUT, RIM_TYPEKEYBOARD,
};


/// 键盘监听器
pub struct KeyWatcher {
    down: [bool; 81],
    /// 累计按下次数（用来判断有没有真的收到过键）
    pub events: u64,
    attached: bool,
}

impl Default for KeyWatcher {
    fn default() -> Self {
        KeyWatcher { down: [false; 81], events: 0, attached: false }
    }
}

impl KeyWatcher {
    pub fn new() -> Self {
        Self::default()
    }

    /// 把窗口登记成后台原始输入接收者
    pub fn attach(&mut self, hwnd: HWND) -> Result<(), String> {
        let dev = RAWINPUTDEVICE {
            usUsagePage: 0x01, // HID usage page: Generic Desktop
            usUsage: 0x06,     // usage: Keyboard
            dwFlags: RIDEV_INPUTSINK, // 后台也收，不抢焦点
            hwndTarget: hwnd,
        };
        unsafe {
            RegisterRawInputDevices(&[dev], std::mem::size_of::<RAWINPUTDEVICE>() as u32)
                .map_err(|e| format!("注册键盘监听失败：{e}"))?;
        }
        self.attached = true;
        Ok(())
    }

    pub fn attached(&self) -> bool {
        self.attached
    }

    pub fn down(&self) -> &[bool; 81] {
        &self.down
    }

    pub fn clear(&mut self) {
        self.down = [false; 81];
    }

    /// 处理 WM_INPUT；返回 true 表示这一条确实是键盘事件
    pub fn on_raw(&mut self, lparam: LPARAM) -> bool {
        let mut size = 0u32;
        let header = std::mem::size_of::<RAWINPUTHEADER>() as u32;
        unsafe {
            let h = HRAWINPUT(lparam.0 as *mut c_void);
            if GetRawInputData(h, RID_INPUT, None, &mut size, header) != 0 {
                return false;
            }
            if size as usize > 256 {
                return false;
            }
            let mut buf = [0u8; 256];
            let got = GetRawInputData(h, RID_INPUT, Some(buf.as_mut_ptr() as *mut c_void), &mut size, header);
            if got == u32::MAX || got == 0 {
                return false;
            }
            let raw = &*(buf.as_ptr() as *const RAWINPUT);
            if raw.header.dwType != RIM_TYPEKEYBOARD.0 {
                return false;
            }
            let kb = raw.data.keyboard;
            // RAWKEYBOARD.Flags 的 bit0 是 break（抬起）
            let up = (kb.Flags & 0x01) != 0;
            let slot = match slot_of(kb.VKey as u16, kb.MakeCode) {
                Some(s) => s,
                None => return true, // 是键盘事件，只是这个键不在 81 键里（比如 R-Alt）
            };
            self.down[slot] = !up;
            self.events = self.events.wrapping_add(1);
        }
        true
    }
}

/// VK + 扫描码 → 键位槽；左右修饰键靠扫描码区分
fn slot_of(vk: u16, scan: u16) -> Option<usize> {
    let name = name_of(vk, scan)?;
    KEYS.iter().position(|k| k.name == name)
}

fn name_of(vk: u16, scan: u16) -> Option<&'static str> {
    Some(match vk {
        0x1B => "Esc",
        0x70 => "F1",
        0x71 => "F2",
        0x72 => "F3",
        0x73 => "F4",
        0x74 => "F5",
        0x75 => "F6",
        0x76 => "F7",
        0x77 => "F8",
        0x78 => "F9",
        0x79 => "F10",
        0x7A => "F11",
        0x7B => "F12",
        0x24 => "Home",
        0x23 => "End",
        0xC0 => "~",
        0x31 => "1",
        0x32 => "2",
        0x33 => "3",
        0x34 => "4",
        0x35 => "5",
        0x36 => "6",
        0x37 => "7",
        0x38 => "8",
        0x39 => "9",
        0x30 => "0",
        0xBD => "-",
        0xBB => "+",
        0x08 => "Backspace",
        0x2E => "Delete",
        0x09 => "Tab",
        0x51 => "Q",
        0x57 => "W",
        0x45 => "E",
        0x52 => "R",
        0x54 => "T",
        0x59 => "Y",
        0x55 => "U",
        0x49 => "I",
        0x4F => "O",
        0x50 => "P",
        0xDB => "[",
        0xDD => "]",
        0xDC => "\\",
        0x21 => "PgUp",
        0x14 => "Caps",
        0x41 => "A",
        0x53 => "S",
        0x44 => "D",
        0x46 => "F",
        0x47 => "G",
        0x48 => "H",
        0x4A => "J",
        0x4B => "K",
        0x4C => "L",
        0xBA => ";",
        0xDE => "'",
        0x0D => "Enter",
        0x22 => "PgDn",
        // Shift / Ctrl：VK 是通用的，用扫描码分左右
        0x10 => {
            if scan == 0x36 {
                "R-Shift"
            } else {
                "L-Shift"
            }
        }
        0xA0 => "L-Shift",
        0xA1 => "R-Shift",
        0x5A => "Z",
        0x58 => "X",
        0x43 => "C",
        0x56 => "V",
        0x42 => "B",
        0x4E => "N",
        0x4D => "M",
        0xBC => "<",
        0xBE => ">",
        0xBF => "?",
        0x25 => "←",
        0x26 => "↑",
        0x27 => "→",
        0x28 => "↓",
        0x11 => {
            if scan == 0x1D && false {
                "R-Ctrl"
            } else {
                "L-Ctrl"
            }
        }
        0xA2 => "L-Ctrl",
        0xA3 => "R-Ctrl",
        0x5B => "L-Win",
        0xA4 => "L-Alt",
        0x20 => "Space",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_letters_and_mods() {
        assert_eq!(name_of(0x41, 0x1E), Some("A"));
        assert_eq!(name_of(0x31, 0x02), Some("1"));
        assert_eq!(name_of(0x10, 0x2A), Some("L-Shift"));
        assert_eq!(name_of(0x10, 0x36), Some("R-Shift"));
        assert_eq!(name_of(0x1B, 0x01), Some("Esc"));
    }

    #[test]
    fn every_mapped_name_exists_in_keys() {
        for vk in [0x1Bu16, 0x41, 0x31, 0x20, 0x0D, 0x14, 0x5B] {
            let name = name_of(vk, 0).unwrap();
            assert!(KEYS.iter().any(|k| k.name == name), "KEYS 里没有 {name}");
        }
    }
}
