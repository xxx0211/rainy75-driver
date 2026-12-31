//! 灯效层：固件灯效参数、静态逐键配色、矩阵灯与实时逐帧下发（RGB565）。
//!
//! * 参数 50（8 字节）：`[0]=开关|模式<<2, [1]=H, [2]=S, [3]=V(0..240), [4]=速度, [5]=方向, [6]=保留, [7]=配色模式`
//! * 参数 48（3×82 字节）：逐灯 RGB；参数 49（82 字节）：静态标记（1=保留静态色，0=恢复动态灯效）
//! * 参数 54/55/56：7×7 矩阵灯（49 个灯位）的 RGB / 静态标记 / 模式
//! * 参数 63（164 字节）：实时预览帧，82 个灯位 × RGB565 小端，写后不回包，官方按 30fps 推流

/// 灯位数（81 颗键 + 旋钮/Caps 联动灯位 46）
pub const LIGHTS: usize = 82;
/// Caps 主灯位
pub const CAPS_LIGHT: usize = 45;
/// Caps 联动灯位（必须与 45 号同色）
pub const CAPS_COMPANION: usize = 46;
/// 矩阵灯数量（7×7）
pub const MATRIX: usize = 49;

/// 预设灯效数量
pub const EFFECT_COUNT: usize = 34;

#[derive(Clone, Copy, Debug)]
pub struct Effect {
    pub id: u8,
    pub name: &'static str,
    pub desc: &'static str,
    pub group: &'static str,
    /// 是否支持速度参数
    pub speed: bool,
    /// 是否支持方向参数
    pub direction: bool,
    /// 是否支持饱和度
    pub saturation: bool,
}

const fn fx(id: u8, name: &'static str, desc: &'static str, group: &'static str, speed: bool, direction: bool, saturation: bool) -> Effect {
    Effect { id, name, desc, group, speed, direction, saturation }
}

/// 固件内置 34 种灯效（名称与说明取自官方驱动）
pub static EFFECTS: [Effect; EFFECT_COUNT] = [
    fx(1, "呼吸", "单色整体明暗呼吸", "基础", true, false, true),
    fx(2, "常亮浪潮", "常亮状态下涌现浪潮", "基础", true, true, false),
    fx(3, "黑夜浪潮", "黑夜状态下涌现浪潮", "基础", true, true, false),
    fx(4, "常亮风车", "常亮状态下三叶风车旋转", "基础", true, false, false),
    fx(5, "黑夜风车", "黑夜状态下三叶风车旋转", "基础", true, false, false),
    fx(6, "浓淡漩涡", "常亮状态下螺旋旋转", "基础", true, false, false),
    fx(7, "明暗漩涡", "黑夜状态下螺旋旋转", "基础", true, false, false),
    fx(8, "色相轮转", "全局单色循环流转", "基础", true, false, false),
    fx(9, "彩虹横流", "彩虹渐变自左向右", "彩虹", true, true, false),
    fx(10, "彩虹倾泻", "彩虹渐变自上而下", "彩虹", true, true, false),
    fx(11, "箭羽流光", "箭头光带滚动", "彩虹", true, true, false),
    fx(12, "彩虹归心", "彩虹由外向内收拢", "彩虹", true, false, false),
    fx(13, "双虹聚心", "双彩虹对冲聚合", "彩虹", true, false, false),
    fx(14, "彩虹风车", "彩虹风车绕中心旋转", "彩虹", true, false, false),
    fx(15, "彩虹漩涡", "彩虹螺旋绕中心旋转", "彩虹", true, false, false),
    fx(16, "双生风车", "左右半区各自转风车", "动感", true, false, false),
    fx(17, "繁花盛开", "双向对冲如花开", "动感", true, false, false),
    fx(18, "星雨慢闪", "随机单键变色的雨滴", "动感", true, false, false),
    fx(19, "彩豆雨落", "随机变色兼亮浓淡", "随机", true, false, false),
    fx(20, "色相摇摆", "色相左右钟摆推移", "随机", true, false, false),
    fx(21, "色相波涛", "色相波浪回涌", "随机", true, false, false),
    fx(22, "像素落雨", "随机点亮随机色", "随机", true, false, false),
    fx(23, "逐点流光", "沿灯带走线脉冲", "随机", true, false, false),
    fx(24, "分形脉冲", "分形填充向外脉冲", "随机", true, false, false),
    fx(25, "热力键图", "按下按键小范围亮起", "按键响应", false, false, true),
    fx(26, "弹无虚发", "打靶精准度反馈（打地鼠点击熄灭）", "按键响应", false, false, false),
    fx(27, "指尖微光", "单色轻触即亮渐隐", "按键响应", false, false, true),
    fx(28, "一触即发", "单色响应并色相偏移", "按键响应", false, false, false),
    fx(29, "十字追光", "同列同行十字响应", "按键响应", false, false, false),
    fx(30, "彩浪飞溅", "全彩由按键溅开", "按键响应", false, false, false),
    fx(31, "繁星点点", "随机星闪保持设定色", "星语", true, false, true),
    fx(32, "双色星语", "双色相随机星闪", "星语", true, false, false),
    fx(33, "常亮星语", "常亮状态下随机星闪", "星语", true, false, false),
    fx(34, "潺潺溪流", "按位置偏移的河流感", "星语", true, false, false),
];

