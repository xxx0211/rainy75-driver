//! 高级键编解码：40 个槽，每槽 12 字节。
//!
//! 记录格式（逆向自官方 `serializeAdvanced`）：`[mode, layer, key1, key2, socd, outLayer, outKey(2), hold10ms, inMods, outMods, 0]`
//!
//! * mode 0：关闭
//! * mode 1：MT 长短按（短按保留基础键，长按输出设定键，按住阈值 ×10ms）
//! * mode 2：TGL（再按一次切换，需要按住阈值）
//! * mode 3：SOCD 双键处理（key1 / key2 两键，socd 规则 0..4）
//! * mode 4：Override 按键覆盖（修饰键替换 + 输出键）

/// 高级键槽数
pub const SLOTS: usize = 40;
/// 单条记录字节数
pub const RECORD_BYTES: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdvancedKey {
    pub mode: u8,
    pub layer: u8,
    pub key1: u8,
    pub key2: u8,
    pub socd: u8,
    pub out_layer: u8,
    pub out_key: i16,
    /// 长按阈值，单位 10ms
    pub hold_10ms: u8,
    pub in_mods: u8,
    pub out_mods: u8,
}

impl Default for AdvancedKey {
    fn default() -> Self {
        AdvancedKey {
            mode: 0,
            layer: 0x7F,
            key1: 0,
            key2: 0,
            socd: 0,
            out_layer: 0,
            out_key: 0,
            hold_10ms: 0,
            in_mods: 0,
            out_mods: 0,
        }
    }
}

impl AdvancedKey {
    pub fn is_empty(&self) -> bool {
        self.mode == 0
    }

    pub fn mode_label(&self) -> &'static str {
        mode_label(self.mode)
    }

    pub fn encode(&self) -> [u8; RECORD_BYTES] {
        let k = (self.out_key as u16).to_le_bytes();
        [
            self.mode,
            self.layer,
            self.key1,
            self.key2,
            self.socd,
            self.out_layer,
            k[0],
            k[1],
            self.hold_10ms,
            self.in_mods,
            self.out_mods,
            0,
        ]
    }

    pub fn decode(b: &[u8]) -> Self {
        AdvancedKey {
            mode: b[0],
            layer: b[1],
            key1: b[2],
            key2: b[3],
            socd: b[4],
            out_layer: b[5],
            out_key: i16::from_le_bytes([b[6], b[7]]),
            hold_10ms: b[8],
            in_mods: b[9],
            out_mods: b[10],
        }
    }

    /// 该槽涉及的键位槽（用于冲突检测）
    pub fn keys(&self) -> Vec<u8> {
        match self.mode {
            3 => vec![self.key1, self.key2],
            _ => vec![self.key1],
        }
    }
}

pub fn mode_label(mode: u8) -> &'static str {
    match mode {
        0 => "关闭",
        1 => "MT 长短按",
        2 => "TGL 切换开关",
        3 => "SOCD 双键处理",
        4 => "按键覆盖",
        _ => "未知模式",
    }
}

/// 槽位小卡上的极短标签（空间有限）
pub fn mode_short(mode: u8) -> &'static str {
    match mode {
        0 => "空闲",
        1 => "MT",
        2 => "TGL",
        3 => "SOCD",
        4 => "覆盖",
        _ => "未知",
    }
}

pub const MODE_OFF: u8 = 0;
pub const MODE_MT: u8 = 1;
pub const MODE_TGL: u8 = 2;
pub const MODE_SOCD: u8 = 3;
pub const MODE_OVERRIDE: u8 = 4;

pub fn mode_hint(mode: u8) -> &'static str {
    match mode {
        MODE_OFF => "该槽不生效。",
        MODE_MT => "按住超过阈值算按住键，否则算点按键；两套输出各自独立。",
        MODE_TGL => "按一下切到输出键并保持，再按一下切回原键。",
        MODE_SOCD => "键 1、键 2 同时按下时按规则裁决，只输出其中一个方向。",
        MODE_OVERRIDE => "按下该键不发原键，改发「输出键 + 输出修饰键」。",
        _ => "",
    }
}

/// 修饰键位（与官方顺序一致）
pub const MODIFIERS: [&str; 8] = ["L-Ctrl", "L-Shift", "L-Alt", "L-Win", "R-Ctrl", "R-Shift", "R-Alt", "R-Win"];

pub fn mods_label(mask: u8) -> String {
    if mask == 0 {
        return "无".to_string();
    }
    let mut out = Vec::new();
    for (i, name) in MODIFIERS.iter().enumerate() {
        if mask & (1 << i) != 0 {
            out.push(*name);
        }
    }
    out.join(" + ")
}

/// SOCD 规则（0..4）
pub const SOCD_RULES: [&str; 5] = ["最后输入优先", "键 1 优先", "键 2 优先", "两键抵消", "两键同时输出"];

pub fn socd_label(v: u8) -> &'static str {
    SOCD_RULES.get(v as usize).copied().unwrap_or("未知规则")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_roundtrip() {
        let a = AdvancedKey {
            mode: MODE_SOCD,
            layer: 1,
            key1: 46,
            key2: 47,
            socd: 2,
            out_layer: 0,
            out_key: 4,
            hold_10ms: 20,
            in_mods: 0b101,
            out_mods: 0b010,
        };
        let enc = a.encode();
        assert_eq!(enc.len(), RECORD_BYTES);
        assert_eq!(AdvancedKey::decode(&enc), a);
    }

    #[test]
    fn labels() {
        assert_eq!(mode_label(1), "MT 长短按");
        assert_eq!(socd_label(3), "两键抵消");
        assert_eq!(mods_label(0b0000_0011), "L-Ctrl + L-Shift");
    }
}
