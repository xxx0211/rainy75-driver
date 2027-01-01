//! Rainy75 V2 wire protocol: SUM16 framed register reads/writes on report 0.

pub const CMD_READ: u8 = 0xE4;
pub const CMD_WRITE: u8 = 0xE3;
pub const MAX_CHUNK: usize = 240;

pub mod reg {
    pub const KEY_FIRST: u8 = 0x02;
    pub const KEY_LAST: u8 = 0x07;
    pub const ADV_MODE: u8 = 0x08;
    pub const ADV_DATA: u8 = 0x09;
    pub const BIND_KEY: u8 = 0x0A;
    pub const BIND_DATA: u8 = 0x0B;
    pub const LIGHT_RGB: u8 = 0x30;
    pub const LIGHT_STATIC: u8 = 0x31;
    pub const LIGHT_EFFECT: u8 = 0x32;
    /// 实时灯光帧（82 灯 × RGB565，164 字节），只读轮询用于设备回读预览。
    pub const LIGHT_PREVIEW: u8 = 0x3F;
    pub const MATRIX_RGB: u8 = 0x36;
    pub const MATRIX_STATIC: u8 = 0x37;
    pub const MATRIX_EFFECT: u8 = 0x38;
    pub const DEBOUNCE_DOWN: u8 = 0x41;
    pub const DEBOUNCE_UP: u8 = 0x42;
    pub const PROFILE_NAME: u8 = 0x43;
    pub const FIRMWARE: u8 = 0x44;
    pub const CUR_PROFILE: u8 = 0x45;
    pub const EXTRA_PROFILE: u8 = 0x46;
    pub const SLEEP: u8 = 0x47;
    pub const LOW_BATT: u8 = 0x48;
    pub const REPORT_RATE: u8 = 0x4E;
    pub const MACRO_ENABLE: u8 = 0x50;
    pub const MACRO_COUNT: u8 = 0x51;
    pub const MACRO_OFFSET: u8 = 0x52;
    pub const MACRO_DATA: u8 = 0x53;
    pub const KEYS_TOTAL: u8 = 0x81;
    pub const UPTIME: u8 = 0x82;
}

pub const REPORT_RATES: [u32; 4] = [8000, 4000, 2000, 1000];

pub const PROFILES: usize = 4;
pub const MACROS: usize = 20;
pub const BINDINGS: usize = 40;
pub const ADVANCED: usize = 40;
pub const MACRO_BYTES: usize = 6556;
pub const KEY_SLOTS: usize = 84;
pub const LAYERS: usize = 6;

fn sum16(bytes: &[u8]) -> u16 {
    let mut s: u32 = 0;
    for b in bytes {
        s = (s + *b as u32) & 0xFFFF;
    }
    s as u16
}

fn finish(body: &[u8]) -> Vec<u8> {
    let s = sum16(body);
    let mut out = body.to_vec();
    out.push((s & 0xFF) as u8);
    out.push((s >> 8) as u8);
    out.push(0xED);
    out
}

pub fn build_read(id: u8, off: u16, len: u16) -> Vec<u8> {
    let body = vec![
        0xBE,
        CMD_READ,
        0x0A,
        id,
        (len & 0xFF) as u8,
        (off & 0xFF) as u8,
        (off >> 8) as u8,
    ];
    finish(&body)
}

pub fn build_write(id: u8, off: u16, data: &[u8]) -> Vec<u8> {
    let mut body = vec![
        0xBE,
        CMD_WRITE,
        (data.len() as u8).wrapping_add(10),
        id,
        data.len() as u8,
        (off & 0xFF) as u8,
        (off >> 8) as u8,
    ];
    body.extend_from_slice(data);
    finish(&body)
}

/// Battery telemetry opcode (query frames `BE BB 04 ED` / `BE BB 05 00 ED`).
pub const CMD_BATTERY: u8 = 0xBB;

