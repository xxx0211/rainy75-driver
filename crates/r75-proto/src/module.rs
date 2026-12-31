//! 模块位类型识别（旋钮 / IPS 屏幕 / 矩阵屏）。
//!
//! 模块位是键盘右上角那一个位置，三种选配件装同一个地方。固件只有一个字节告诉我们装了哪一类：
//! **参数 131（0x83）**，官方前端读法 `[131, 0, 1]`：
//!
//! | 131 | 官方含义 | 说明 |
//! | --- | --- | --- |
//! | 0 | `none` | 没装电子模块。**装旋钮时同样是 0**（旋钮是纯机械编码器，没有 ID） |
//! | 1 | `ips` | IPS 屏幕，再用参数 134 二次确认 |
//! | 2 | `matrix` | 矩阵屏，靠参数 54/55/56 的长度自证 |
//! | 其它 | 未知 | 官方打 `模块参数 0x83 返回未知类型` 并放弃 |
//!
//! 所以固件能自动认出屏幕和矩阵屏，**认不出旋钮**。

use crate::ips;

/// 模块类型参数
pub const P_MODULE_TYPE: u8 = 131;
/// 屏幕模块版本参数（与 `ips::P_VERSION` 是同一个）
pub const P_IPS_VERSION: u8 = ips::P_VERSION;

/// 矩阵屏灯位数
pub const MATRIX_LIGHTS: usize = 49;
/// 矩阵屏逐灯位 RGB 字节数（49 × 3）
pub const MATRIX_RGB_BYTES: usize = MATRIX_LIGHTS * 3;
/// 矩阵屏逐灯位静态标记字节数
pub const MATRIX_STATIC_BYTES: usize = MATRIX_LIGHTS;
/// 矩阵屏灯效参数字节数
pub const MATRIX_MODE_BYTES: usize = 8;

pub const T_NONE: u8 = 0;
pub const T_IPS: u8 = 1;
pub const T_MATRIX: u8 = 2;

/// 固件报告的模块位类型
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModuleKind {
    /// 131 = 0：空位（也可能是装了旋钮，固件分不出来）
    Absent,
    /// 131 = 1：IPS 屏幕
    Ips,
    /// 131 = 2：矩阵屏
    Matrix,
    /// 131 = 其它值：固件不认的类型
    Unknown(u8),
}

impl ModuleKind {
    pub fn code(self) -> u8 {
        match self {
            ModuleKind::Absent => T_NONE,
            ModuleKind::Ips => T_IPS,
            ModuleKind::Matrix => T_MATRIX,
            ModuleKind::Unknown(v) => v,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ModuleKind::Absent => "空位",
            ModuleKind::Ips => "IPS 屏幕",
            ModuleKind::Matrix => "矩阵屏",
            ModuleKind::Unknown(_) => "未知模块",
        }
    }

    /// 固件能不能替用户确认这一项的安装状态
    pub fn is_detectable(self) -> bool {
        matches!(self, ModuleKind::Ips | ModuleKind::Matrix)
    }
}

pub fn parse_type(byte: u8) -> ModuleKind {
    match byte {
        T_NONE => ModuleKind::Absent,
        T_IPS => ModuleKind::Ips,
        T_MATRIX => ModuleKind::Matrix,
        v => ModuleKind::Unknown(v),
    }
}

/// 矩阵屏灯效参数（参数 56，8 字节）
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MatrixMode {
    pub enabled: bool,
    pub mode: u8,
    pub speed: u8,
    pub direction: u8,
    pub color_mode: u8,
    pub raw: [u8; MATRIX_MODE_BYTES],
}

impl MatrixMode {
    pub fn name(&self) -> &'static str {
        match self.mode {
            1 => "静态",
            2 => "呼吸",
            3 => "彩虹",
            4 => "波浪",
            5 => "漩涡",
            6 => "流星",
            _ => "其它模式",
        }
    }
}

/// 解析参数 56
pub fn parse_matrix_mode(data: &[u8]) -> Result<MatrixMode, String> {
    if data.len() < MATRIX_MODE_BYTES {
        return Err(format!("矩阵屏灯效参数只有 {} 字节，应为 {}", data.len(), MATRIX_MODE_BYTES));
    }
    let mut raw = [0u8; MATRIX_MODE_BYTES];
    raw.copy_from_slice(&data[..MATRIX_MODE_BYTES]);
    Ok(MatrixMode {
        enabled: raw[0] & 0x01 != 0,
        mode: raw[0] >> 2,
        speed: raw[4],
        direction: raw[5],
        color_mode: raw[7],
        raw,
    })
}

