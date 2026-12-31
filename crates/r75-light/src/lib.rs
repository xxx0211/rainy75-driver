//! 雨 75 V2 实时逐键灯效引擎（效果栈）。
//!
//! 与固件内置的 34 种灯效互补：固件灯效由键盘自己跑，这里的引擎把每一帧算成
//! 82 个灯位的颜色，走协议的「实时帧」通道（164 字节 RGB565）下发。
//!
//! 结构照 Wooting 那套「图层栈」做：底色层 + 两个前景层，每层独立选效果、配色、
//! 速度、方向、宽度与混合方式，逐层叠加。纯算法、无平台依赖，方便单测与预览。

use r75_proto::keys::KEYS;
pub use r75_proto::light::{CAPS_COMPANION, CAPS_LIGHT, LIGHTS};

/// 效果栈层数（底色 + 两个前景）
pub const LAYERS: usize = 3;
/// 同时记住的最近命中数（按键触发的效果用）
const HITS: usize = 12;

/// 灯位坐标（归一化到 0..1 的键面坐标）
#[derive(Clone, Copy, Debug)]
pub struct Lamp {
    pub light: usize,
    pub cx: f32,
    pub cy: f32,
}

/// 82 个灯位坐标，Caps 联动位与 Caps 键同位
pub fn layout() -> Vec<Lamp> {
    let mut out = Vec::with_capacity(LIGHTS);
    for k in KEYS.iter() {
        out.push(Lamp {
            light: k.light_index,
            cx: (k.x + k.w / 2.0) / 16.5,
            cy: (k.y + k.h / 2.0) / 6.25,
        });
    }
    let caps = out.iter().find(|l| l.light == CAPS_LIGHT).copied().unwrap_or(Lamp { light: 0, cx: 0.0, cy: 0.0 });
    out.push(Lamp { light: CAPS_COMPANION, cx: caps.cx, cy: caps.cy });
    out.sort_by_key(|l| l.light);
    out
}

/// 引擎可选的玩法（前 14 种原有，后 7 种照 Wooting / VIA 那套补的）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// 逐键底色：直接取 Rack::base 里每个灯位自己的颜色（Wooting 那种 per-key 底色）
    StaticBase,
    Breathing,
    RainbowFlow,
    HueSweep,
    Ripple,
    KeyGlow,
    Starfield,
    Wave,
    Windmill,
    Aurora,
    Fireworks,
    Comet,
    CrossBeam,
    TypingTrail,
    Sparkle,
    Scan,
    RingRipple,
    Snake,
    DigitalRain,
    Noise,
    Splash,
    AudioBars,
    /// 横向音浪：一整条随低频起伏的亮带
    AudioWave,
    /// 拍点闪：低频鼓点一到，整屏打一下
    BeatFlash,
    /// 等离子：三条正弦叠加的流动色块
    Plasma,
}

pub const EFFECT_ORDER: [Effect; 25] = [
    Effect::StaticBase,
    Effect::Breathing,
    Effect::RainbowFlow,
    Effect::Wave,
    Effect::Scan,
    Effect::Ripple,
    Effect::RingRipple,
    Effect::KeyGlow,
    Effect::TypingTrail,
    Effect::Splash,
    Effect::CrossBeam,
    Effect::HueSweep,
    Effect::Comet,
    Effect::Starfield,
    Effect::Sparkle,
    Effect::Windmill,
    Effect::Aurora,
    Effect::Fireworks,
    Effect::Snake,
    Effect::DigitalRain,
    Effect::Noise,
    Effect::AudioBars,
    Effect::AudioWave,
    Effect::BeatFlash,
    Effect::Plasma,
];

impl Effect {
    pub fn name(self) -> &'static str {
        match self {
            Effect::StaticBase => "逐键底色",
            Effect::Breathing => "呼吸",
            Effect::RainbowFlow => "彩虹流动",
            Effect::HueSweep => "色相横扫",
            Effect::Ripple => "中心波纹",
            Effect::KeyGlow => "触键微光",
            Effect::TypingTrail => "打字拖尾",
            Effect::CrossBeam => "十字追光",
            Effect::Starfield => "繁星闪烁",
            Effect::Wave => "波浪涌动",
            Effect::Windmill => "风车旋转",
            Effect::Aurora => "极光漫游",
            Effect::Fireworks => "按键烟花",
            Effect::Comet => "流星拖尾",
            Effect::Sparkle => "随机星火",
            Effect::Scan => "扫描光带",
            Effect::RingRipple => "同心涟漪",
            Effect::Snake => "贪吃蛇",
            Effect::DigitalRain => "数字雨",
            Effect::Noise => "云雾噪波",
            Effect::Splash => "按键水花",
            Effect::AudioBars => "音频律动",
            Effect::AudioWave => "横向音浪",
            Effect::BeatFlash => "拍点闪光",
            Effect::Plasma => "等离子",
        }
    }

    pub fn desc(self) -> &'static str {
        match self {
            Effect::StaticBase => "用「逐键配色」里给每个键单独设的颜色当底，上层效果盖在上面",
            Effect::Breathing => "整体明暗呼吸，适合垫在单色上",
            Effect::RainbowFlow => "彩虹横向流动",
            Effect::HueSweep => "单色色相从一侧扫到另一侧",
            Effect::Ripple => "从键盘中心向外扩散的同心波纹",
            Effect::KeyGlow => "按下的键亮起并缓慢熄灭",
            Effect::TypingTrail => "按过的键留下渐隐拖尾",
            Effect::CrossBeam => "按键所在行列十字点亮",
            Effect::Starfield => "随机灯位闪烁星光",
            Effect::Wave => "明暗波峰沿键盘滚动",
            Effect::Windmill => "三叶风车绕中心旋转",
            Effect::Aurora => "多色极光缓慢漫游",
            Effect::Fireworks => "按键处爆开随机烟花",
            Effect::Comet => "光点沿行扫动留下拖尾",
            Effect::Sparkle => "稀疏星火随机点亮",
            Effect::Scan => "一条光带左右来回扫（Knight Rider 那种）",
            Effect::RingRipple => "按下的键向外荡开一圈涟漪",
            Effect::Snake => "一条蛇沿键位蛇形游走",
            Effect::DigitalRain => "每列落下数据雨，头部亮尾巴渐隐",
            Effect::Noise => "柔和流动的云雾，铺垫背景最合适",
            Effect::Splash => "按下瞬间从键位炸开一朵水花",
            Effect::AudioBars => "跟着系统声音跳，低频在左高频在右",
            Effect::AudioWave => "把频谱摊成一条亮带，中间最亮，像水面跟着鼓点起伏",
            Effect::BeatFlash => "检测低频鼓点，每来一下整屏打一记闪光",
            Effect::Plasma => "三条正弦交叠的流动色块，速度越慢越像液体",
        }
    }

    /// 是否依赖按键输入
    pub fn needs_keys(self) -> bool {
        matches!(
            self,
            Effect::KeyGlow
                | Effect::TypingTrail
                | Effect::CrossBeam
                | Effect::Fireworks
                | Effect::RingRipple
                | Effect::Splash
        )
    }

    /// 是否依赖音频输入
    pub fn needs_audio(self) -> bool {
        matches!(self, Effect::AudioBars | Effect::AudioWave | Effect::BeatFlash)
    }
}