pub fn effect(id: u8) -> Option<&'static Effect> {
    EFFECTS.iter().find(|e| e.id == id)
}

/// 灯效分组顺序
pub const EFFECT_GROUPS: [&str; 6] = ["基础", "彩虹", "动感", "随机", "按键响应", "星语"];

/// 固件灯效参数（参数 50）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightState {
    pub enabled: bool,
    pub mode: u8,
    pub h: u8,
    pub s: u8,
    pub v: u8,
    pub speed: u8,
    pub direction: u8,
    pub color_mode: u8,
}

impl Default for LightState {
    fn default() -> Self {
        LightState { enabled: true, mode: 9, h: 0, s: 255, v: 200, speed: 128, direction: 0, color_mode: 0 }
    }
}

impl LightState {
    pub fn encode(&self) -> [u8; 8] {
        let mode = self.mode.clamp(1, 34);
        [
            (if self.enabled { 1 } else { 0 }) | (mode << 2),
            self.h,
            self.s,
            self.v.min(240),
            self.speed,
            self.direction.min(1),
            0,
            self.color_mode.min(1),
        ]
    }

    pub fn decode(b: &[u8]) -> Self {
        if b.len() < 8 {
            return Self::default();
        }
        LightState {
            enabled: b[0] & 1 == 1,
            mode: ((b[0] >> 2) & 0x3F).clamp(1, 34),
            h: b[1],
            s: b[2],
            v: b[3].min(240),
            speed: b[4],
            direction: b[5].min(1),
            color_mode: b[7].min(1),
        }
    }

    pub fn effect_name(&self) -> &'static str {
        effect(self.mode).map(|e| e.name).unwrap_or("自定义")
    }
}

/// HSV → RGB（h/s/v 均为 0..255，对应官方滑杆刻度）
pub fn hsv_to_rgb(h: u8, s: u8, v: u8) -> (u8, u8, u8) {
    let hf = (h as f32 / 255.0) * 6.0;
    let sf = s as f32 / 255.0;
    let vf = v as f32 / 255.0;
    let c = vf * sf;
    let x = c * (1.0 - ((hf % 2.0) - 1.0).abs());
    let m = vf - c;
    let (r, g, b) = match hf as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (((r + m) * 255.0).round() as u8, ((g + m) * 255.0).round() as u8, ((b + m) * 255.0).round() as u8)
}

/// RGB565 编码（小端两字节）
pub fn rgb565(r: u8, g: u8, b: u8) -> u16 {
    ((r as u16 & 0xF8) << 8) | ((g as u16 & 0xFC) << 3) | ((b as u16) >> 3)
}