/// 矩阵屏识别门槛：三组长度必须都对得上（官方 `assertMatrixBaseline` 的同款校验）
pub fn check_matrix_sizes(rgb: usize, statics: usize, mode: usize) -> Result<(), String> {
    if rgb != MATRIX_RGB_BYTES {
        return Err(format!("矩阵屏灯位数据 {rgb} 字节，应为 {MATRIX_RGB_BYTES}"));
    }
    if statics != MATRIX_STATIC_BYTES {
        return Err(format!("矩阵屏静态标记 {statics} 字节，应为 {MATRIX_STATIC_BYTES}"));
    }
    if mode != MATRIX_MODE_BYTES {
        return Err(format!("矩阵屏灯效参数 {mode} 字节，应为 {MATRIX_MODE_BYTES}"));
    }
    Ok(())
}

/// 131 读回来之后的结论（含给用户看的一句话）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleReport {
    pub kind: ModuleKind,
    /// 屏幕模块版本（131=1 且 134 确认时才填）
    pub ips_version: Option<[u8; 2]>,
    /// 矩阵屏灯效（131=2 且 56 读通时才填）
    pub matrix_mode: Option<MatrixMode>,
    /// 给界面显示的一句话
    pub note: String,
    /// 是否需要在界面上标为「异常」
    pub warn: bool,
}

impl ModuleReport {
    pub fn absent() -> Self {
        ModuleReport {
            kind: ModuleKind::Absent,
            ips_version: None,
            matrix_mode: None,
            note: "固件只报空位（装了旋钮也是这个结果，旋钮没有电子 ID）".into(),
            warn: false,
        }
    }

    pub fn ips(version: Option<[u8; 2]>) -> Self {
        let note = match version {
            Some(v) => format!("固件识别到 IPS 屏幕 · 模块固件 {}.{}", v[0], v[1]),
            None => "固件识别到 IPS 屏幕".to_string(),
        };
        ModuleReport { kind: ModuleKind::Ips, ips_version: version, matrix_mode: None, note, warn: false }
    }

    pub fn matrix(mode: Option<MatrixMode>) -> Self {
        let note = match mode {
            Some(m) => format!("固件识别到矩阵屏 · 49 灯位 · {}（模式 {}）", m.name(), m.mode),
            None => "固件识别到矩阵屏 · 49 灯位".to_string(),
        };
        ModuleReport { kind: ModuleKind::Matrix, ips_version: None, matrix_mode: mode, note, warn: false }
    }

    pub fn unknown(code: u8) -> Self {
        ModuleReport {
            kind: ModuleKind::Unknown(code),
            ips_version: None,
            matrix_mode: None,
            note: format!("固件返回未知模块类型 {code}，不猜也不写"),
            warn: true,
        }
    }

    pub fn broken(msg: String) -> Self {
        ModuleReport { kind: ModuleKind::Absent, ips_version: None, matrix_mode: None, note: msg, warn: true }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_values() {
        assert_eq!(parse_type(0), ModuleKind::Absent);
        assert_eq!(parse_type(1), ModuleKind::Ips);
        assert_eq!(parse_type(2), ModuleKind::Matrix);
        assert_eq!(parse_type(9), ModuleKind::Unknown(9));
        assert_eq!(ModuleKind::Matrix.name(), "矩阵屏");
        assert!(!ModuleKind::Absent.is_detectable());
        assert!(ModuleKind::Ips.is_detectable());
    }

    #[test]
    fn matrix_mode_parse() {
        let raw = [1u8 | (5 << 2), 0, 0, 0, 120, 1, 0, 2];
        let m = parse_matrix_mode(&raw).unwrap();
        assert!(m.enabled);
        assert_eq!(m.mode, 5);
        assert_eq!(m.speed, 120);
        assert_eq!(m.direction, 1);
        assert_eq!(m.color_mode, 2);
        assert_eq!(m.name(), "漩涡");
    }

    #[test]
    fn matrix_mode_rejects_short() {
        assert!(parse_matrix_mode(&[0, 0, 0]).is_err());
    }

    #[test]
    fn matrix_sizes() {
        assert!(check_matrix_sizes(147, 49, 8).is_ok());
        assert!(check_matrix_sizes(146, 49, 8).is_err());
        assert!(check_matrix_sizes(147, 48, 8).is_err());
        assert!(check_matrix_sizes(147, 49, 7).is_err());
    }

    #[test]
    fn reports_carry_notes() {
        let r = ModuleReport::ips(Some([1, 4]));
        assert!(r.note.contains("1.4"));
        assert!(!r.warn);
        let u = ModuleReport::unknown(7);
        assert!(u.warn);
        assert_eq!(u.kind, ModuleKind::Unknown(7));
        let a = ModuleReport::absent();
        assert!(a.note.contains("旋钮"));
    }
}