/// 图层混合方式
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    /// 覆盖（后层盖掉前层）
    Over,
    /// 相加（发光叠加）
    Add,
    /// 取更亮的
    Max,
    /// 滤色（更柔和的加）
    Screen,
}

pub const BLENDS: [Blend; 4] = [Blend::Over, Blend::Add, Blend::Max, Blend::Screen];

impl Blend {
    pub fn name(self) -> &'static str {
        match self {
            Blend::Over => "覆盖",
            Blend::Add => "相加",
            Blend::Max => "取亮",
            Blend::Screen => "滤色",
        }
    }
}

/// 一层效果
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub effect: Effect,
    pub on: bool,
    /// 主色色相 0..1
    pub hue: f32,
    /// 副色色相 0..1（渐变 / 双色效果用）
    pub hue2: f32,
    /// 饱和度 0..1
    pub sat: f32,
    /// 本层亮度 0..1
    pub level: f32,
    /// 速度 0.2..3.0
    pub speed: f32,
    /// 方向（true = 反向）
    pub reverse: bool,
    /// 混合方式
    pub blend: Blend,
    /// 宽度 / 密度 0.05..0.6（扫描条宽、涟漪环宽、蛇身长、雨尾长）
    pub width: f32,
    /// 时间相位（秒 -4..4）：同一个效果放两层时错开拍子，不是叠影而是错拍
    pub phase: f32,
    /// 图案平移（-0.5..0.5）：让图案在键盘面上整体错开位置
    pub pan: f32,
    /// 音频跟随频段：0 全频 / 1 低频 / 2 中频 / 3 高频
    pub band: u8,
}

impl Default for Layer {
    fn default() -> Self {
        Layer {
            effect: Effect::Breathing,
            on: false,
            hue: 0.58,
            hue2: 0.86,
            sat: 0.85,
            level: 0.8,
            speed: 1.0,
            reverse: false,
            blend: Blend::Add,
            width: 0.12,
            phase: 0.0,
            pan: 0.0,
            band: 0,
        }
    }
}

/// 一套配色（照 Wooting 的预设配色板）
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub name: &'static str,
    pub hue: f32,
    pub hue2: f32,
    pub sat: f32,
}

pub const PALETTES: [Palette; 8] = [
    Palette { name: "冰蓝", hue: 0.55, hue2: 0.62, sat: 0.80 },
    Palette { name: "彩虹", hue: 0.00, hue2: 0.66, sat: 0.95 },
    Palette { name: "海波", hue: 0.50, hue2: 0.58, sat: 0.75 },
    Palette { name: "烈焰", hue: 0.02, hue2: 0.11, sat: 0.92 },
    Palette { name: "迈阿密", hue: 0.88, hue2: 0.47, sat: 0.85 },
    Palette { name: "清风", hue: 0.42, hue2: 0.52, sat: 0.60 },
    Palette { name: "纯白", hue: 0.00, hue2: 0.00, sat: 0.00 },
    Palette { name: "黏土", hue: 0.08, hue2: 0.05, sat: 0.35 },
];


/// 一套现成的三层配置（点一下就整键盘换风格）
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub name: &'static str,
    pub desc: &'static str,
    pub layers: [Layer; LAYERS],
    pub brightness: f32,
}

const fn lay(effect: Effect, on: bool, hue: f32, hue2: f32, sat: f32, level: f32, speed: f32, blend: Blend, width: f32) -> Layer {
    Layer { effect, on, hue, hue2, sat, level, speed, reverse: false, blend, width, phase: 0.0, pan: 0.0, band: 0 }
}

/// 带相位 / 平移 / 频段的层构造（主题里错开叠法用）
#[allow(clippy::too_many_arguments)]
const fn layx(
    effect: Effect,
    on: bool,
    hue: f32,
    hue2: f32,
    sat: f32,
    level: f32,
    speed: f32,
    blend: Blend,
    width: f32,
    phase: f32,
    pan: f32,
    band: u8,
) -> Layer {
    Layer { effect, on, hue, hue2, sat, level, speed, reverse: false, blend, width, phase, pan, band }
}