/// 实时帧：82 个灯位 × RGB565，Caps 联动位复制 45 号灯色
pub fn realtime_frame(colors: &[[u8; 3]; LIGHTS]) -> [u8; 164] {
    let mut frame = [0u8; 164];
    for i in 0..LIGHTS {
        let (r, g, b) = (colors[i][0], colors[i][1], colors[i][2]);
        let px = rgb565(r, g, b).to_le_bytes();
        frame[2 * i] = px[0];
        frame[2 * i + 1] = px[1];
    }
    // Caps 联动灯位始终跟随 45 号
    let caps = rgb565(colors[CAPS_LIGHT][0], colors[CAPS_LIGHT][1], colors[CAPS_LIGHT][2]).to_le_bytes();
    frame[2 * CAPS_COMPANION] = caps[0];
    frame[2 * CAPS_COMPANION + 1] = caps[1];
    frame
}

/// 静态逐灯配色（参数 48）：82 × RGB；同时把 46 号对齐到 45 号
pub fn static_colors(colors: &[[u8; 3]; LIGHTS]) -> [u8; 246] {
    let mut out = [0u8; 246];
    for i in 0..LIGHTS {
        out[3 * i] = colors[i][0];
        out[3 * i + 1] = colors[i][1];
        out[3 * i + 2] = colors[i][2];
    }
    out[3 * CAPS_COMPANION] = out[3 * CAPS_LIGHT];
    out[3 * CAPS_COMPANION + 1] = out[3 * CAPS_LIGHT + 1];
    out[3 * CAPS_COMPANION + 2] = out[3 * CAPS_LIGHT + 2];
    out
}

/// 静态标记（参数 49）：1=该灯位使用静态色，0=跟随动态灯效
pub fn static_flags(selected: &[bool; LIGHTS]) -> [u8; 82] {
    let mut out = [0u8; 82];
    for i in 0..LIGHTS {
        out[i] = if selected[i] { 1 } else { 0 };
    }
    out
}

/// 解析静态配色与标记：返回每灯颜色与是否静态
pub fn decode_static(rgb: &[u8], flags: &[u8]) -> ([[u8; 3]; LIGHTS], [bool; LIGHTS]) {
    let mut colors = [[0u8; 3]; LIGHTS];
    let mut stat = [false; LIGHTS];
    for i in 0..LIGHTS {
        if 3 * i + 2 < rgb.len() {
            colors[i] = [rgb[3 * i], rgb[3 * i + 1], rgb[3 * i + 2]];
        }
        stat[i] = flags.get(i).copied().unwrap_or(0) == 1;
    }
    (colors, stat)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_roundtrip() {
        let s = LightState { enabled: true, mode: 21, h: 10, s: 200, v: 240, speed: 33, direction: 1, color_mode: 1 };
        let enc = s.encode();
        assert_eq!(LightState::decode(&enc), s);
        assert_eq!(s.effect_name(), "色相波涛");
    }

    #[test]
    fn rgb565_pack() {
        assert_eq!(rgb565(0xFF, 0, 0), 0xF800);
        assert_eq!(rgb565(0, 0xFF, 0), 0x07E0);
        assert_eq!(rgb565(0, 0, 0xFF), 0x001F);
    }

    #[test]
    fn realtime_keeps_caps_pair() {
        let mut colors = [[0u8; 3]; LIGHTS];
        colors[CAPS_LIGHT] = [0xFF, 0, 0];
        let frame = realtime_frame(&colors);
        assert_eq!(frame[2 * CAPS_LIGHT], 0x00); // 0xF800 小端
        assert_eq!(frame[2 * CAPS_LIGHT + 1], 0xF8);
        assert_eq!(frame[2 * CAPS_COMPANION], frame[2 * CAPS_LIGHT]);
        assert_eq!(frame[2 * CAPS_COMPANION + 1], frame[2 * CAPS_LIGHT + 1]);
    }

    #[test]
    fn static_pack_matches_caps() {
        let mut colors = [[1u8, 2, 3]; LIGHTS];
        colors[CAPS_LIGHT] = [9, 8, 7];
        let out = static_colors(&colors);
        assert_eq!(&out[3 * CAPS_COMPANION..3 * CAPS_COMPANION + 3], &[9, 8, 7]);
        let mut sel = [false; LIGHTS];
        sel[3] = true;
        assert_eq!(static_flags(&sel)[3], 1);
    }
}