/// Raw measurements carried by the 14-byte extended battery frame.
/// The official parser exposes these four 16-bit fields without documenting
/// units or scaling; values are decoded little-endian and logged raw so the
/// calibration can be verified on real hardware before using them for SOC.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BatteryRaw {
    pub current: u16,
    pub voltage: u16,
    pub measured: u16,
    pub internal_resistance: u16,
}

/// Battery percentage and charging state reported by the keyboard/receiver.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Battery {
    /// 0..=100
    pub percent: u8,
    /// 0 not charging, 1 charge complete, 2 charging.
    pub charge: u8,
    /// Present only for the 14-byte extended frame.
    pub raw: Option<BatteryRaw>,
    /// Wire length of the accepted frame (6, 10 or 14 bytes).
    pub frame_len: u8,
    /// Exact accepted bytes (first `frame_len` entries are valid).
    pub frame: [u8; 14],
}

/// Standard battery query: 4-byte frame without SUM16 (ends with the marker).
pub fn build_battery_query() -> Vec<u8> {
    vec![0xBE, CMD_BATTERY, 0x04, 0xED]
}

/// Extended battery query (`BE BB 05 00 ED`), answered with a 14-byte frame.
pub fn build_battery_query_ext() -> Vec<u8> {
    vec![0xBE, CMD_BATTERY, 0x05, 0x00, 0xED]
}

