//! 宏编解码：雨 75 V2 是「全局宏库 + 40 个绑定槽」模型。
//!
//! * 宏元数据：使能 20 字节（参数 80）、动作数 20×u16（参数 81）、动作区偏移 20×u16（参数 82）；
//! * 宏动作区：6556 字节（参数 83），每个动作 5 字节 —— `keycode(u16 LE) + state(u8) + delay(u16 LE)`；
//! * 绑定槽：8 字节 —— `key, layer, stopType, macro, repeat(u32 LE)`，
//!   `stopType` 0=单次、1=再次释放后停止、2=再次按下后停止、3=按住执行、4=指定次数。

use crate::keys::MACRO_CODE_BASE;

/// 宏动作区容量
pub const MACRO_AREA_BYTES: usize = 6556;
/// 单个动作字节数
pub const ACTION_BYTES: usize = 5;
/// 宏数量
pub const MACRO_COUNT: usize = 20;
/// 绑定槽数量
pub const BIND_SLOTS: usize = 40;

/// 宏动作：按下或抬起的键 + 之后等待的毫秒数
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    pub keycode: i16,
    /// true=按下，false=抬起
    pub down: bool,
    pub delay_ms: u16,
}

impl Action {
    pub fn down(keycode: i16) -> Self {
        Action { keycode, down: true, delay_ms: 0 }
    }
    pub fn up(keycode: i16) -> Self {
        Action { keycode, down: false, delay_ms: 0 }
    }
}

/// 单个宏的状态
#[derive(Clone, Debug, Default)]
pub struct MacroSlot {
    pub enabled: bool,
    pub byte_offset: u16,
    pub actions: Vec<Action>,
}

/// 一个宏绑定槽
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub key: u8,
    pub layer: u8,
    pub stop_type: u8,
    pub macro_index: u8,
    pub repeat: u32,
}

pub const STOP_SINGLE: u8 = 0;
pub const STOP_RELEASE: u8 = 1;
pub const STOP_PRESS: u8 = 2;
pub const STOP_HOLD: u8 = 3;
pub const STOP_COUNT: u8 = 4;

pub fn stop_label(v: u8) -> &'static str {
    match v {
        STOP_SINGLE => "单次执行",
        STOP_RELEASE => "再次释放后停止",
        STOP_PRESS => "再次按下后停止",
        STOP_HOLD => "按住执行",
        STOP_COUNT => "指定次数",
        _ => "未知方式",
    }
}

/// 空绑定槽的标志（key = 255）
pub const EMPTY_SLOT: u8 = 255;

impl Binding {
    pub fn empty() -> Self {
        Binding { key: EMPTY_SLOT, layer: 0, stop_type: 0, macro_index: 0, repeat: 1 }
    }

    pub fn is_empty(&self) -> bool {
        self.key == EMPTY_SLOT
    }

    pub fn encode(&self) -> [u8; 8] {
        let r = self.repeat.to_le_bytes();
        [self.key, self.layer, self.stop_type, self.macro_index, r[0], r[1], r[2], r[3]]
    }

    pub fn decode(b: &[u8]) -> Self {
        Binding {
            key: b[0],
            layer: b[1],
            stop_type: b[2],
            macro_index: b[3],
            repeat: u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
        }
    }
}

/// 编码动作序列；超过动作区容量返回错误
pub fn encode_actions(actions: &[Action]) -> Result<Vec<u8>, String> {
    if actions.len() * ACTION_BYTES > MACRO_AREA_BYTES {
        return Err(format!("动作过多：{} 个动作超过 {} 字节动作区", actions.len(), MACRO_AREA_BYTES));
    }
    let mut out = Vec::with_capacity(actions.len() * ACTION_BYTES);
    for a in actions {
        if a.keycode == 0 {
            return Err("宏动作里有空键码".into());
        }
        let k = (a.keycode as u16).to_le_bytes();
        let d = a.delay_ms.to_le_bytes();
        out.extend_from_slice(&[k[0], k[1], if a.down { 1 } else { 0 }, d[0], d[1]]);
    }
    Ok(out)
}

pub fn decode_actions(bytes: &[u8]) -> Result<Vec<Action>, String> {
    if bytes.len() % ACTION_BYTES != 0 {
        return Err("动作区长度不是 5 的整数倍".into());
    }
    let mut out = Vec::with_capacity(bytes.len() / ACTION_BYTES);
    for chunk in bytes.chunks_exact(ACTION_BYTES) {
        out.push(Action {
            keycode: i16::from_le_bytes([chunk[0], chunk[1]]),
            down: chunk[2] != 0,
            delay_ms: u16::from_le_bytes([chunk[3], chunk[4]]),
        });
    }
    Ok(out)
}