pub const THEMES: [Theme; 6] = [
    Theme {
        name: "霓虹涟漪",
        desc: "冰蓝打底，按一下荡开一圈霓虹环",
        layers: [
            lay(Effect::StaticBase, true, 0.55, 0.60, 0.72, 0.40, 1.0, Blend::Over, 0.10),
            lay(Effect::RingRipple, true, 0.52, 0.58, 1.00, 1.00, 1.7, Blend::Add, 0.12),
            layx(Effect::Breathing, true, 0.50, 0.56, 0.80, 0.26, 0.8, Blend::Screen, 0.12, 1.9, 0.0, 0),
        ],
        brightness: 1.0,
    },
    Theme {
        name: "星环",
        desc: "深蓝云雾里缓慢闪烁的星点，最像 EVO75 那个氛围",
        layers: [
            lay(Effect::StaticBase, true, 0.58, 0.62, 0.60, 0.42, 1.0, Blend::Over, 0.10),
            lay(Effect::Noise, true, 0.55, 0.62, 0.80, 0.75, 0.55, Blend::Screen, 0.30),
            layx(Effect::Starfield, true, 0.00, 0.08, 0.15, 0.85, 0.7, Blend::Add, 0.12, 1.35, 0.14, 0),
        ],
        brightness: 0.95,
    },
    Theme {
        name: "冷静呼吸",
        desc: "整键盘一起缓慢呼吸，打字时那个键单独亮一下",
        layers: [
            lay(Effect::Breathing, true, 0.55, 0.60, 0.75, 0.85, 0.55, Blend::Over, 0.30),
            lay(Effect::KeyGlow, true, 0.52, 0.56, 0.95, 0.55, 1.0, Blend::Add, 0.12),
            // 第二层呼吸错开半个周期：两层交替，呼吸的谷不会真的变黑
            layx(Effect::Breathing, true, 0.52, 0.58, 0.85, 0.30, 0.55, Blend::Screen, 0.12, 1.15, 0.0, 0),
        ],
        brightness: 0.9,
    },
    Theme {
        name: "打字机",
        desc: "暗底暖光，按过的键留一道拖尾，敲击有水花",
        layers: [
            lay(Effect::StaticBase, true, 0.08, 0.10, 0.20, 0.18, 1.0, Blend::Over, 0.10),
            lay(Effect::TypingTrail, true, 0.07, 0.10, 0.85, 1.00, 1.0, Blend::Add, 0.12),
            lay(Effect::Splash, true, 0.05, 0.12, 0.70, 0.55, 1.6, Blend::Screen, 0.10),
        ],
        brightness: 1.0,
    },
    Theme {
        name: "鼓点",
        desc: "跟着音乐走：鼓点一到整屏打闪，音浪跟着起伏",
        layers: [
            lay(Effect::StaticBase, true, 0.96, 0.02, 0.45, 0.22, 1.0, Blend::Over, 0.10),
            lay(Effect::BeatFlash, true, 0.98, 0.05, 0.90, 1.00, 1.0, Blend::Add, 0.12),
            layx(Effect::AudioWave, true, 0.52, 0.60, 0.95, 0.85, 1.0, Blend::Screen, 0.20, 0.0, 0.0, 1),
        ],
        brightness: 1.0,
    },
    Theme {
        name: "极光",
        desc: "青紫色带缓慢游走，叠一层等离子液体感",
        layers: [
            lay(Effect::Aurora, true, 0.44, 0.62, 0.85, 0.75, 0.6, Blend::Over, 0.30),
            layx(Effect::Plasma, true, 0.55, 0.75, 0.80, 0.45, 0.45, Blend::Screen, 0.25, 0.85, -0.22, 0),
            lay(Effect::Sparkle, false, 0.0, 0.1, 0.2, 0.6, 1.0, Blend::Add, 0.12),
        ],
        brightness: 1.0,
    },
];

/// 效果栈
#[derive(Clone, Debug)]
pub struct Rack {
    pub layers: [Layer; LAYERS],
    /// 总亮度 0.05..1.0
    pub brightness: f32,
    /// 按键余晖（0..1，指数衰减）
    pub glow: [f32; LIGHTS],
    /// 最近命中：(时间, 灯位)
    hits: [(f32, usize); HITS],
    hit_n: usize,
    /// 上一帧按键状态，用于取按下沿
    prev: [bool; 81],
    /// 平滑后的 16 段音频能量
    pub bands: [f32; 16],
    /// 总音频能量
    pub audio_level: f32,
    /// 拍点强度 0..1（低频突增时打满，然后衰减）
    pub beat: f32,
    /// 低频滑动均值与冷却，用于判断「这一下是不是鼓点」
    low_avg: f32,
    beat_cool: f32,
    /// 逐键底色（82 个灯位各自的颜色），Effect::StaticBase 层直接用
    pub base: [[u8; 3]; LIGHTS],
    /// 时间基准：长时间运行时把 t 折回 0..1800，避免 f32 精度掉光导致动画卡顿
    t0: f32,
    /// 蛇行走的灯位顺序
    path: Vec<usize>,
    lamps: Vec<Lamp>,
}

impl Default for Rack {
    fn default() -> Self {
        let lamps = layout();
        let mut path: Vec<usize> = lamps.iter().map(|l| l.light).collect();
        // 按行蛇形排序：同一行内 x 交替升降
        path.sort_by(|a, b| {
            let la = lamps.iter().find(|l| l.light == *a).unwrap();
            let lb = lamps.iter().find(|l| l.light == *b).unwrap();
            let ra = (la.cy * 10.0) as i32;
            let rb = (lb.cy * 10.0) as i32;
            ra.cmp(&rb).then(if ra % 2 == 0 {
                la.cx.partial_cmp(&lb.cx).unwrap_or(std::cmp::Ordering::Equal)
            } else {
                lb.cx.partial_cmp(&la.cx).unwrap_or(std::cmp::Ordering::Equal)
            })
        });
        let mut layers = [Layer::default(); LAYERS];
        layers[0] = Layer { effect: Effect::Breathing, on: true, level: 0.55, blend: Blend::Over, ..Layer::default() };
        layers[1] = Layer { effect: Effect::Wave, on: true, level: 0.75, blend: Blend::Add, width: 0.35, ..Layer::default() };
        layers[2] = Layer { on: false, ..Layer::default() };
        Rack {
            layers,
            brightness: 0.9,
            glow: [0.0; LIGHTS],
            hits: [(-1.0e3, 0); HITS],
            hit_n: 0,
            prev: [false; 81],
            bands: [0.0; 16],
            audio_level: 0.0,
            beat: 0.0,
            low_avg: 0.0,
            beat_cool: 0.0,
            base: [[0u8; 3]; LIGHTS],
            t0: 0.0,
            path,
            lamps,
        }
    }
}