/// Battery reply / push notification: `BE BB <06|00> <pct> <charge> ED`
/// (6B), `BE BB 0A ... ED` (observed 10B), or `BE BB 0E ... ED` (14B extended
/// measurements at bytes 5..=12). Returns None for malformed frames.
pub fn parse_battery(buf: &[u8]) -> Option<Battery> {
    if buf.len() < 6 || buf[0] != 0xBE || buf[1] != CMD_BATTERY {
        return None;
    }
    let total = match buf[2] {
        0 | 6 => 6usize,
        10 => 10usize,
        14 => 14usize,
        _ => return None,
    };
    if buf.len() < total || buf[total - 1] != 0xED {
        return None;
    }
    let percent = buf[3];
    if percent > 100 {
        return None;
    }
    let raw = if total == 14 {
        Some(BatteryRaw {
            current: u16::from_le_bytes([buf[5], buf[6]]),
            voltage: u16::from_le_bytes([buf[7], buf[8]]),
            measured: u16::from_le_bytes([buf[9], buf[10]]),
            internal_resistance: u16::from_le_bytes([buf[11], buf[12]]),
        })
    } else {
        None
    };
    let mut frame = [0u8; 14];
    frame[..total].copy_from_slice(&buf[..total]);
    Some(Battery {
        percent,
        charge: buf[4],
        raw,
        frame_len: total as u8,
        frame,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_standard_and_extended() {
        let short = [0xBE, 0xBB, 0x06, 0x4E, 0x02, 0xED];
        let b = parse_battery(&short).unwrap();
        assert_eq!((b.percent, b.charge, b.frame_len), (78, 2, 6));
        assert!(b.raw.is_none());

        let ten = [0xBE, 0xBB, 0x0A, 0x32, 0x00, 1, 2, 3, 4, 0xED];
        let b = parse_battery(&ten).unwrap();
        assert_eq!((b.percent, b.charge, b.frame_len), (50, 0, 10));
        assert!(b.raw.is_none());

        let ext = [
            0xBE, 0xBB, 0x0E, 0x4E, 0x02, 0x2C, 0x01, 0xA8, 0x04, 0x10, 0x27, 0x34, 0x12,
            0xED,
        ];
        let b = parse_battery(&ext).unwrap();
        assert_eq!((b.percent, b.charge, b.frame_len), (78, 2, 14));
        let raw = b.raw.unwrap();
        assert_eq!(raw.current, 300);
        assert_eq!(raw.voltage, 1192);
        assert_eq!(raw.measured, 10000);
        assert_eq!(raw.internal_resistance, 4660);
        assert_eq!(&b.frame[..14], &ext);

        let mut bad = ext;
        bad[3] = 101;
        assert!(parse_battery(&bad).is_none());
        bad = ext;
        bad[13] = 0x00;
        assert!(parse_battery(&bad).is_none());
    }

    #[test]
    fn battery_queries() {
        assert_eq!(build_battery_query(), vec![0xBE, 0xBB, 0x04, 0xED]);
        assert_eq!(build_battery_query_ext(), vec![0xBE, 0xBB, 0x05, 0x00, 0xED]);
    }
}

/// Short ack: `BE <cmd> 05 <value> ED`.
pub fn parse_ack(buf: &[u8]) -> Option<(u8, u8)> {
    if buf.len() >= 5 && buf[0] == 0xBE && buf[2] == 0x05 && buf[4] == 0xED {
        Some((buf[1], buf[3]))
    } else {
        None
    }
}

/// Read reply: `BE E4 <total> <id> <len> <off_lo> <off_hi> <data...> <sum16> ED`.
pub fn parse_read(buf: &[u8], id: u8, off: u16) -> Option<Vec<u8>> {
    if buf.len() < 10 || buf[0] != 0xBE || buf[1] != CMD_READ {
        return None;
    }
    if buf[3] != id {
        return None;
    }
    if u16::from_le_bytes([buf[5], buf[6]]) != off {
        return None;
    }
    let len = buf[4] as usize;
    if buf.len() < len + 10 {
        return None;
    }
    Some(buf[7..7 + len].to_vec())
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LightMode {
    pub enabled: bool,
    pub mode: u8,
    pub h: u8,
    pub s: u8,
    pub v: u8,
    pub speed: u8,
    pub direction: u8,
    pub keep6: u8,
    pub color_mode: u8,
}

impl Default for LightMode {
    fn default() -> Self {
        LightMode {
            enabled: true,
            mode: 1,
            h: 0,
            s: 255,
            v: 200,
            speed: 128,
            direction: 0,
            keep6: 0,
            color_mode: 0,
        }
    }
}

impl LightMode {
    pub fn parse(b: &[u8]) -> LightMode {
        LightMode {
            enabled: b[0] & 0x01 != 0,
            mode: b[0] >> 2,
            h: b[1],
            s: b[2],
            v: b[3],
            speed: b[4],
            direction: b[5],
            keep6: b[6],
            color_mode: b[7],
        }
    }

    pub fn bytes(&self) -> [u8; 8] {
        [
            (self.enabled as u8 & 0x01) | ((self.mode & 0x3F) << 2),
            self.h,
            self.s,
            self.v,
            self.speed,
            self.direction,
            self.keep6,
            self.color_mode,
        ]
    }
}

#[derive(Clone, Copy)]
pub struct EffectInfo {
    pub value: u8,
    pub name: &'static str,
    pub desc: &'static str,
    /// 0 单色系 / 1 彩虹系 / 2 灵动系 / 3 游戏系 / 4 响应系 / 5 星光系
    pub group: u8,
}

pub const EFFECT_GROUPS: [&str; 6] =
    ["单色系", "彩虹系", "灵动系", "游戏系", "响应系", "星光系"];

/// Rainy75 V2 固件灯效 1..34（官方新版驱动灯效库，按官方分组排列）。
pub const EFFECTS: [EffectInfo; 34] = [
    EffectInfo { value: 1, name: "呼吸", desc: "单色整体明暗呼吸", group: 0 },
    EffectInfo { value: 2, name: "常亮浪潮", desc: "常亮状态下涌现浪潮", group: 0 },
    EffectInfo { value: 3, name: "黑夜浪潮", desc: "黑夜状态下涌现浪潮", group: 0 },
    EffectInfo { value: 4, name: "常亮风车", desc: "常亮状态下三叶风车旋转", group: 0 },
    EffectInfo { value: 5, name: "黑夜风车", desc: "黑夜状态下三叶风车旋转", group: 0 },
    EffectInfo { value: 6, name: "浓淡漩涡", desc: "常亮状态下螺旋旋转", group: 0 },
    EffectInfo { value: 7, name: "明暗漩涡", desc: "黑夜状态下螺旋旋转", group: 0 },
    EffectInfo { value: 8, name: "色相轮转", desc: "全局单色循环流转", group: 1 },
    EffectInfo { value: 9, name: "彩虹横流", desc: "彩虹渐变自左向右", group: 1 },
    EffectInfo { value: 10, name: "彩虹倾泻", desc: "彩虹渐变自上而下", group: 1 },
    EffectInfo { value: 11, name: "箭羽流光", desc: "箭头光带滚动", group: 1 },
    EffectInfo { value: 12, name: "彩虹归心", desc: "彩虹由外向内收拢", group: 1 },
    EffectInfo { value: 13, name: "双虹聚心", desc: "双彩虹对冲聚合", group: 1 },
    EffectInfo { value: 14, name: "彩虹风车", desc: "彩虹风车绕中心旋转", group: 1 },
    EffectInfo { value: 15, name: "彩虹漩涡", desc: "彩虹螺旋绕中心旋转", group: 1 },
    EffectInfo { value: 16, name: "双生风车", desc: "左右半区各自转风车", group: 1 },
    EffectInfo { value: 17, name: "繁花盛开", desc: "双向对冲如花开", group: 1 },
    EffectInfo { value: 18, name: "星雨慢闪", desc: "随机单键变色的雨滴", group: 2 },
    EffectInfo { value: 19, name: "彩豆雨落", desc: "随机变色兼亮浓淡", group: 2 },
    EffectInfo { value: 20, name: "色相摇摆", desc: "色相左右钟摆推移", group: 2 },
    EffectInfo { value: 21, name: "色相波涛", desc: "色相波浪回涌", group: 2 },
    EffectInfo { value: 22, name: "像素落雨", desc: "随机点亮随机色", group: 2 },
    EffectInfo { value: 23, name: "逐点流光", desc: "沿灯带走线脉冲", group: 2 },
    EffectInfo { value: 24, name: "分形脉冲", desc: "分形填充向外脉冲", group: 2 },
    EffectInfo { value: 25, name: "热力键图", desc: "按下按键小范围亮起", group: 3 },
    EffectInfo { value: 26, name: "弹无虚发", desc: "打靶精准度反馈（打地鼠点击熄灭）", group: 3 },
    EffectInfo { value: 27, name: "指尖微光", desc: "单色轻触即亮渐隐", group: 4 },
    EffectInfo { value: 28, name: "一触即发", desc: "单色响应并色相偏移", group: 4 },
    EffectInfo { value: 29, name: "十字追光", desc: "同列同行十字响应", group: 4 },
    EffectInfo { value: 30, name: "彩浪飞溅", desc: "全彩由按键溅开", group: 4 },
    EffectInfo { value: 31, name: "繁星点点", desc: "随机星闪保持设定色", group: 5 },
    EffectInfo { value: 32, name: "双色星语", desc: "双色相随机星闪", group: 5 },
    EffectInfo { value: 33, name: "常亮星语", desc: "常亮状态下随机星闪", group: 5 },
    EffectInfo { value: 34, name: "潺潺溪流", desc: "按位置偏移的河流感", group: 0 },
];

pub fn effect(value: u8) -> EffectInfo {
    EFFECTS
        .iter()
        .find(|e| e.value == value)
        .copied()
        .unwrap_or(EffectInfo { value, name: "未知模式", desc: "", group: 0 })
}

/// 与官方新版驱动 `t2` 一致：按灯效与色彩模式决定哪些参数可写。
#[derive(Clone, Copy)]
pub struct LightCaps {
    pub speed: bool,
    pub direction: bool,
    pub hue: bool,
    pub saturation: bool,
}

pub fn light_caps(m: &LightMode, fw: [u8; 4]) -> LightCaps {
    let fw_new = (fw[0], fw[1], fw[2]) >= (0, 0, 19);
    LightCaps {
        speed: !matches!(m.mode, 25 | 26),
        direction: (2..=17).contains(&m.mode) || matches!(m.mode, 21 | 23 | 24 | 34),
        hue: m.color_mode == 0,
        saturation: if m.mode == 22 { fw_new } else { !matches!(m.mode, 19 | 23) },
    }
}

#[derive(Clone, Copy, Default)]
pub struct Adv {
    pub mode: u8,
    pub layer: u8,
    pub key1: u8,
    pub key2: u8,
    pub socd: u8,
    pub in_mods: u8,
    pub out_mods: u8,
    pub out_code: i32,
    pub hold: u8,
}

impl Adv {
    pub fn parse(b: &[u8]) -> Adv {
        let mode = b[0];
        let mut a = Adv {
            mode,
            layer: b[1],
            key1: b[2],
            key2: b[3],
            socd: b[4],
            in_mods: b[4],
            out_mods: b[5],
            out_code: 0,
            hold: b[6],
        };
        let (off, _) = if mode == 1 || mode == 2 { (4, ()) } else { (6, ()) };
        a.out_code = i16::from_le_bytes([b[off], b[off + 1]]) as i32;
        a
    }

    pub fn bytes(&self) -> [u8; 12] {
        let mut b = [0u8; 12];
        if self.mode == 0 {
            return b;
        }
        b[0] = self.mode;
        b[1] = self.layer;
        b[2] = self.key1;
        if self.mode == 3 {
            b[3] = self.key2;
            b[4] = self.socd;
        } else {
            b[3] = 0xFF;
            if self.mode == 1 || self.mode == 2 {
                b[4..6].copy_from_slice(&(self.out_code as i16).to_le_bytes());
                b[6] = self.hold.max(1);
            } else {
                b[4] = self.in_mods;
                b[5] = self.out_mods;
                b[6..8].copy_from_slice(&(self.out_code as i16).to_le_bytes());
            }
        }
        b
    }
}

#[derive(Clone, Copy, Default)]
pub struct Binding {
    pub key: u8,
    pub layer: u8,
    pub stop: u8,
    pub macro_id: u8,
    pub repeat: u32,
}

impl Binding {
    pub fn parse(b: &[u8]) -> Binding {
        Binding {
            key: b[0],
            layer: b[1],
            stop: b[2],
            macro_id: b[3],
            repeat: u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
        }
    }
    pub fn bytes(&self) -> [u8; 8] {
        let mut b = [0u8; 8];
        b[0] = self.key;
        b[1] = self.layer;
        b[2] = self.stop;
        b[3] = self.macro_id;
        b[4..8].copy_from_slice(&self.repeat.to_le_bytes());
        b
    }
}

#[derive(Clone, Copy, Default)]
pub struct Action {
    pub code: i32,
    pub down: bool,
    pub delay: u16,
}

impl Action {
    pub fn parse(b: &[u8]) -> Action {
        Action {
            code: i16::from_le_bytes([b[0], b[1]]) as i32,
            down: b[2] != 0,
            delay: u16::from_le_bytes([b[3], b[4]]),
        }
    }
    pub fn bytes(&self) -> [u8; 5] {
        let mut b = [0u8; 5];
        b[0..2].copy_from_slice(&(self.code as i16).to_le_bytes());
        b[2] = self.down as u8;
        b[3..5].copy_from_slice(&self.delay.to_le_bytes());
        b
    }
}

pub fn rgb565(r: u8, g: u8, b: u8) -> u16 {
    (((r as u16) >> 3) << 11) | (((g as u16) >> 2) << 5) | ((b as u16) >> 3)
}

pub fn hsv_to_rgb(h: u8, s: u8, v: u8) -> (u8, u8, u8) {
    let hh = (h as f32) / 255.0 * 360.0;
    let ss = s as f32 / 255.0;
    let vv = v as f32 / 255.0;
    let c = vv * ss;
    let x = c * (1.0 - ((hh / 60.0) % 2.0 - 1.0).abs());
    let m = vv - c;
    let (r, g, b) = match hh as u32 / 60 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    )
}

// ---------------------------------------------------------------- ModLab workshop

/// ModLab module type register: 0 none, 1 IPS colour screen, 2 LED dot-matrix screen.
pub const MODULE_TYPE: u8 = 0x83;
/// IPS screen firmware register: 3 bytes [status, version lo, version hi].
pub const IPS_VERSION: u8 = 0x86;

pub const MATRIX_LEDS: usize = 49;

/// 7×7 dot-matrix lighting parameter block stored in register 0x38 (8 bytes).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct MatrixCfg {
    pub enabled: u8,
    pub mode: u8,
    pub h: u8,
    pub s: u8,
    pub v: u8,
    pub speed: u8,
    pub direction: u8,
    pub color_mode: u8,
}

impl Default for MatrixCfg {
    fn default() -> Self {
        MatrixCfg { enabled: 0, mode: 1, h: 0, s: 255, v: 200, speed: 120, direction: 0, color_mode: 0 }
    }
}

impl MatrixCfg {
    pub fn parse(e: &[u8]) -> MatrixCfg {
        let mut b = [0u8; 8];
        for (i, v) in e.iter().take(8).enumerate() {
            b[i] = *v;
        }
        MatrixCfg {
            enabled: if (b[0] & 3) != 0 { 1 } else { 0 },
            mode: b[0] >> 2,
            h: b[1],
            s: b[2],
            v: b[3],
            speed: b[4],
            direction: b[5],
            color_mode: b[7],
        }
    }

    pub fn bytes(&self) -> [u8; 8] {
        let mut b = [0u8; 8];
        b[0] = if self.enabled != 0 { 1 } else { 0 } | ((self.mode & 0x3F) << 2);
        b[1] = self.h;
        b[2] = self.s;
        b[3] = self.v.min(240);
        b[4] = self.speed;
        b[5] = self.direction.min(1);
        b[6] = 0;
        b[7] = self.color_mode.min(1);
        b
    }
}

/// Official Rainy75 V2 dot-matrix effect catalog (ids 1..11).
pub const MATRIX_MODES: [(&str, u8); 11] = [
    ("键影随行", 1),
    ("流光字牌", 2),
    ("心动节拍", 3),
    ("心之涟漪", 4),
    ("吃豆精灵", 5),
    ("长剑出鞘", 6),
    ("准星扩散", 7),
    ("准星旋转", 8),
    ("坦克大战", 9),
    ("天气万象", 10),
    ("细雨飘落", 11),
];

// ---------------------------------------------------------------- IPS colour screen (LCD gallery)

pub const IPS_W: u16 = 320;
pub const IPS_H: u16 = 172;
pub const IPS_BIN_BYTES: usize = 320 * 172 * 2;
pub const IPS_CHUNK: usize = 232;
pub const IPS_SLOTS: u8 = 4;

pub const IPS_QUERY: u8 = 0;
pub const IPS_BEGIN: u8 = 1;
pub const IPS_DATA: u8 = 2;
pub const IPS_END: u8 = 3;
pub const IPS_ABORT: u8 = 4;
pub const IPS_INFO: u8 = 10;
pub const IPS_LIST: u8 = 11;
pub const IPS_REMOVE: u8 = 12;

pub const IPS_OK: u8 = 0;
pub const IPS_SUM: u8 = 1;
pub const IPS_WRITE: u8 = 2;
pub const IPS_BUSY: u8 = 3;
pub const IPS_SPACE: u8 = 4;
pub const IPS_PARAM: u8 = 5;
pub const IPS_REPLACED: u8 = 6;
pub const IPS_NO_FILE: u8 = 7;
pub const IPS_NO_FS: u8 = 8;
pub const IPS_WAIT: u8 = 255;
pub const IPS_NO_IPS: u8 = 253;

/// LCD command frame: `BE 1A len sub a b c 00 data... sum16lo sum16hi ED`.
pub fn build_ips(sub: u8, a: u8, b: u8, c: u8, data: &[u8]) -> Vec<u8> {
    let len = 11 + data.len();
    let mut out = Vec::with_capacity(len);
    out.extend_from_slice(&[0xBE, 0x1A, len as u8, sub, a, b, c, 0]);
    out.extend_from_slice(data);
    let s = sum16(&out[3..]);
    out.push((s & 0xFF) as u8);
    out.push((s >> 8) as u8);
    out.push(0xED);
    out
}

/// LCD ACK reply is an E4/84 read response: data = [sub, status, value_lo, value_hi].
pub fn parse_ips_ack(buf: &[u8]) -> Option<(u8, u8, u16)> {
    let d = parse_read(buf, 0x84, 0)?;
    if d.len() != 4 {
        return None;
    }
    Some((d[0], d[1], u16::from_le_bytes([d[2], d[3]])))
}

/// CRC-16/CCITT (init 0xFFFF, polynomial 0x1021) used by LCD BEGIN/END.
pub fn ips_crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= (byte as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

pub fn ips_status_text(status: u8) -> &'static str {
    match status {
        0 => "屏幕操作完成",
        1 => "屏幕 CRC 或长度校验失败",
        2 => "屏幕存储写入失败",
        3 => "屏幕忙或上传尚未开始",
        4 => "屏幕空间不足，请选择空槽或删除旧素材",
        5 => "屏幕参数无效",
        6 => "已替换槽位素材",
        7 => "槽位为空",
        8 => "屏幕文件系统未就绪",
        253 => "未检测到液晶彩屏，请检查模块连接",
        255 => "屏幕等待中",
        _ => "屏幕返回未知状态",
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IpsFile {
    pub name: String,
    pub size: u32,
    pub slot: Option<u8>,
    pub ext: Option<String>,
}

impl IpsFile {
    pub fn ext_label(&self) -> &str {
        self.ext.as_deref().unwrap_or("FILE")
    }
}

/// Parse the newline separated LCD directory (`S1.BIN 110080`).
pub fn parse_ips_list(raw: &[u8], expected: usize) -> Result<Vec<IpsFile>, String> {
    let text = std::str::from_utf8(raw).map_err(|_| "屏幕文件列表格式错误".to_string())?;
    let text = text.trim_matches(|c| c == '\0' || c == ' ' || c == '\n' || c == '\r');
    let mut out = Vec::new();
    if !text.is_empty() {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let mut parts = line.split_whitespace();
            let name = parts.next().ok_or_else(|| "屏幕文件列表格式错误".to_string())?;
            let size = parts
                .next()
                .and_then(|s| s.parse::<u32>().ok())
                .ok_or_else(|| "屏幕文件列表格式错误".to_string())?;
            if parts.next().is_some() {
                return Err("屏幕文件列表格式错误".into());
            }
            let (slot, ext) = parse_ips_filename(name);
            out.push(IpsFile { name: name.to_string(), size, slot, ext });
        }
    }
    if out.len() != expected || out.iter().enumerate().any(|(i, f)| {
        out[..i].iter().any(|p| p.name == f.name)
    }) {
        return Err("屏幕文件列表数量或槽位不一致".into());
    }
    Ok(out)
}

fn parse_ips_filename(name: &str) -> (Option<u8>, Option<String>) {
    let bytes = name.as_bytes();
    if bytes.len() == 6 && (bytes[0] == b'S' || bytes[0] == b's') && (bytes[1] >= b'1' && bytes[1] <= b'4') && bytes[2] == b'.' {
        let ext = name[3..].to_ascii_uppercase();
        if ext == "BIN" || ext == "GIF" {
            return (Some(bytes[1] - b'0'), Some(ext));
        }
    }
    (None, None)
}

/// BEGIN payload: `S<slot>` + 6 spaces + `BIN|GIF`, u32 length LE, u16 CRC16 LE.
pub fn ips_begin_payload(slot: u8, ext: &str, data: &[u8]) -> Vec<u8> {
    let mut head = [b' '; 11];
    head[0] = b'S';
    head[1] = b'0' + slot;
    let e = ext.as_bytes();
    for (i, b) in e.iter().take(3).enumerate() {
        head[8 + i] = *b;
    }
    let mut out = Vec::with_capacity(17);
    out.extend_from_slice(&head);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&ips_crc16(data).to_le_bytes());
    out
}