/// 解析宏库（三个元数据参数 + 动作区读取回调）
pub fn parse_library(enabled: &[u8], counts: &[u8], offsets: &[u8], read_area: impl Fn(u16, u16) -> Vec<u8>) -> Result<Vec<MacroSlot>, String> {
    if enabled.len() != MACRO_COUNT || counts.len() != MACRO_COUNT * 2 || offsets.len() != MACRO_COUNT * 2 {
        return Err("宏元数据长度不对".into());
    }
    let mut out = Vec::with_capacity(MACRO_COUNT);
    let mut ranges: Vec<(u16, usize, usize)> = Vec::new();
    for i in 0..MACRO_COUNT {
        let count = u16::from_le_bytes([counts[2 * i], counts[2 * i + 1]]);
        let offset = u16::from_le_bytes([offsets[2 * i], offsets[2 * i + 1]]);
        let enabled = enabled[i] == 1;
        if enabled && count == 0 {
            return Err(format!("宏 {} 已启用但没有动作", i + 1));
        }
        let bytes_needed = count as usize * ACTION_BYTES;
        if count > 0 {
            if offset as usize + bytes_needed > MACRO_AREA_BYTES {
                return Err(format!("宏 {} 越出动作区", i + 1));
            }
            for (o, len, other) in &ranges {
                let end = offset as usize + bytes_needed;
                if (offset as usize) < (*o as usize + len) && (*o as usize) < end {
                    return Err(format!("宏 {} 与宏 {} 动作区重叠", i + 1, other + 1));
                }
            }
            ranges.push((offset, bytes_needed, i));
        }
        let actions = if count > 0 {
            decode_actions(&read_area(offset, count))?
        } else {
            Vec::new()
        };
        out.push(MacroSlot { enabled, byte_offset: offset, actions });
    }
    Ok(out)
}

/// 找一个能放下 `len` 字节的空位（避开其它已占用区间），返回偏移
pub fn find_free_offset(library: &[MacroSlot], skip: usize, len: usize) -> Option<u16> {
    if len == 0 || len > MACRO_AREA_BYTES {
        return None;
    }
    let mut ranges: Vec<(usize, usize)> = library
        .iter()
        .enumerate()
        .filter(|(i, m)| *i != skip && !m.actions.is_empty())
        .map(|(_, m)| (m.byte_offset as usize, m.byte_offset as usize + m.actions.len() * ACTION_BYTES))
        .collect();
    ranges.sort_unstable();
    let mut candidates = vec![0usize];
    for (_, end) in &ranges {
        candidates.push(*end);
    }
    candidates.into_iter().find(|start| {
        start + len <= MACRO_AREA_BYTES && !ranges.iter().any(|(o, e)| *start < *e && *o < start + len)
    }).map(|v| v as u16)
}

/// 绑定槽引用的宏键码（151..=170）
pub fn macro_code(index: usize) -> i16 {
    MACRO_CODE_BASE + index as i16
}

/// 宏键码反查宏编号
pub fn macro_index_of(code: i16) -> Option<usize> {
    if (MACRO_CODE_BASE..MACRO_CODE_BASE + MACRO_COUNT as i16).contains(&code) {
        Some((code - MACRO_CODE_BASE) as usize)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_roundtrip() {
        let acts = vec![Action { keycode: 4, down: true, delay_ms: 30 }, Action { keycode: 4, down: false, delay_ms: 10 }];
        let bytes = encode_actions(&acts).unwrap();
        assert_eq!(bytes.len(), 10);
        assert_eq!(decode_actions(&bytes).unwrap(), acts);
    }

    #[test]
    fn binding_roundtrip() {
        let b = Binding { key: 12, layer: 2, stop_type: STOP_COUNT, macro_index: 3, repeat: 5 };
        assert_eq!(Binding::decode(&b.encode()), b);
        assert!(Binding::empty().is_empty());
    }

    #[test]
    fn library_overlap_detected() {
        let mut enabled = vec![1u8; MACRO_COUNT];
        enabled[2] = 0;
        let mut counts = vec![0u8; MACRO_COUNT * 2];
        let mut offs = vec![0u8; MACRO_COUNT * 2];
        counts[0] = 2;
        counts[2] = 4;
        offs[0] = 0;
        offs[2] = 6;
        let r = parse_library(&enabled, &counts, &offs, |_, n| vec![0u8; n as usize * ACTION_BYTES]);
        assert!(r.is_err());
    }

    #[test]
    fn free_offset_picks_gap() {
        let lib = vec![
            MacroSlot { enabled: true, byte_offset: 0, actions: vec![Action::down(4); 4] },
            MacroSlot { enabled: true, byte_offset: 20, actions: vec![Action::down(5); 2] },
        ];
        assert_eq!(find_free_offset(&lib, 2, 10), Some(30));
    }

    #[test]
    fn macro_codes() {
        assert_eq!(macro_code(0), 151);
        assert_eq!(macro_index_of(170), Some(19));
        assert_eq!(macro_index_of(171), None);
    }
}