impl Rack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn lamps(&self) -> &[Lamp] {
        &self.lamps
    }

    /// 喂一段音频能量（16 段，0..1），内部做平滑
    /// 外部时钟往回拨（UI 定时折回）时同步基准，保证相对时间连续
    pub fn rebase(&mut self, k: f32) {
        self.t0 -= k;
        for h in self.hits.iter_mut() {
            h.0 -= k;
        }
    }

    pub fn feed_audio(&mut self, bands: &[f32; 16]) {
        // 拍点检测：只看低频（前 3 段），跟滑动均值比突然高出一截就算一拍
        let low = (bands[0] + bands[1] + bands[2]) / 3.0;
        if low.is_finite() {
            let low = low.clamp(0.0, 1.0);
            // 同时要求「比均值高出一截」和「绝对能量够大」，避免刚开始几帧的冷启动误判
            if self.low_avg > 0.05 && low > (self.low_avg * 1.35 + 0.08) && low > 0.35 && self.beat_cool <= 0.0 {
                self.beat = 1.0;
                self.beat_cool = 0.14;
            }
            self.low_avg = self.low_avg * 0.92 + low * 0.08;
        }
        for (i, b) in bands.iter().enumerate() {
            let target = b.clamp(0.0, 1.0);
            // 上升快、回落慢，像真的电平表
            let k = if target > self.bands[i] { 0.55 } else { 0.12 };
            self.bands[i] += (target - self.bands[i]) * k;
        }
        let sum: f32 = self.bands.iter().sum();
        self.audio_level = (sum / 16.0).clamp(0.0, 1.0);
    }

    /// 记录按下沿：产出余晖与命中点
    fn update_hits(&mut self, t: f32, dt: f32, keys_down: &[bool; 81]) {
        let decay = (-dt * 3.2).exp();
        for g in self.glow.iter_mut() {
            *g *= decay;
        }
        for k in KEYS.iter() {
            let down = keys_down.get(k.key_index).copied().unwrap_or(false);
            if down && !self.prev.get(k.key_index).copied().unwrap_or(false) {
                self.glow[k.light_index] = 1.0;
                self.hits[self.hit_n % HITS] = (t, k.light_index);
                self.hit_n = self.hit_n.wrapping_add(1);
            }
            self.prev[k.key_index] = down;
        }
        self.glow[CAPS_COMPANION] = self.glow[CAPS_LIGHT];
    }

    /// 所有命中里对本灯贡献最强的那个：(年龄秒, 距离)。
    /// 多个键同时按下时，每个灯各自挑最近的源头，于是会同时看到好几圈涟漪。
    fn best_hit(&self, t: f32, l: &Lamp, w: f32) -> (f32, f32) {
        let mut best = (99.0f32, 9.0f32);
        let mut best_score = 0.0f32;
        for (when, light) in self.hits.iter() {
            if *when < -1.0 {
                continue;
            }
            let age = (t - *when).max(0.0);
            if age > 2.5 {
                continue;
            }
            let src = match self.lamps.iter().find(|x| x.light == *light) {
                Some(s) => s,
                None => continue,
            };
            let dx = l.cx - src.cx;
            let dy = l.cy - src.cy;
            let d = (dx * dx + dy * dy).sqrt();
            // 环已经扫过这个灯，或者这个灯离源很远，贡献就低
            let r = age * 0.55;
            let band = (1.0 - ((d - r).abs() / w)).max(0.0);
            let score = band * (1.0 / (1.0 + r));
            if score > best_score {
                best_score = score;
                best = (age, d);
            }
        }
        best
    }

    /// 渲染一帧；`t` 为单调递增秒数，`dt` 为距上一帧的秒数
    pub fn render(&mut self, t: f32, dt: f32, keys_down: &[bool; 81]) -> [[u8; 3]; LIGHTS] {
        // t 是程序启动以来的绝对秒数。跑上几天后 f32 的秒精度只剩零点几秒，
        // 动画会一格一格跳；这里每 1800 秒把基准前移一次，逻辑始终在小数值上算。
        if t - self.t0 > 1800.0 {
            let k = ((t - self.t0) / 1800.0).floor() * 1800.0;
            self.t0 += k;
            for h in self.hits.iter_mut() {
                h.0 -= k;
            }
        }
        let t = t - self.t0;
        let dtc = dt.clamp(0.0, 0.1);
        // 拍点闪一下之后自己衰减回去
        if self.beat > 0.0 {
            self.beat = (self.beat - dtc * 3.2).max(0.0);
        }
        self.beat_cool = (self.beat_cool - dtc).max(0.0);
        self.update_hits(t, dtc, keys_down);
        let mut out = [[0u8; 3]; LIGHTS];
        // 亮度拖到 0 就该真的全灭，不要留蚊子光
        let global = self.brightness.clamp(0.0, 1.0);
        let caps_glow_light = self.glow[CAPS_LIGHT];

        for l in self.lamps.iter() {
            let down = KEYS
                .iter()
                .find(|k| k.light_index == l.light)
                .map(|k| keys_down.get(k.key_index).copied().unwrap_or(false))
                .unwrap_or(false);
            let glow = if l.light == CAPS_COMPANION { caps_glow_light } else { self.glow[l.light] };
            let (hit_age, hit_dist) = self.best_hit(t, l, 0.10);
            let base_rgb = self.base[l.light];
            let mut acc = [0f32; 3];
            for layer in self.layers.iter() {
                if !layer.on || layer.level <= 0.001 {
                    continue;
                }
                let c = shade(layer, l, base_rgb, t, glow, down, hit_age, hit_dist, &self.bands, self.audio_level, self.beat);
                for i in 0..3 {
                    acc[i] = blend_ch(acc[i], c[i], layer.blend);
                }
            }
            out[l.light] = [
                (acc[0] * 255.0 * global).clamp(0.0, 255.0) as u8,
                (acc[1] * 255.0 * global).clamp(0.0, 255.0) as u8,
                (acc[2] * 255.0 * global).clamp(0.0, 255.0) as u8,
            ];
        }
        out[CAPS_COMPANION] = out[CAPS_LIGHT];
        out
    }
}

/// 通道混合（输入输出均为 0..1）
fn blend_ch(a: f32, b: f32, mode: Blend) -> f32 {
    match mode {
        Blend::Over => b,
        Blend::Add => (a + b).min(1.0),
        Blend::Max => a.max(b),
        Blend::Screen => 1.0 - (1.0 - a) * (1.0 - b),
    }
}

fn hsv(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(1.0);
    let sector = (h * 6.0).floor();
    let f = h * 6.0 - sector;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match sector as i32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8]
}

