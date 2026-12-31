//! Rainy75 V2（WOB 雨 75 V2）厂商 HID 协议。
//!
//! 协议来自 WOB HUB 官方驱动里的 WebHID 实现，工程内不做任何联网调用。
//! 帧格式见 [`packet`]，参数表见 [`params`]，键位与键码见 [`keys`]，
//! 宏 / 高级键 / 灯效分别见 [`macros`] / [`advanced`] / [`light`]。

pub mod advanced;
pub mod ips;
pub mod module;
pub mod keys;
pub mod light;
pub mod macros;
pub mod packet;
pub mod params;

pub use advanced::{AdvancedKey, SLOTS as ADVANCED_SLOTS};
pub use keys::{Key, KEYS, KNOBS};
pub use light::{LightState, EFFECTS, LIGHTS};
pub use macros::{Action, Binding, MacroSlot, BIND_SLOTS, MACRO_COUNT};
pub use packet::{ProtoError, Transport};
pub use params::*;

/// 厂商号
pub const VID: u16 = 0x36B0;
/// 有线型号
pub const PID_USB: u16 = 0x3075;
/// 2.4G 接收器型号
pub const PID_RECEIVER: u16 = 0x3071;
/// 厂商接口 usage page / usage
pub const USAGE_PAGE: u16 = 0xFF60;
pub const USAGE: u16 = 0x61;
/// 单次 HID 收发长度
pub const REPORT_LEN: usize = 256;
/// 键位槽数量（81 键 + 旋钮 3 动作）
pub const SLOTS: usize = 84;
/// 层数
pub const LAYERS: usize = 6;
/// 名称长度（每个配置名 64 字节，4 个配置）
pub const CONFIG_NAME_LEN: usize = 64;
/// 配置数量
pub const CONFIGS: usize = 4;

/// 回报率档位（参数 78 取值 0..3 对应 1000/2000/4000/8000Hz）
pub const REPORT_RATES: [u32; 4] = [1000, 2000, 4000, 8000];

/// 默认 6 层键表：第 1 层用出厂键码，其余层留空（读取失败时的兜底）
pub fn default_keymap() -> Vec<Vec<i16>> {
    let mut base = vec![1000i16; SLOTS];
    for k in keys::KEYS.iter() {
        base[k.key_index] = k.default_code;
    }
    // 旋钮三个动作的常见出厂值：按下静音、顺时针音量 +、逆时针音量 -
    base[81] = 203;
    base[82] = 201;
    base[83] = 202;
    let mut layers = vec![base; LAYERS];
    layers[0][81] = 203;
    layers
}

/// 默认配置名
pub fn default_config_name(i: usize) -> String {
    format!("配置 {}", i + 1)
}

/// 解析固件版本（参数 68 的 4 个字节）
pub fn format_version(v: &[u8]) -> String {
    if v.len() < 4 {
        return "未知".to_string();
    }
    format!("{}.{}.{}.{}", v[0], v[1], v[2], v[3])
}

/// 解析接收器版本（3 个字节）
pub fn format_receiver_version(v: &[u8; 3]) -> String {
    format!("{}.{}.{}", v[0], v[1], v[2])
}

/// 充电状态（原始值 → 文案）
pub fn charge_label(raw: u8) -> &'static str {
    match raw {
        0 => "未充电",
        1 => "充电中",
        2 => "已充满",
        _ => "未知",
    }
}

/// 设备状态快照（界面用）
#[derive(Clone, Debug, Default)]
pub struct DeviceStatus {
    pub connected: bool,
    pub wireless: bool,
    pub keyboard_online: bool,
    pub product: String,
    pub fw: Vec<u8>,
    pub receiver_fw: Option<[u8; 3]>,
    pub battery: Option<u8>,
    pub charge: u8,
    pub config: usize,
    pub enabled_configs: [bool; CONFIGS],
    pub config_names: Vec<String>,
    pub report_rate: u8,
    pub mac_mode: bool,
    pub win_locked: bool,
    pub sleep_light_min: u16,
    pub sleep_deep_min: u16,
}

impl DeviceStatus {
    pub fn fw_text(&self) -> String {
        format_version(&self.fw)
    }

    pub fn conn_text(&self) -> &'static str {
        if !self.connected {
            "未连接"
        } else if self.wireless {
            if self.keyboard_online {
                "2.4G 已连接"
            } else {
                "2.4G 未配对"
            }
        } else {
            "USB 已连接"
        }
    }

    pub fn battery_text(&self) -> String {
        match self.battery {
            Some(b) => format!("{b}% · {}", charge_label(self.charge)),
            None => "—".to_string(),
        }
    }

    pub fn rate_text(&self) -> String {
        match REPORT_RATES.get(self.report_rate as usize) {
            Some(hz) => format!("{hz} Hz"),
            None => "—".to_string(),
        }
    }
}

/// 键位读写的最小单位：层 + 槽 + 键码
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyAssignment {
    pub layer: usize,
    pub slot: usize,
    pub code: i16,
}

impl KeyAssignment {
    pub fn encode(&self) -> [u8; 2] {
        (self.code as u16).to_le_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_map_shape() {
        let m = default_keymap();
        assert_eq!(m.len(), LAYERS);
        assert_eq!(m[0].len(), SLOTS);
        assert_eq!(m[0][0], 41); // Esc
        assert_eq!(m[0][76], 401); // Fn 键
    }

    #[test]
    fn status_texts() {
        let s = DeviceStatus { connected: true, wireless: false, battery: Some(66), charge: 1, report_rate: 3, ..Default::default() };
        assert_eq!(s.conn_text(), "USB 已连接");
        assert_eq!(s.battery_text(), "66% · 充电中");
        assert_eq!(s.rate_text(), "8000 Hz");
    }

    #[test]
    fn version_text() {
        assert_eq!(format_version(&[1, 2, 3, 4]), "1.2.3.4");
        assert_eq!(format_receiver_version(&[0, 9, 1]), "0.9.1");
    }
}