fn hash01(n: u32) -> f32 {
    let mut x = n.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    x ^= x >> 15;
    x = x.wrapping_mul(2_246_822_519);
    x ^= x >> 13;
    (x & 0xFFFFFF) as f32 / 16_777_215.0
}

/// 单层单灯着色，输出 0..1 的 RGB
fn shade(
    layer: &Layer,
    l: &Lamp,
    base_rgb: [u8; 3],
    t: f32,
    glow: f32,
    down: bool,
    hit_age: f32,
    hit_dist: f32,
    bands: &[f32; 16],
    audio_level: f32,
    beat: f32,
) -> [f32; 3] {
    let sp = layer.speed.max(0.05);
    // 每层独立相位：同一个效果放两层时错开拍子
    let t = t + layer.phase.clamp(-8.0, 8.0);
    // 每层独立平移：图案在键盘面上整体错开位置（超出的部分绕回，不留空档）
    let cx = wrap01(l.cx + layer.pan * 0.85);
    let cy = wrap01(l.cy + layer.pan * 0.55);
    // 方向只影响横向进度
    let x = if layer.reverse { 1.0 - cx } else { cx };
    let y = cy;
    let base = if layer.reverse { layer.hue2 } else { layer.hue };
    let alt = if layer.reverse { layer.hue } else { layer.hue2 };
    let sat = layer.sat.clamp(0.0, 1.0);
    let lv = layer.level.clamp(0.0, 1.0);
    // 音频层可以只听某一段：该段没声音时这层整片暗下去，图层不会一起起伏
    let gate = match layer.band {
        1 => (band_mean(bands, 0, 4) * 2.0).clamp(0.0, 1.0),
        2 => (band_mean(bands, 4, 11) * 2.2).clamp(0.0, 1.0),
        3 => (band_mean(bands, 11, 16) * 3.0).clamp(0.0, 1.0),
        _ => 1.0,
    };
    let aud = audio_level * gate;
    let w = layer.width.clamp(0.02, 0.9);
    let dx = l.cx - 0.5;
    let dy = l.cy - 0.42;
    let dist = (dx * dx + dy * dy).sqrt();

    let v: f32 = match layer.effect {
        Effect::StaticBase => {
            // 逐键底色：整层直接用每个灯位自己的颜色，不再按色相算
            let b = base_rgb;
            return [
                (b[0] as f32 / 255.0) * lv,
                (b[1] as f32 / 255.0) * lv,
                (b[2] as f32 / 255.0) * lv,
            ];
        }
        Effect::Breathing => lv * (0.35 + 0.65 * (t * sp * 1.6).sin().abs()),
        Effect::RainbowFlow => {
            let hue = x * 1.2 - t * sp * 0.22;
            let v = lv * (0.7 + 0.3 * (t * sp * 2.0).sin());
            return to01(hsv(hue, sat, v));
        }
        Effect::HueSweep => {
            let c = (t * sp * 0.25) % 1.4 - 0.2;
            let k = (1.0 - ((x - c).abs() / w.max(0.05))).max(0.0);
            let hue = base + 0.12 * (x - 0.5);
            return to01(hsv(hue, sat * (0.35 + 0.65 * k), lv * (0.15 + 0.85 * k)));
        }
        Effect::Ripple => {
            let wave = ((dist * 9.0 - t * sp * 3.0).sin() * 0.5 + 0.5).powi(3);
            lv * (0.12 + 0.7 * wave) + lv * 0.6 * glow
        }
        Effect::RingRipple => {
            // 按下的键向外荡开的环：环半径随时间长大，越远越暗
            if hit_age > 2.2 {
                lv * 0.05
            } else {
                let r = hit_age * sp * 0.55;
                // 平滑核：环的边缘用 smoothstep 收，不会出现一圈生硬的边
                let band = ring_kernel(hit_dist - r, w.max(0.04));
                let fade = 1.0 / (1.0 + 3.0 * r);
                lv * (0.06 + 0.95 * band * fade) + lv * 0.35 * glow
            }
        }
        Effect::KeyGlow => lv * (0.06 + 0.94 * glow) + if down { lv * 0.15 } else { 0.0 },
        Effect::TypingTrail => lv * (0.05 + 0.95 * glow),
        Effect::CrossBeam => {
            let scan = (t * sp * 0.6) % 1.0;
            let band = (1.0 - ((x - scan).abs() / w.max(0.05))).max(0.0);
            lv * (0.08 + 0.45 * band) + lv * 0.8 * glow
        }
        Effect::Starfield => {
            let n = (l.light as u32 * 97).wrapping_add(13);
            let phase = hash01(n);
            let tw = ((t * sp * 1.8 + phase * 6.283).sin() * 0.5 + 0.5).powi(6);
            lv * (0.05 + 0.9 * tw) + lv * 0.4 * glow
        }
        Effect::Wave => {
            let wv = ((x * 6.0 - t * sp * 1.8).sin() * 0.5 + 0.5).powi(2);
            lv * (0.12 + 0.85 * wv)
        }
        Effect::Windmill => {
            let ang = t * sp * 1.2;
            let a = dy.atan2(dx) + ang;
            let vv = (a * 3.0).sin() * 0.5 + 0.5;
            let hue = base + 0.33 * vv;
            return to01(hsv(hue, sat, lv * (0.18 + 0.8 * vv)));
        }
        Effect::Aurora => {
            let a = (x * 3.0 + t * sp * 0.35).sin();
            let b = (y * 5.0 - t * sp * 0.5).cos();
            let hue = base + 0.25 * a + 0.1 * b;
            return to01(hsv(hue, sat * 0.9, lv * (0.25 + 0.7 * (0.5 + 0.5 * a * b))));
        }
        Effect::Fireworks => {
            if hit_age > 1.6 {
                lv * 0.05
            } else {
                let burst = ((hit_dist * 7.0 - hit_age * sp * 4.0).sin() * 0.5 + 0.5).powi(4);
                let fade = 1.0 - (hit_age / 1.6);
                lv * (0.05 + 0.9 * burst * fade) + lv * 0.4 * glow
            }
        }
        Effect::Comet => {
            let head = (t * sp * 0.9) % 1.4 - 0.1;
            let tail = ring_kernel(x - head, w.max(0.06));
            lv * (0.06 + 0.92 * tail)
        }
        Effect::Sparkle => {
            let n = ((t * sp * 6.0) as u32).wrapping_mul(31).wrapping_add(l.light as u32);
            let on = hash01(n) > 0.86;
            lv * if on { 1.0 } else { 0.08 }
        }
        Effect::Scan => {
            // 三角形往返：0 → 1 → 0
            let p0 = (t * sp * 0.45) % 2.0;
            let p = if p0 > 1.0 { 2.0 - p0 } else { p0 };
            let band = ring_kernel(x - p, w.max(0.02));
            lv * (0.04 + 0.96 * band)
        }
        Effect::Snake => {
            // 沿蛇形路径前进的一条蛇，身长由 width 决定
            let n = 82.0;
            let head = ((t * sp * 0.35) % 1.0) * n;
            let pos = (l.light as f32) % n;
            let mut d = head - pos;
            if d < 0.0 {
                d += n;
            }
            let body = (w * n).max(1.0);
            if d < body {
                let k = 1.0 - d / body;
                lv * (0.15 + 0.85 * k)
            } else {
                lv * 0.04
            }
        }
        Effect::DigitalRain => {
            // 每列一个下落头，头部亮、尾巴渐隐
            let col = (cx * 22.0).round() as u32;
            let phase = hash01(col.wrapping_mul(7919));
            let span = y.max(0.001) + 0.35;
            let head = ((t * sp * 0.5 + phase * 1.9) % 1.9) - 0.25;
            let tail = w.max(0.06) * 2.2;
            let diff = head - span;
            if diff >= 0.0 && diff < tail {
                let k = 1.0 - diff / tail;
                let head_boost = if diff < 0.05 { 1.0 } else { 0.0 };
                lv * (0.05 + 0.9 * k * k + 0.35 * head_boost)
            } else {
                lv * 0.03
            }
        }
        Effect::Noise => {
            // 三层叠加的柔和云雾
            let s = sp * 0.25;
            let n = vnoise(x * 3.0 + t * s, y * 3.0 - t * s * 0.7) * 0.6
                + vnoise(x * 6.0 - t * s * 1.3, y * 6.0 + t * s) * 0.3
                + vnoise(x * 11.0 + t * s, y * 11.0 - t * s) * 0.1;
            lv * (0.05 + n.clamp(0.0, 1.0) * 1.15)
        }
        Effect::Splash => {
            if hit_age > 0.45 {
                lv * 0.05
            } else {
                let r = hit_age * sp * 1.6;
                let band = ring_kernel(hit_dist - r, 0.10);
                let fade = 1.0 - hit_age / 0.45;
                lv * (0.03 + band * fade)
            }
        }
        Effect::AudioWave => {
            // 横向音浪：按列取段，越靠中间越亮，像水面被声音顶起来
            let col = ((l.cx * 15.0).round() as usize).min(15);
            let e = bands[col] * gate;
            let center = 1.0 - ((l.cy - 0.5).abs() * 1.6).min(1.0);
            lv * (0.05 + e * (0.35 + 0.65 * center)) * 1.25 + lv * 0.15 * aud
        }
        Effect::BeatFlash => {
            // 拍点闪：鼓点落下整屏打一下，边缘略暗
            let b = beat.clamp(0.0, 1.0);
            let edge = 1.0 - dist * 0.5;
            lv * (0.06 + 1.05 * b * b * edge)
        }
        Effect::Plasma => {
            // 三条正弦叠加出的流动色块
            let a = (x * 4.2 + t * sp * 0.55).sin();
            let b2 = (y * 5.5 - t * sp * 0.42).cos();
            let c = ((x + y) * 3.1 + t * sp * 0.75).sin();
            let vv = ((a + b2 + c) / 3.0) * 0.5 + 0.5;
            let hue = base + 0.32 * vv;
            return to01(hsv(hue, sat * 0.92, lv * (0.16 + 0.9 * vv)));
        }
        Effect::AudioBars => {
            let col = ((l.cx * 15.0).round() as usize).min(15);
            let e = bands[col] * gate;
            // 标准柱状图：从下往上长，能量越高柱子越高
            let h = ((l.cy - 0.30) / 0.72).clamp(0.0, 1.0); // 0 = 最上排，1 = 最下排
            let height = 1.0 - h; // 从底往上数的高度
            let covered = if height < e { 1.0 } else { 0.0 };
            let tip = if (height - e).abs() < 0.12 { 0.4 } else { 0.0 };
            lv * (0.04 + covered * (0.45 + 0.55 * e) + tip) + lv * 0.18 * aud
        }
    };

    let hue = match layer.effect {
        Effect::TypingTrail => base + 0.08 * glow,
        Effect::CrossBeam | Effect::Ripple => base,
        _ => base + (alt - base) * (1.0 - v.min(1.0)) * 0.35,
    };
    to01(hsv(hue, sat, v.clamp(0.0, 1.0)))
}

/// 取一段频带的平均能量
fn band_mean(bands: &[f32; 16], from: usize, to: usize) -> f32 {
    let to = to.min(16).max(from + 1);
    let sum: f32 = bands[from..to].iter().sum();
    sum / (to - from) as f32
}

/// 把坐标绕回 0..1（平移时不出现空档）
fn wrap01(v: f32) -> f32 {
    let v = v % 1.0;
    if v < 0.0 {
        v + 1.0
    } else {
        v
    }
}

/// 平滑衰减核：中心 1，到 `w` 处平滑落到 0（比线性三角更柔，看不出硬边）
fn ring_kernel(delta: f32, w: f32) -> f32 {
    let k = (1.0 - (delta.abs() / w.max(1e-4))).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

fn to01(c: [u8; 3]) -> [f32; 3] {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]
}

/// 平滑值噪声（两轴双线性插值）
fn vnoise(x: f32, y: f32) -> f32 {
    let xi = x.floor();
    let yi = y.floor();
    let fx = x - xi;
    let fy = y - yi;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let h = |ix: i32, iy: i32| {
        let n = (ix.wrapping_mul(73856093) ^ iy.wrapping_mul(19349663)) as u32;
        hash01(n)
    };
    let (x0, y0) = (xi as i32, yi as i32);
    let a = h(x0, y0);
    let b = h(x0 + 1, y0);
    let c = h(x0, y0 + 1);
    let d = h(x0 + 1, y0 + 1);
    let top = a + (b - a) * sx;
    let bot = c + (d - c) * sx;
    top + (bot - top) * sy
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sum(c: [u8; 3]) -> u32 {
        c[0] as u32 + c[1] as u32 + c[2] as u32
    }

    fn solo(effect: Effect) -> Rack {
        let mut rack = Rack::new();
        // 逐键底色层需要真有底色数据，否则本来就该是黑的
        rack.base = [[0, 120, 200]; LIGHTS];
        rack.layers[0] = Layer { effect, on: true, level: 1.0, blend: Blend::Over, width: 0.25, ..Layer::default() };
        rack.layers[1].on = false;
        rack.layers[2].on = false;
        rack
    }

    #[test]
    fn lamp_layout_covers_all_lights() {
        let lamps = layout();
        assert_eq!(lamps.len(), LIGHTS);
        for i in 0..LIGHTS {
            assert!(lamps.iter().any(|l| l.light == i), "缺少灯位 {i}");
        }
        let caps = lamps.iter().find(|l| l.light == CAPS_LIGHT).unwrap();
        let comp = lamps.iter().find(|l| l.light == CAPS_COMPANION).unwrap();
        assert!((caps.cx - comp.cx).abs() < 1e-6);
    }

    #[test]
    fn every_effect_renders_something() {
        let downs = [false; 81];
        for fx in EFFECT_ORDER {
            let mut rack = solo(fx);
            let frame = rack.render(1.0, 0.016, &downs);
            assert_eq!(frame.len(), LIGHTS);
            assert!(frame.iter().any(|c| sum(*c) > 0), "{} 全黑", fx.name());
        }
    }

    #[test]
    fn caps_pair_always_equal() {
        let mut rack = Rack::new();
        rack.layers[0].effect = Effect::RainbowFlow;
        let frame = rack.render(2.0, 0.016, &[false; 81]);
        assert_eq!(frame[CAPS_LIGHT], frame[CAPS_COMPANION]);
    }

    #[test]
    fn blend_modes_behave() {
        assert!((blend_ch(0.5, 0.5, Blend::Add) - 1.0).abs() < 1e-6);
        assert!((blend_ch(0.2, 0.5, Blend::Max) - 0.5).abs() < 1e-6);
        assert!((blend_ch(0.2, 0.5, Blend::Over) - 0.5).abs() < 1e-6);
        let s = blend_ch(0.5, 0.5, Blend::Screen);
        assert!(s > 0.7 && s < 0.8, "screen={s}");
    }

    #[test]
    fn key_press_lights_up_glow_layer() {
        let mut rack = solo(Effect::KeyGlow);
        let a_key = KEYS.iter().find(|k| k.name == "A").unwrap();
        let mut downs = [false; 81];
        let f0 = rack.render(0.0, 0.016, &downs);
        downs[a_key.key_index] = true;
        let f1 = rack.render(0.05, 0.016, &downs);
        let a = a_key.light_index;
        assert!(sum(f1[a]) > sum(f0[a]));
    }

    #[test]
    fn ripple_triggered_by_press() {
        let mut rack = solo(Effect::RingRipple);
        let mut downs = [false; 81];
        downs[40] = true;
        let _ = rack.render(0.0, 0.016, &downs);
        let f = rack.render(0.10, 0.016, &downs);
        assert!(f.iter().any(|c| sum(*c) > 60), "涟漪没画出亮区");
    }

    #[test]
    fn audio_bars_follow_bands() {
        let mut rack = solo(Effect::AudioBars);
        let f0 = rack.render(0.0, 0.016, &[false; 81]);
        let mut bands = [0.0f32; 16];
        for (i, b) in bands.iter_mut().enumerate() {
            *b = 0.2 + 0.8 * (i as f32 / 15.0);
        }
        let mut last = [[0u8; 3]; LIGHTS];
        for i in 0..20 {
            rack.feed_audio(&bands);
            last = rack.render(i as f32 * 0.02, 0.016, &[false; 81]);
        }
        let a: u32 = last.iter().map(|c| sum(*c)).sum();
        let b: u32 = f0.iter().map(|c| sum(*c)).sum();
        assert!(a > b + 300, "音频律动没跟上：{a} vs {b}");
    }

    #[test]
    fn audio_smoothing_decays() {
        let mut rack = Rack::new();
        let bands = [1.0f32; 16];
        rack.feed_audio(&bands);
        assert!(rack.audio_level > 0.4);
        let off = [0.0f32; 16];
        for _ in 0..18 {
            rack.feed_audio(&off);
        }
        assert!(rack.audio_level < 0.15, "回落太慢：{}", rack.audio_level);
    }

    #[test]
    fn layers_stack_with_blend() {
        let mut rack = Rack::new();
        rack.layers[0] = Layer { effect: Effect::Breathing, on: true, level: 0.5, blend: Blend::Over, ..Layer::default() };
        rack.layers[1] = Layer { effect: Effect::Breathing, on: true, level: 0.5, blend: Blend::Add, ..Layer::default() };
        rack.layers[2].on = false;
        let f = rack.render(0.0, 0.016, &[false; 81]);
        let only = {
            let mut r = solo(Effect::Breathing);
            r.layers[0].level = 0.5;
            r.render(0.0, 0.016, &[false; 81])
        };
        assert!(sum(f[0]) > sum(only[0]), "两层叠加没有变亮");
    }


    #[test]
    fn beat_fires_on_low_band_spike() {
        let mut rack = Rack::new();
        // 先铺一段有低频的安静背景，让滑动均值起来
        for _ in 0..20 {
            rack.feed_audio(&[0.2, 0.15, 0.1, 0.05, 0.02, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        }
        assert!(rack.beat < 0.01, "安静段不该有拍点");
        // 鼓点落下
        rack.feed_audio(&[0.95, 0.9, 0.85, 0.2, 0.1, 0.05, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert!(rack.beat > 0.9, "鼓点没有触发拍点：{}", rack.beat);
        // 衰减
        let mut t = 0.0;
        for _ in 0..30 {
            t += 0.033;
            rack.render(t, 0.033, &[false; 81]);
        }
        assert!(rack.beat < 0.5, "拍点没有衰减：{}", rack.beat);
    }

    #[test]
    fn beat_flash_lights_up_whole_board() {
        let mut rack = solo(Effect::BeatFlash);
        rack.beat = 1.0;
        let f = rack.render(1.0, 0.016, &[false; 81]);
        let lit = f.iter().filter(|c| sum(**c) > 40).count();
        assert!(lit > 60, "拍点闪只亮了 {lit} 个灯位");
    }

    #[test]
    fn audio_wave_follows_bands() {
        let mut rack = solo(Effect::AudioWave);
        rack.feed_audio(&[0.9; 16]);
        let loud = rack.render(0.5, 0.016, &[false; 81]).iter().map(|c| sum(*c)).sum::<u32>();
        let mut quiet_rack = solo(Effect::AudioWave);
        quiet_rack.feed_audio(&[0.0; 16]);
        let quiet = quiet_rack.render(0.5, 0.016, &[false; 81]).iter().map(|c| sum(*c)).sum::<u32>();
        assert!(loud > quiet * 2, "音浪没跟着能量走：{loud} vs {quiet}");
    }

    /// 两层同效果只改相位，画面应该错开（不是一模一样叠成一层）
    #[test]
    fn phase_offset_shifts_animation() {
        let mut r = solo(Effect::Wave);
        let f0 = r.render(3.0, 0.016, &[false; 81]);
        r.layers[0].phase = 1.1;
        let f1 = r.render(3.0, 0.016, &[false; 81]);
        let diff = f0
            .iter()
            .zip(f1.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert!(diff > 10, "相位没起作用，只有 {diff} 个灯位不同");
    }

    /// 平移让图案在键盘面上错开位置
    #[test]
    fn pan_shifts_pattern() {
        let mut r = solo(Effect::Wave);
        let f0 = r.render(2.0, 0.016, &[false; 81]);
        r.layers[0].pan = 0.30;
        let f1 = r.render(2.0, 0.016, &[false; 81]);
        let diff = f0
            .iter()
            .zip(f1.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert!(diff > 10, "平移没起作用，只有 {diff} 个灯位不同");
        // 相位 / 平移都归零时应回到原样
        r.layers[0].pan = 0.0;
        let f2 = r.render(2.0, 0.016, &[false; 81]);
        assert_eq!(f0, f2, "归零后应该回到原样");
    }

    /// 频段选择：只有低频有能量时，听低频的层亮、听高频的层暗
    #[test]
    fn band_pick_reads_its_band() {
        let mut bands = [0.0f32; 16];
        for b in bands.iter_mut().take(4) {
            *b = 0.9;
        }
        let mut low = solo(Effect::AudioWave);
        low.layers[0].band = 1;
        low.feed_audio(&bands);
        let mut high = solo(Effect::AudioWave);
        high.layers[0].band = 3;
        high.feed_audio(&bands);
        let sl: u32 = low.render(1.0, 0.016, &[false; 81]).iter().map(|c| c.iter().map(|v| *v as u32).sum::<u32>()).sum();
        let sh: u32 = high.render(1.0, 0.016, &[false; 81]).iter().map(|c| c.iter().map(|v| *v as u32).sum::<u32>()).sum();
        assert!(sl > sh * 3, "低频层应明显更亮：{sl} vs {sh}");
    }

    #[test]
    fn themes_all_render() {
        for th in THEMES {
            let mut rack = Rack::new();
            rack.layers = th.layers;
            rack.brightness = th.brightness;
            rack.base = [[60, 120, 190]; LIGHTS];
            rack.feed_audio(&[0.8, 0.6, 0.5, 0.4, 0.3, 0.2, 0.1, 0.1, 0.1, 0.05, 0.05, 0.05, 0.0, 0.0, 0.0, 0.0]);
            rack.beat = 0.8;
            let f = rack.render(1.0, 0.016, &[true; 81]);
            let lit = f.iter().filter(|c| sum(**c) > 20).count();
            assert!(lit > 20, "主题「{}」只有 {lit} 个灯位亮", th.name);
            assert!(th.layers.iter().any(|l| l.on), "主题「{}」没有开着的层", th.name);
        }
    }

    #[test]
    fn static_base_uses_per_key_color() {
        let mut rack = solo(Effect::StaticBase);
        rack.brightness = 1.0;
        rack.base = [[0; 3]; LIGHTS];
        rack.base[10] = [255, 0, 0];
        rack.base[11] = [0, 255, 0];
        let f = rack.render(0.0, 0.016, &[false; 81]);
        assert_eq!(f[10], [255, 0, 0]);
        assert_eq!(f[11], [0, 255, 0]);
        assert!(sum(f[20]) == 0);
    }

    #[test]
    fn two_sources_make_two_ripples() {
        // 单点按下 vs 两个点同时按下：双源应该点亮更多灯位
        fn lit(keys: &[&str]) -> usize {
            let mut rack = solo(Effect::RingRipple);
            rack.layers[0].width = 0.12;
            let mut downs = [false; 81];
            for name in keys {
                let k = KEYS.iter().find(|k| k.name == *name).unwrap();
                downs[k.key_index] = true;
            }
            let _ = rack.render(0.0, 0.016, &downs);
            let f = rack.render(0.22, 0.016, &downs);
            f.iter().filter(|c| sum(**c) > 60).count()
        }
        let one = lit(&["A"]);
        let two = lit(&["A", "L"]);
        assert!(two > one, "双源没有更多亮环：{two} vs {one}");
    }

    #[test]
    fn snake_moves_over_time() {
        let mut rack = solo(Effect::Snake);
        let a = rack.render(0.0, 0.016, &[false; 81]);
        let b = rack.render(1.7, 0.016, &[false; 81]);
        let sa: Vec<u32> = a.iter().map(|c| sum(*c)).collect();
        let sb: Vec<u32> = b.iter().map(|c| sum(*c)).collect();
        assert_ne!(sa, sb);
    }
}
