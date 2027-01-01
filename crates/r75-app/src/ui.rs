//! 雨 75 V2 原生驱动：界面状态 + 自绘 + 交互。
//!
//! 页面：按键映射 / 灯效 / 宏 / 高级键 / 键盘设置。
//! 所有写操作都走 r75-proto 的厂商协议（与官方驱动同一套帧格式）。

use std::collections::VecDeque;
use crate::light_stream;
use r75_proto::ips;
use r75_proto::module::{self as mmod, ModuleKind, ModuleReport};
use std::time::Instant;

use r75_hid::Session;
use r75_light::{Blend as RtBlend, Effect as RtEffect, Layer as RtLayer, Rack as RtRack};
use r75_proto::advanced::{self, AdvancedKey};
use r75_proto::keys::{self, KEYS};
use r75_proto::light::{self, LightState, CAPS_LIGHT, EFFECTS, LIGHTS};
use r75_proto::macros::{self, Action, Binding, MacroSlot};
use r75_proto::params::*;
use r75_proto::{
    default_config_name, default_keymap, format_receiver_version, DeviceStatus,
    REPORT_RATES, ADVANCED_SLOTS, CONFIGS, LAYERS, MACRO_COUNT, SLOTS,
};

use crate::gfx::{Align, Canvas, Color, Rect, VAlign};
use crate::theme::*;

/// 页面
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Keymap,
    Lighting,
    Macro,
    Advanced,
    Workshop,
    Settings,
}

impl Page {
    pub const ALL: [Page; 6] = [Page::Keymap, Page::Lighting, Page::Macro, Page::Advanced, Page::Workshop, Page::Settings];
    fn title(self) -> &'static str {
        match self {
            Page::Keymap => "按键映射",
            Page::Lighting => "灯效",
            Page::Macro => "宏",
            Page::Advanced => "高级键",
            Page::Workshop => "工坊",
            Page::Settings => "键盘设置",
        }
    }
    fn subtitle(self) -> &'static str {
        match self {
            Page::Keymap => "点键位 → 在下方选键码 → 点右上「写入键盘」生效",
            Page::Lighting => "固件 34 种灯效 + 自研三层效果栈（图层叠加 / 打字响应 / 音乐律动）",
            Page::Macro => "20 个全局宏，40 个绑定槽，支持按下/抬起与延时",
            Page::Advanced => "40 个高级槽：MT 长短按 / TGL / SOCD / 按键覆盖",
            Page::Workshop => "换配件才用：旋钮 / IPS 屏幕 / 矩阵屏共用一个模块位，插上会自动识别",
            Page::Settings => "回报率、消抖、休眠、系统模式与配置管理",
        }
    }
}

/// 模块位装的是什么：出厂两个都不装
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Module {
    None,
    Knob,
    Screen,
    Matrix,
}

/// 侧栏展开 / 收起宽度、导航项起点与步长（与 NUT75 驱动同一套规范）
const SIDEBAR_FULL: f32 = 216.0;
const SIDEBAR_MINI: f32 = 64.0;
const NAV_TOP_FULL: f32 = 168.0;
const NAV_TOP_MINI: f32 = 96.0;
const NAV_STEP: f32 = 42.0;
const NAV_H: f32 = 38.0;
const GROUP_H: f32 = 26.0;

/// 侧栏导航分组：(分组标题, 页面)。组标题只在展开态显示
const NAV_GROUPS: [(&str, &[Page]); 2] = [
    ("键盘", &[Page::Keymap, Page::Lighting, Page::Macro, Page::Advanced]),
    ("工具", &[Page::Workshop, Page::Settings]),
];

/// 可滚动区域
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ScrollArea {
    Workshop,
    Effects,
    Candidates,
    Macros,
    Actions,
    AdvSlots,
    Chooser,
    Settings,
}

/// 拖动条
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Slider {
    Hue,
    Sat,
    Val,
    Speed,
    RtSpeed,
    LLevel,
    LWidth,
    LPhase,
    LPan,
    Hold,
}

/// 选键目标
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PickTarget {
    AdvKey1,
    AdvKey2,
    AdvOut,
}

/// 交互动作
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Act {
    Nav(Page),
    ToggleSidebar,
    Reconnect,
    Refresh,
    Layer(usize),
    SelectSlot(usize),
    Assign(i16),
    ResetSlot,
    OpenKnob(usize),
    Scroll(ScrollArea),
    Slider(Slider),
    EffectPick(u8),
    ApplyLight,
    ToggleLight,
    Direction(bool),
    ColorMode(u8),
    LightCat(usize),
    LightGroup(usize),
    ResetLightParams,
    RtPick(usize),
    LayerSel(u8),
    LayerOn(u8),
    LayerFx(usize),
    LayerBlend(usize),
    LayerBase,
    ThemePick(usize),
    BandPick(usize),
    LayerCopy,
    AudioAttach,
    ToggleStream,
    PalettePick(usize),
    ToggleStatic(usize),
    SelectAllLights,
    ApplyStatic,
    ClearStatic,
    MacroPick(usize),
    MacroRecord,
    MacroStop,
    MacroSave,
    MacroClear,
    MacroDelay(usize, i32),
    MacroDrop(usize),
    AdvPick(usize),
    AdvMode(u8),
    AdvField(u8),
    AdvApply,
    AdvClear,
    AdvSocdTo(u8),
    AdvKeyFromBoard(usize),
    AdvDrop(usize),
    MacroBind(usize),
    Rate(u8),
    MacMode(bool),
    WinLock,
    DebTo(u8),
    SleepLightTo(u16),
    SleepDeepTo(u16),
    FactoryReset,
    Profile(usize),
    ToggleProfile,
    ApplyKeys,
    RevertKeys,
    RestoreAll,
    FocusSearch,
    ClearSearch,
    ChooserCat(usize),
    SetModule(u8),
    DetectModule,
    ScreenSlot(u8),
    ScreenRefresh,
    ScreenRemove,
    ScreenUploadBin,
    ScreenUploadGif,
    RecStart,
    RecStop,
    RecOpen,
    RecSrc(u8),
    RecFps(u8),
    RecSecs(u8),
}

/// 键盘图点选模式
#[derive(Clone, Copy, PartialEq, Eq)]
enum BoardClick {
    None,
    Slot,
    Static,
    /// 高级键页：点键 = 选这个键当高级键主键
    AdvKey,
    /// 宏页：点键 = 把当前宏绑到这个键
    Macro,
}

struct Hit {
    rect: Rect,
    act: Act,
    cursor: u8,
}

/// 后台作业（连接 / 读取），每次 tick 执行一个，避免卡界面
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Job {
    Connect,
    Status,
    Keymap,
    Light,
    Static,
    Macros,
    Advanced,
    Debounce,
    Sleep,
    Battery,
    Names,
    ScreenList,
    ScreenVersion,
    DetectModule,
}

/// 屏幕上传任务的阶段
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ScreenPhase {
    Begin,
    WaitBegin,
    Data,
    End,
    WaitEnd,
}

struct ScreenJob {
    slot: u8,
    ext: ips::Ext,
    data: Vec<u8>,
    crc: u16,
    seq: u16,
    done: usize,
    phase: ScreenPhase,
}

impl ScreenJob {
    fn progress(&self) -> f32 {
        if self.data.is_empty() {
            return 0.0;
        }
        (self.done as f32 / self.data.len() as f32).clamp(0.0, 1.0)
    }
}

/// 工坊 · 屏幕录制状态
#[derive(Default)]
struct RecState {
    open: bool,
    src: u8,
    fps: u8,
    secs: u8,
    countdown: Option<f32>,
    elapsed: f32,
    next_at: f32,
    frames: Vec<Vec<u8>>,
    frames_done: usize,
    err: Option<String>,
    gif: Option<Vec<u8>>,
    wins: Vec<crate::capture::WinInfo>,
}

impl RecState {
    fn fps_value(&self) -> u16 {
        match self.fps {
            0 => 8,
            1 => 12,
            _ => 15,
        }
    }
    fn secs_value(&self) -> f32 {
        match self.secs {
            0 => 3.0,
            1 => 5.0,
            _ => 8.0,
        }
    }
    fn src_name(&self) -> String {
        if self.src == 0 {
            "整个屏幕".to_string()
        } else {
            self.wins.get(self.src as usize - 1).map(|w| w.title.clone()).unwrap_or_else(|| "整个屏幕".to_string())
        }
    }
    fn src_handle(&self) -> isize {
        if self.src == 0 {
            0
        } else {
            self.wins.get(self.src as usize - 1).map(|w| w.handle).unwrap_or(0)
        }
    }
}

struct Toast {
    text: String,
    at: Instant,
    bad: bool,
}

pub struct Ui {
    demo: bool,
    page: Page,
    /// 侧栏收窄成只剩图标列
    sidebar_collapsed: bool,
    /// 侧栏当前宽度（缓动值，绘制用）
    sidebar_w: f32,
    /// 选中高亮块的当前 y（缓动跟随当前页，换页时滑过去）
    sel_y: f32,
    /// 收起状态下悬停图标的名称提示
    tooltip: Option<(Rect, String)>,
    session: Option<light_stream::SharedSession>,
    /// 灯效推流线程（界面只投帧，发送在后台，避免真机上卡 UI）
    streamer: Option<light_stream::LightStreamer>,
    /// 本帧只有这块变了（逻辑坐标）；None = 整窗重绘
    dirty: Option<Rect>,
    /// 灯效页预览卡位置（上次绘制时记录，用于局部重绘）
    light_card: Option<Rect>,
    status: DeviceStatus,

    keymap: Vec<Vec<i16>>,
    layer: usize,
    sel_slot: Option<usize>,
    knob_sel: Option<usize>,

    light: LightState,
    static_colors: [[u8; 3]; LIGHTS],
    static_sel: [bool; LIGHTS],
    static_mode: bool,
    palette: Vec<[u8; 3]>,
    pick_hue: u8,

    engine: RtRack,
    streaming: bool,
    live_colors: [[u8; 3]; LIGHTS],
    sel_layer: usize,
    keys: crate::input::KeyWatcher,
    audio: crate::audio::AudioWatcher,
    demo_step: f32,
    last_frame: Instant,
    clock: f32,

    macros: Vec<MacroSlot>,
    macro_sel: usize,
    bindings: Vec<Binding>,
    recording: bool,
    rec_started: Option<Instant>,

    adv: Vec<AdvancedKey>,
    adv_sel: usize,

    deb_down: Vec<u8>,
    deb_up: Vec<u8>,
    sleep_light: u16,
    sleep_deep: u16,
    mac_mode: bool,
    win_locked: bool,
    config_names: Vec<String>,
    enabled_configs: [bool; 4],

    jobs: VecDeque<Job>,
    hits: Vec<Hit>,
    drag: Option<Slider>,
    mouse: (f32, f32),
    scroll: [(ScrollArea, f32); 7],
    pick: Option<PickTarget>,
    toast: Option<Toast>,
    dirty_light: bool,

    /// 键位草稿：改动只进草稿，点「写入键盘」才真正写进键盘
    draft: Vec<Vec<i16>>,
    dirty_keys: bool,
    restore_all_confirm: bool,
    /// 键值选择器的搜索与分类
    search: String,
    search_focus: bool,
    chooser_cat: usize,
    /// 模块位装的是旋钮还是屏幕：出厂两个都不装
    module: Module,
    /// 固件探测到的模块类型（131 → 134 / 54·55·56）；None 表示还没探测
    detect: Option<ModuleReport>,
    /// 用户手选与固件识别不一致时的提示
    detect_conflict: Option<String>,
    /// 工坊 · 屏幕：4 个槽位的素材目录
    screen_slots: [Option<ips::SlotFile>; 4],
    /// 工坊 · 屏幕：模块固件版本（None = 没检测到屏幕）
    screen_ver: Option<[u8; 2]>,
    /// 工坊 · 屏幕：最近一条状态消息
    screen_msg: Option<(String, bool)>,
    /// 工坊 · 屏幕：当前选中的槽位（1..=4）
    screen_slot: u8,
    /// 工坊 · 屏幕：正在进行的上传/删除任务
    screen_job: Option<ScreenJob>,
    /// 工坊 · 屏幕：录制设置与状态
    rec: RecState,
    /// 灯效页：一级分类（0 固件灯效 / 1 实时引擎 / 2 静态配色）与固件分组
    light_cat: usize,
    light_group: usize,
}

const PALETTE_HEX: [u32; 12] = [
    0xFF3B30, 0xFF9500, 0xFFCC00, 0x34C759, 0x00C7BE, 0x32ADE6, 0x007AFF, 0x5856D6, 0xAF52DE, 0xFF2D55, 0xFFFFFF, 0x8E8E93,
];

/// 官方 21 个键码分组 → 候选面板的 6 个显示分类
const CAT_OF_GROUP: [usize; 21] = [0, 0, 0, 1, 2, 2, 3, 1, 0, 0, 4, 5, 5, 5, 5, 5, 5, 4, 0, 5, 0];
const CHOOSER_CATS: [&str; 6] = ["基础", "功能键", "导航", "修饰键", "媒体/系统", "鼠标·设备·宏"];

/// 设置页单列内容总高（用于滚动换算）
const SETTINGS_CONTENT_H: f32 = 760.0;
/// 休眠预设（分钟）
const SLEEP_PRESETS: [u8; 6] = [0, 1, 5, 10, 20, 30];

impl Ui {
    fn new_inner(demo: bool) -> Self {
        let mut palette = Vec::new();
        for h in PALETTE_HEX {
            palette.push([((h >> 16) & 0xFF) as u8, ((h >> 8) & 0xFF) as u8, (h & 0xFF) as u8]);
        }
        let mut macros = Vec::new();
        for _ in 0..MACRO_COUNT {
            macros.push(MacroSlot::default());
        }
        let mut bindings = Vec::new();
        for _ in 0..macros::BIND_SLOTS {
            bindings.push(Binding::empty());
        }
        let mut adv = Vec::new();
        for _ in 0..ADVANCED_SLOTS {
            adv.push(AdvancedKey::default());
        }
        let mut names = Vec::new();
        for i in 0..CONFIGS {
            names.push(default_config_name(i));
        }
        let mut jobs = VecDeque::new();
        if !demo {
            jobs.push_back(Job::Connect);
        }
        let mut ui = Ui {
            demo,
            page: Page::Keymap,
            sidebar_collapsed: false,
            sidebar_w: SIDEBAR_FULL,
            sel_y: NAV_TOP_FULL,
            tooltip: None,
            session: None,
            status: DeviceStatus::default(),
            keymap: default_keymap(),
            layer: 0,
            sel_slot: Some(0),
            knob_sel: None,
            light: LightState::default(),
            static_colors: [[40u8, 90, 200]; LIGHTS],
            static_sel: [false; LIGHTS],
            static_mode: false,
            palette,
            pick_hue: 160,
            engine: RtRack::new(),
            streaming: false,
            streamer: None,
            dirty: None,
            light_card: None,
            live_colors: [[0u8, 0, 0]; LIGHTS],
            sel_layer: 1,
            demo_step: 0.0,
            keys: crate::input::KeyWatcher::new(),
            audio: crate::audio::AudioWatcher::new(),
            last_frame: Instant::now(),
            clock: 0.0,
            macros,
            macro_sel: 0,
            bindings,
            recording: false,
            rec_started: None,
            adv,
            adv_sel: 0,
            deb_down: vec![5; 81],
            deb_up: vec![5; 81],
            sleep_light: 10,
            sleep_deep: 30,
            mac_mode: false,
            win_locked: false,
            config_names: names,
            enabled_configs: [true; 4],
            jobs,
            hits: Vec::new(),
            drag: None,
            mouse: (-100.0, -100.0),
            scroll: [
                (ScrollArea::Effects, 0.0),
                (ScrollArea::Candidates, 0.0),
                (ScrollArea::Macros, 0.0),
                (ScrollArea::Actions, 0.0),
                (ScrollArea::AdvSlots, 0.0),
                (ScrollArea::Chooser, 0.0),
                (ScrollArea::Settings, 0.0),
            ],
            pick: None,
            toast: None,
            dirty_light: false,
            draft: default_keymap(),
            dirty_keys: false,
            restore_all_confirm: false,
            search: String::new(),
            search_focus: false,
            chooser_cat: 0,
            module: Module::None,
            detect: None,
            detect_conflict: None,
            screen_slots: [None, None, None, None],
            screen_ver: None,
            screen_msg: None,
            screen_slot: 1,
            screen_job: None,
            rec: RecState::default(),
            light_cat: 0,
            light_group: 0,
        };
        if demo {
            ui.status = DeviceStatus {
                connected: true,
                wireless: false,
                keyboard_online: true,
                product: "Rainy75 V2".into(),
                fw: vec![1, 2, 6, 0],
                receiver_fw: None,
                battery: Some(76),
                charge: 1,
                config: 0,
                enabled_configs: [true, true, false, false],
                config_names: ui.config_names.clone(),
                report_rate: 3,
                mac_mode: false,
                win_locked: false,
                sleep_light_min: 10,
                sleep_deep_min: 30,
            };
            ui.macros[0] = MacroSlot {
                enabled: true,
                byte_offset: 0,
                actions: vec![
                    Action { keycode: 4, down: true, delay_ms: 0 },
                    Action { keycode: 4, down: false, delay_ms: 30 },
                    Action { keycode: 6, down: true, delay_ms: 20 },
                    Action { keycode: 6, down: false, delay_ms: 0 },
                ],
            };
            ui.bindings[0] = Binding { key: 76, layer: 0, stop_type: 0, macro_index: 0, repeat: 1 };
            ui.adv[3] = AdvancedKey {
                mode: advanced::MODE_MT,
                layer: 0,
                key1: 45,
                key2: 0,
                socd: 0,
                out_layer: 0,
                out_key: -8,
                hold_10ms: 20,
                in_mods: 0,
                out_mods: 0,
            };
            ui.light = LightState { enabled: true, mode: 9, h: 200, s: 255, v: 210, speed: 120, direction: 0, color_mode: 0 };
        }
        ui
    }

    pub fn new() -> Self {
        Self::new_inner(false)
    }

    /// 安全模式：不自动连接键盘（只起界面，用于排查环境问题）
    pub fn new_safe(safe: bool) -> Self {
        let mut ui = Self::new_inner(false);
        if safe {
            ui.jobs.clear();
        }
        ui
    }

    /// 预览用：按屏幕编号布置演示状态
    pub fn setup_preview(&mut self, page: Page, variant: u8) {
        self.page = page;
        match variant {
            1 => {
                // 第 3 层：两个键改成别的键值（改完就写，键盘里也是这个值）
                self.layer = 2;
                self.sel_slot = Some(28);
                for (slot, code) in [(28_usize, 41_i16), (31, 45)] {
                    self.draft[2][slot] = code;
                    self.keymap[2][slot] = code;
                }
            }
            2 => {
                // 旋钮模块已装，选中「旋钮顺时针」
                self.module = Module::Knob;
                self.sel_slot = Some(82);
                if let Some(cat) = Self::cat_for_code(self.draft[0][82]) {
                    self.chooser_cat = cat;
                }
            }
            3 => {
                // 逐键底色：层 1 用逐键底色，直接在键盘上点位上色
                self.light_cat = 1;
                self.sel_layer = 0;
                self.engine.layers[0].effect = RtEffect::StaticBase;
                self.engine.layers[0].on = true;
                self.streaming = true;
                self.static_mode = true;
                for (i, on) in self.static_sel.iter_mut().enumerate() {
                    *on = i % 7 == 0;
                }
                for (i, col) in self.static_colors.iter_mut().enumerate() {
                    *col = if i % 7 == 0 { [255, 120, 40] } else { [30, 60, 140] };
                }
                self.engine.base = self.static_colors;
                self.live_colors = self.engine.render(self.clock, 0.016, &[false; 81]);
            }
            18 => {
                // 预设主题：星环（静态底色 + 云雾 + 星点）
                self.light_cat = 1;
                self.streaming = true;
                self.sel_layer = 2;
                self.clock = 3.4;
                self.engine.layers = r75_light::THEMES[1].layers;
                self.engine.brightness = r75_light::THEMES[1].brightness;
                for (i, c) in self.static_colors.iter_mut().enumerate() {
                    *c = if i % 11 == 0 { [90, 160, 235] } else { [40, 92, 165] };
                }
                self.engine.base = self.static_colors;
                let _ = self.engine.render(3.35, 0.016, &[false; 81]);
                self.live_colors = self.engine.render(self.clock, 0.016, &[false; 81]);
            }
            19 => {
                // 音乐律动：层 2 换成 16 段音频条，喂一组演示频谱
                self.light_cat = 1;
                self.streaming = true;
                self.sel_layer = 1;
                self.clock = 3.1;
                self.engine.layers[0] = RtLayer { effect: RtEffect::StaticBase, on: true, hue: 0.58, hue2: 0.62, sat: 0.5, level: 0.22, speed: 1.0, reverse: false, blend: RtBlend::Over, width: 0.1, phase: 0.0, pan: 0.0, band: 0 };
                self.engine.layers[1] = RtLayer { effect: RtEffect::AudioBars, on: true, hue: 0.52, hue2: 0.86, sat: 1.0, level: 1.0, speed: 1.0, reverse: false, blend: RtBlend::Add, width: 0.12, phase: 0.0, pan: 0.0, band: 0 };
                for (i, c) in self.static_colors.iter_mut().enumerate() {
                    *c = [28, 60, 96];
                }
                self.engine.base = self.static_colors;
                let demo = [0.85, 0.7, 0.95, 0.6, 0.8, 0.5, 0.75, 0.45, 0.7, 0.4, 0.6, 0.35, 0.5, 0.3, 0.4, 0.25];
                self.engine.feed_audio(&demo);
                self.engine.feed_audio(&demo);
                let _ = self.engine.render(self.clock - 0.05, 0.016, &[false; 81]);
                self.live_colors = self.engine.render(self.clock, 0.016, &[false; 81]);
                self.audio.attached = true;
            }
            20 => {
                // 同效果错拍：两层都是「波浪涌动」，层 3 相位 +1.4s、平移 +0.24，看得出是两股波不是一层
                self.light_cat = 1;
                self.streaming = true;
                self.sel_layer = 2;
                self.clock = 4.2;
                self.engine.layers[0] = RtLayer { effect: RtEffect::StaticBase, on: true, hue: 0.55, hue2: 0.6, sat: 0.55, level: 0.20, speed: 1.0, reverse: false, blend: RtBlend::Over, width: 0.10, phase: 0.0, pan: 0.0, band: 0 };
                self.engine.layers[1] = RtLayer { effect: RtEffect::Wave, on: true, hue: 0.55, hue2: 0.66, sat: 1.0, level: 1.0, speed: 1.1, reverse: false, blend: RtBlend::Add, width: 0.30, phase: 0.0, pan: 0.0, band: 0 };
                self.engine.layers[2] = RtLayer { effect: RtEffect::Wave, on: true, hue: 0.03, hue2: 0.12, sat: 0.92, level: 0.55, speed: 1.1, reverse: false, blend: RtBlend::Screen, width: 0.30, phase: 1.45, pan: 0.24, band: 0 };
                for (i, c) in self.static_colors.iter_mut().enumerate() {
                    *c = [26, 50, 82];
                }
                self.engine.base = self.static_colors;
                let _ = self.engine.render(self.clock - 0.05, 0.016, &[false; 81]);
                self.live_colors = self.engine.render(self.clock, 0.016, &[false; 81]);
            }
            4 => {
                self.light_cat = 1;
                self.streaming = true;
                self.sel_layer = 1;
                self.clock = 2.4;
                self.engine.layers[0] = RtLayer { effect: RtEffect::StaticBase, on: true, hue: 0.55, hue2: 0.62, sat: 0.75, level: 0.45, speed: 1.0, reverse: false, blend: RtBlend::Over, width: 0.1, phase: 0.0, pan: 0.0, band: 0 };
                self.engine.layers[1] = RtLayer { effect: RtEffect::RingRipple, on: true, hue: 0.52, hue2: 0.58, sat: 1.0, level: 1.0, speed: 1.6, reverse: false, blend: RtBlend::Add, width: 0.12, phase: 0.0, pan: 0.0, band: 0 };
                for (i, c) in self.static_colors.iter_mut().enumerate() {
                    *c = if i % 9 == 0 { [255, 170, 60] } else { [36, 92, 160] };
                }
                let mut demo = [false; 81];
                demo[46] = true;
                demo[52] = true;
                demo[63] = true;
                self.engine.base = self.static_colors;
                let _ = self.engine.render(2.34, 0.016, &demo);
                self.live_colors = self.engine.render(self.clock, 0.016, &demo);
            }
            5 => {
                self.adv_sel = 3;
                self.adv[3].mode = advanced::MODE_SOCD;
                self.adv[3].key1 = 4;
                self.adv[3].key2 = 7;
                self.adv[3].socd = 0;
                self.adv[6].mode = advanced::MODE_TGL;
                self.adv[6].key1 = 6;
                self.adv[6].out_key = -8;
                self.adv[9].mode = advanced::MODE_OVERRIDE;
                self.adv[9].key1 = 20;
                self.adv[9].out_key = 41;
            }
            6 => self.macro_sel = 0,
            7 => {
                self.status.wireless = true;
                self.status.product = "Rainy75 V2 (2.4G)".into();
                self.status.receiver_fw = Some([0, 9, 3]);
                self.status.battery = Some(76);
                self.status.charge = 1;
            }
            8 => {
                self.mac_mode = true;
                self.win_locked = true;
            }
            9 => {
                self.light.mode = 34;
                self.light.h = 140;
                self.light.v = 230;
            }
            11 => {
                if let Some(e) = self.scroll.iter_mut().find(|(a, _)| *a == ScrollArea::Settings) {
                    e.1 = 9999.0;
                }
            }
            12 => {
                // 工坊 · 模块位空着（出厂状态，固件也报 0）
                self.module = Module::None;
                self.detect = Some(ModuleReport::absent());
            }
            13 => {
                // 工坊 · 旋钮模块，选中顺时针槽（旋钮无电子 ID，固件仍报空位）
                self.module = Module::Knob;
                self.detect = Some(ModuleReport::absent());
                self.sel_slot = Some(82);
                if let Some(cat) = Self::cat_for_code(self.draft[0][82]) {
                    self.chooser_cat = cat;
                }
            }
            14 => {
                // 工坊 · IPS 屏幕：4 个槽位，3 号空着（固件 131 已识别为屏幕）
                self.module = Module::Screen;
                self.detect = Some(ModuleReport::ips(Some([1, 6])));
                self.load_demo_screen();
                self.screen_slots[2] = None;
                self.screen_slot = 3;
                self.screen_msg = Some(("槽位 2 写入成功：BIN 107.5 KB".to_string(), true));
            }
            15 => {
                // 工坊 · 录制面板（录完的状态）
                self.module = Module::Screen;
                self.load_demo_screen();
                self.screen_slot = 3;
                self.rec.open = true;
                self.rec.fps = 1;
                self.rec.secs = 1;
                self.rec.src = 1;
                self.rec.wins = vec![
                    crate::capture::WinInfo { handle: 0, title: "Photoshop".into() },
                    crate::capture::WinInfo { handle: 0, title: "VS Code".into() },
                ];
                self.rec.frames_done = 60;
                self.rec.elapsed = 5.0;
                self.rec.gif = Some(vec![0u8; 1_204_512]);
            }
            16 => {
                // 工坊 · 矩阵屏：固件 131=2，54/55/56 长度自证通过
                self.module = Module::Matrix;
                self.detect = Some(ModuleReport::matrix(Some(mmod::MatrixMode {
                    enabled: true,
                    mode: 5,
                    speed: 120,
                    direction: 1,
                    color_mode: 2,
                    raw: [1 | (5 << 2), 0, 0, 0, 120, 1, 0, 2],
                })));
            }
            17 => {
                // 工坊 · 手选是旋钮，但固件报矩阵屏（以固件为准 + 提示）
                self.module = Module::Matrix;
                self.sel_slot = Some(82);
                self.detect = Some(ModuleReport::matrix(Some(mmod::MatrixMode {
                    enabled: true,
                    mode: 12,
                    speed: 80,
                    direction: 0,
                    color_mode: 1,
                    raw: [1 | (12 << 2), 0, 0, 0, 80, 0, 0, 1],
                })));
                self.detect_conflict = Some("固件报矩阵屏，已从「旋钮」切到矩阵屏".to_string());
            }
            10 => {
                // 键值搜索态
                self.search = "音量".to_string();
                self.search_focus = true;
                self.sel_slot = Some(31);
            }
            21 => {
                // 侧栏收起为图标栏，鼠标悬在「灯效」图标上出名称提示
                self.sidebar_collapsed = true;
            }
            _ => {}
        }
        // 预览用一份「已连好的键盘」状态，侧栏概览卡才有内容
        if self.demo {
            self.status.connected = true;
            self.status.keyboard_online = true;
            self.status.product = "Rainy75 V2".into();
            self.status.fw = vec![1, 0, 3];
            self.status.battery = Some(86);
            self.status.report_rate = 0;
            self.status.config = 0;
        }
        // 预览是一帧定格的图，动画状态必须直接对齐目标值
        self.snap_anim();
        if variant == 21 {
            self.mouse = (SIDEBAR_MINI / 2.0, self.page_y(Page::Lighting) + NAV_H / 2.0);
        }
    }

    pub fn demo() -> Self {
        Self::new_inner(true)
    }

    // ———————————— 设备交互 ————————————

    fn toast_ok(&mut self, s: impl Into<String>) {
        self.toast = Some(Toast { text: s.into(), at: Instant::now(), bad: false });
    }

    fn toast_bad(&mut self, s: impl Into<String>) {
        self.toast = Some(Toast { text: s.into(), at: Instant::now(), bad: true });
    }

    /// 借用共享的设备句柄（界面与推流线程串行使用同一句柄，避免应答串包）
    fn session(&mut self) -> Result<std::sync::MutexGuard<'_, Session>, String> {
        let a = self.session.as_ref().ok_or_else(|| "键盘未连接".to_string())?;
        Ok(light_stream::lock_session(a))
    }

    fn sess(&mut self) -> Option<std::sync::MutexGuard<'_, Session>> {
        self.session.as_ref().map(light_stream::lock_session)
    }

    /// 拿设备句柄做一件事：先克隆 Arc 再上锁，调用期间不再借 self，方便在闭包里改自己的字段
    fn with_session<T>(&mut self, f: impl FnOnce(&mut Session) -> T) -> Option<T> {
        let arc = self.session.clone()?;
        let mut g = light_stream::lock_session(&arc);
        Some(f(&mut g))
    }

    /// 推流线程按连接方式取节奏：2.4G 带宽小，放宽到 45 ms；有线 30 ms 对齐界面刷新
    fn stream_gap_ms(&self) -> u64 {
        if self.status.wireless { 45 } else { 30 }
    }

    fn ensure_streamer(&mut self) {
        if self.streamer.is_some() || self.demo {
            return;
        }
        let Some(sess) = self.session.as_ref().cloned() else {
            return;
        };
        let st = light_stream::LightStreamer::new(sess);
        st.start(self.stream_gap_ms());
        crate::diag::log(&format!("推流开始：最小帧间隔 {} ms（无线={}）", self.stream_gap_ms(), self.status.wireless));
        self.streamer = Some(st);
    }

    fn stop_streamer(&mut self) {
        if let Some(st) = &self.streamer {
            st.stop();
        }
    }

    fn drop_streamer(&mut self) {
        if let Some(mut st) = self.streamer.take() {
            st.shutdown();
        }
    }

    fn run_job(&mut self, job: Job) {
        match job {
            Job::Connect => {
                crate::diag::log("开始连接键盘（枚举 HID）");
                let t0 = std::time::Instant::now();
                match Session::open() {
                    Ok(s) => {
                        crate::diag::log(&format!("连接成功，用时 {} ms，型号 {}", t0.elapsed().as_millis(), s.product));
                        self.status.connected = true;
                        self.status.wireless = s.wireless;
                        self.status.product = s.product.clone();
                        self.session = Some(std::sync::Arc::new(std::sync::Mutex::new(s)));
                        // 换了句柄，旧推流线程要丢掉（它握的是旧设备）
                        self.drop_streamer();
                        // 连接后一次性把初始状态全部读回来。原来拆成 10 个任务、每个 tick 只跑一个
                        //（30 ms 一次），真机上就表现成「连上要好几秒」；而且中间还要重绘 10 次。
                        for j in [
                            Job::Status,
                            Job::Keymap,
                            Job::Light,
                            Job::Macros,
                            Job::Advanced,
                            Job::Debounce,
                            Job::Sleep,
                            Job::Names,
                            Job::Battery,
                            Job::DetectModule,
                        ] {
                            self.run_job(j);
                        }

                    }
                    Err(e) => {
                        self.status.connected = false;
                        self.toast_bad(format!("连接失败：{e}"));
                    }
                }
            }
            Job::Status => {
                let wireless = self.status.wireless;
                let r = (|| -> Result<(Vec<u8>, Option<[u8; 3]>, bool, u8, usize, [bool; CONFIGS]), String> {
                    let mut s = self.session()?;
                    let fw = s.read_param_all(P_FW_VERSION)?;
                    let mut rx = None;
                    let mut online = true;
                    if wireless {
                        if let Ok(v) = s.receiver_version() {
                            rx = Some(v);
                            online = s.online().unwrap_or(false);
                        }
                    }
                    let rate = s.read_param_all(P_REPORT_RATE)?;
                    let cfg = s.read_param_all(P_CURRENT_CONFIG)?;
                    let en = s.read_param_all(P_ENABLED_CONFIGS)?;
                    let mut enabled = [false; CONFIGS];
                    for (i, e) in enabled.iter_mut().enumerate() {
                        *e = en.get(i).copied().unwrap_or(0) == 1;
                    }
                    Ok((fw, rx, online, rate[0], cfg[0] as usize, enabled))
                })();
                match r {
                    Ok((fw, rx, online, rate, cfg, enabled)) => {
                        self.status.fw = fw;
                        self.status.receiver_fw = rx;
                        self.status.keyboard_online = online;
                        self.status.report_rate = rate;
                        self.status.config = cfg;
                        self.status.enabled_configs = enabled;
                    }
                    Err(e) => self.toast_bad(format!("读取状态失败：{e}")),
                }
            }
            Job::Keymap => {
                let r = (|| -> Result<(), String> {
                    let mut map = Vec::new();
                    for layer in 0..LAYERS {
                        let data = self.session()?.read_param_all(P_LAYER0 + layer as u8)?;
                        map.push(data.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect::<Vec<i16>>());
                    }
                    self.keymap = map;
                    Ok(())
                })();
                if let Err(e) = r {
                    self.toast_bad(format!("读取键表失败：{e}"));
                }
            }
            Job::Light => {
                let r = (|| -> Result<(), String> {
                    let l = self
                        .with_session(|s| s.read_param_all(P_LIGHT_MODE).map(|d| LightState::decode(&d)))
                        .ok_or_else(|| "键盘未连接".to_string())??;
                    self.light = l;
                    Ok(())
                })();
                if let Err(e) = r {
                    self.toast_bad(format!("读取灯效失败：{e}"));
                }
            }
            Job::Static => {
                let r = (|| -> Result<(), String> {
                    let (rgb, flags) = self
                        .with_session(|s| {
                            let rgb = s.read_param_all(P_KEY_RGB)?;
                            let flags = s.read_param_all(P_KEY_STATIC)?;
                            Ok::<_, String>((rgb, flags))
                        })
                        .ok_or_else(|| "键盘未连接".to_string())??;
                    let (colors, sel) = light::decode_static(&rgb, &flags);
                    self.static_colors = colors;
                    self.static_sel = sel;
                    Ok(())
                })();
                if let Err(e) = r {
                    self.toast_bad(format!("读取静态配色失败：{e}"));
                }
            }
            Job::Macros => {
                let r = (|| -> Result<(Vec<MacroSlot>, Vec<u8>), String> {
                    let mut s = self.session()?;
                    let en = s.read_param_all(P_MACRO_ENABLED)?;
                    let counts = s.read_param_all(P_MACRO_COUNT)?;
                    let offs = s.read_param_all(P_MACRO_OFFSET)?;
                    let mut area = vec![0u8; macros::MACRO_AREA_BYTES];
                    // 只读已占用的区间，避免整段 6.5KB 反复读
                    for i in 0..MACRO_COUNT {
                        let count = u16::from_le_bytes([counts[2 * i], counts[2 * i + 1]]) as usize;
                        let off = u16::from_le_bytes([offs[2 * i], offs[2 * i + 1]]) as usize;
                        if count > 0 && off + count * macros::ACTION_BYTES <= area.len() {
                            let bytes = s.read_param(P_MACRO_DATA, off as u16, (count * macros::ACTION_BYTES) as u8)?;
                            area[off..off + bytes.len()].copy_from_slice(&bytes);
                        }
                    }
                    let lib = macros::parse_library(&en, &counts, &offs, |off, n| {
                        let o = off as usize;
                        area[o..o + n as usize * macros::ACTION_BYTES].to_vec()
                    })?;
                    let binds = s.read_param_all(P_BIND_DATA)?;
                    Ok((lib, binds))
                })();
                match r {
                    Ok((lib, binds)) => {
                        self.macros = lib;
                        for i in 0..macros::BIND_SLOTS {
                            self.bindings[i] = Binding::decode(&binds[8 * i..8 * i + 8]);
                        }
                    }
                    Err(e) => self.toast_bad(format!("读取宏失败：{e}")),
                }
            }
            Job::Advanced => {
                let r = (|| -> Result<(), String> {
                    let data = self.session()?.read_param_all(P_ADV_DATA)?;
                    for i in 0..ADVANCED_SLOTS {
                        self.adv[i] = AdvancedKey::decode(&data[12 * i..12 * i + 12]);
                    }
                    Ok(())
                })();
                if let Err(e) = r {
                    self.toast_bad(format!("读取高级键失败：{e}"));
                }
            }
            Job::Debounce => {
                let r = (|| -> Result<(Vec<u8>, Vec<u8>), String> {
                    let mut s = self.session()?;
                    let down = s.read_param_all(P_DEBOUNCE_DOWN)?;
                    let up = s.read_param_all(P_DEBOUNCE_UP)?;
                    Ok((down, up))
                })();
                match r {
                    Ok((down, up)) => {
                        self.deb_down = down;
                        self.deb_up = up;
                    }
                    Err(e) => self.toast_bad(format!("读取消抖失败：{e}")),
                }
            }
            Job::Sleep => {
                let r = (|| -> Result<(Vec<u8>, Vec<u8>), String> {
                    let mut s = self.session()?;
                    let b = s.read_param_all(P_SLEEP)?;
                    let inp = s.read_param_all(P_INPUT_MODE)?;
                    Ok((b, inp))
                })();
                match r {
                    Ok((b, inp)) => {
                        self.sleep_light = u16::from_le_bytes([b[0], b[1]]) / 60;
                        self.sleep_deep = u16::from_le_bytes([b[2], b[3]]) / 60;
                        self.mac_mode = inp[0] == 1;
                        self.win_locked = inp[1] == 1;
                    }
                    Err(e) => self.toast_bad(format!("读取设置失败：{e}")),
                }
            }
            Job::Battery => {
                let r = (|| -> Result<(), String> {
                    let (pct, ch) = self
                        .with_session(|s| {
                            let (pct, ch) = s.battery()?;
                            s.remember_battery((pct, ch));
                            Ok::<_, String>((pct, ch))
                        })
                        .ok_or_else(|| "键盘未连接".to_string())??;
                    self.status.battery = Some(pct);
                    self.status.charge = ch;
                    Ok(())
                })();
                if let Err(e) = r {
                    self.toast_bad(format!("读取电量失败：{e}"));
                }
            }
            Job::DetectModule => {
                let report = self.with_session(|s| s.detect_module())
                    .unwrap_or_else(|| ModuleReport::broken("键盘没连上，没法探测模块位".into()));
                // 固件能认的（屏幕 / 矩阵屏）以固件为准；旋钮与空位无法区分，保留用户手选
                match report.kind {
                    ModuleKind::Ips => {
                        if self.module != Module::Screen {
                            self.detect_conflict = Some(format!("固件报 IPS 屏幕，已从「{}」切到 IPS 屏幕", module_label(self.module)));
                            self.module = Module::Screen;
                            self.jobs.push_back(Job::ScreenList);
                        } else {
                            self.detect_conflict = None;
                        }
                    }
                    ModuleKind::Matrix => {
                        if self.module != Module::Matrix {
                            self.detect_conflict = Some(format!("固件报矩阵屏，已从「{}」切到矩阵屏", module_label(self.module)));
                            self.module = Module::Matrix;
                        } else {
                            self.detect_conflict = None;
                        }
                    }
                    ModuleKind::Absent => {
                        if matches!(self.module, Module::Screen | Module::Matrix) {
                            self.detect_conflict =
                                Some(format!("固件只报空位，但界面还停在「{}」；插好配件后点「重新识别」", module_label(self.module)));
                        } else {
                            self.detect_conflict = None;
                        }
                    }
                    ModuleKind::Unknown(v) => {
                        self.detect_conflict = Some(format!("固件返回未知模块类型 {v}，本次不改界面选择"));
                    }
                }
                if !report.warn {
                    self.toast_ok(report.note.clone());
                } else {
                    self.toast_bad(report.note.clone());
                }
                self.detect = Some(report);
            }
            Job::ScreenList => {
                let r = (|| -> Result<(Vec<ips::SlotFile>, Option<[u8; 2]>), String> {
                    let mut s = self.session()?;
                    let list = s.ips_list()?;
                    let ver = s.ips_version().ok().flatten();
                    Ok((list, ver))
                })();
                match r {
                    Ok((list, ver)) => {
                        self.screen_slots = [None, None, None, None];
                        for f in list {
                            if let Some(slot) = f.slot {
                                self.screen_slots[(slot - 1) as usize] = Some(f);
                            }
                        }
                        if ver.is_some() {
                            self.screen_ver = ver;
                        }
                        self.screen_msg = None;
                    }
                    Err(e) => {
                        self.screen_slots = [None, None, None, None];
                        self.screen_ver = None;
                        self.screen_msg = Some((e, false));
                    }
                }
            }
            Job::ScreenVersion => {
                let ver = (|| -> Result<Option<[u8; 2]>, String> {
                    let mut s = self.session()?;
                    s.ips_version()
                })();
                match ver {
                    Ok(v) => self.screen_ver = v,
                    Err(_) => self.screen_ver = None,
                }
            }
            Job::Names => {
                let r = (|| -> Result<(), String> {
                    let data = self.session()?.read_param_all(P_CONFIG_NAME)?;
                    let mut names = Vec::new();
                    for i in 0..CONFIGS {
                        let chunk = &data[i * 64..(i + 1) * 64];
                        let end = chunk.iter().position(|b| *b == 0).unwrap_or(chunk.len());
                        let s = String::from_utf8_lossy(&chunk[..end]).trim().to_string();
                        names.push(if s.is_empty() { default_config_name(i) } else { s });
                    }
                    self.config_names = names;
                    Ok(())
                })();
                if let Err(e) = r {
                    self.toast_bad(format!("读取配置名失败：{e}"));
                }
            }
        }
    }

    fn apply_light(&mut self) {
        if self.demo {
            self.toast_ok(format!("已应用固件灯效：{}", self.light.effect_name()));
            return;
        }
        let data = self.light.encode();
        let r = (|| -> Result<(), String> {
            let mut s = self.session()?;
            s.write_param(P_LIGHT_MODE, 0, &data, 1)?;
            Ok(())
        })();
        match r {
            Ok(()) => self.toast_ok(format!("已应用固件灯效：{}", self.light.effect_name())),
            Err(e) => self.toast_bad(format!("应用失败：{e}")),
        }
    }

    fn apply_static(&mut self) {
        let rgb = light::static_colors(&self.static_colors);
        let flags = light::static_flags(&self.static_sel);
        if self.demo {
            self.dirty_light = true;
            self.toast_ok("已应用逐键静态配色（演示）");
            return;
        }
        let r = (|| -> Result<(), String> {
            let mut s = self.session()?;
            s.write_param(P_KEY_RGB, 0, &rgb, 3)?;
            s.write_param(P_KEY_STATIC, 0, &flags, 1)?;
            Ok(())
        })();
        match r {
            Ok(()) => self.toast_ok("已应用逐键静态配色"),
            Err(e) => self.toast_bad(format!("应用失败：{e}")),
        }
    }

    fn clear_static(&mut self) {
        self.static_sel = [false; LIGHTS];
        if self.demo {
            self.toast_ok("已恢复动态灯效（演示）");
            return;
        }
        let flags = [0u8; 82];
        let r = (|| -> Result<(), String> {
            self.session()?.write_param(P_KEY_STATIC, 0, &flags, 1)?;
            Ok(())
        })();
        match r {
            Ok(()) => self.toast_ok("已恢复动态灯效"),
            Err(e) => self.toast_bad(format!("恢复失败：{e}")),
        }
    }

    fn save_macro(&mut self, index: usize) {
        let actions = self.macros[index].actions.clone();
        if actions.is_empty() {
            self.toast_bad("宏内容为空");
            return;
        }
        let bytes = match macros::encode_actions(&actions) {
            Ok(b) => b,
            Err(e) => {
                self.toast_bad(e);
                return;
            }
        };
        let offset = match macros::find_free_offset(&self.macros, index, bytes.len()) {
            Some(o) => o,
            None => {
                self.toast_bad("动作区容量不足");
                return;
            }
        };
        if self.demo {
            self.macros[index].enabled = true;
            self.macros[index].byte_offset = offset;
            self.toast_ok(format!("宏 {} 已保存（{} 个动作）", index + 1, actions.len()));
            return;
        }
        let r = (|| -> Result<(), String> {
            let mut s = self.session()?;
            s.write_param(P_MACRO_DATA, offset, &bytes, 1)?;
            s.write_param(P_MACRO_OFFSET, (2 * index) as u16, &offset.to_le_bytes(), 2)?;
            s.write_param(P_MACRO_COUNT, (2 * index) as u16, &(actions.len() as u16).to_le_bytes(), 2)?;
            s.write_param(P_MACRO_ENABLED, index as u16, &[1], 1)?;
            Ok(())
        })();
        match r {
            Ok(()) => {
                self.macros[index].enabled = true;
                self.macros[index].byte_offset = offset;
                self.toast_ok(format!("宏 {} 已保存到键盘", index + 1));
            }
            Err(e) => self.toast_bad(format!("保存失败：{e}")),
        }
    }

    fn clear_macro(&mut self, index: usize) {
        self.macros[index].actions.clear();
        self.macros[index].enabled = false;
        if self.demo {
            self.toast_ok(format!("宏 {} 已清空", index + 1));
            return;
        }
        let r = (|| -> Result<(), String> {
            let mut s = self.session()?;
            s.write_param(P_MACRO_COUNT, (2 * index) as u16, &0u16.to_le_bytes(), 2)?;
            s.write_param(P_MACRO_ENABLED, index as u16, &[0], 1)?;
            Ok(())
        })();
        match r {
            Ok(()) => self.toast_ok(format!("宏 {} 已清空", index + 1)),
            Err(e) => self.toast_bad(format!("清空失败：{e}")),
        }
    }

    fn apply_adv(&mut self) {
        let rec = self.adv[self.adv_sel];
        if rec.mode == 0 {
            self.toast_bad("请选择高级键模式");
            return;
        }
        if rec.key1 as usize >= SLOTS {
            self.toast_bad("主键越界");
            return;
        }
        if rec.out_key == 0 {
            self.toast_bad("请选择输出键");
            return;
        }
        if self.demo {
            self.toast_ok(format!("槽 {} 已写入 {}", self.adv_sel + 1, rec.mode_label()));
            return;
        }
        let data = rec.encode();
        let slot = self.adv_sel;
        let off = 12 * slot;
        let r = (|| -> Result<(), String> {
            let mut s = self.session()?;
            s.write_param(P_ADV_DATA, off as u16, &data, 12)?;
            s.write_param(P_ADV_MODE, slot as u16, &[rec.mode], 1)?;
            Ok(())
        })();
        match r {
            Ok(()) => self.toast_ok(format!("槽 {} 已写入 {}", self.adv_sel + 1, rec.mode_label())),
            Err(e) => self.toast_bad(format!("写入失败：{e}")),
        }
    }

    /// 高级键改一下就写进键盘（无成功提示，失败才提示）
    fn adv_write_now(&mut self) {
        let rec = self.adv[self.adv_sel];
        if rec.mode == 0 {
            return;
        }
        if rec.key1 as usize >= SLOTS || rec.out_key == 0 {
            return;
        }
        if self.demo {
            return;
        }
        let data = rec.encode();
        let slot = self.adv_sel;
        let r = (|| -> Result<(), String> {
            let mut s = self.session()?;
            s.write_param(P_ADV_DATA, (12 * slot) as u16, &data, 12)?;
            s.write_param(P_ADV_MODE, slot as u16, &[rec.mode], 1)?;
            Ok(())
        })();
        if let Err(e) = r {
            self.toast_bad(format!("写入失败：{e}"));
        }
    }

    /// 把当前宏绑到某个键（直接写键表）
    fn bind_macro_to(&mut self, slot: usize) {
        if slot >= SLOTS {
            return;
        }
        let code = 151 + self.macro_sel as i16;
        self.draft[self.layer][slot] = code;
        self.write_slot(self.layer, slot, code);
        if let Some(b) = self.bindings.get_mut(slot) {
            *b = Binding { key: slot as u8, layer: self.layer as u8, stop_type: 0, macro_index: self.macro_sel as u8, repeat: 1 };
        }
        self.toast_ok(format!("宏 {} 绑到 {}", self.macro_sel + 1, keys::slot_name(slot)));
    }

    fn set_rate(&mut self, v: u8) {
        if self.demo {
            self.status.report_rate = v;
            self.toast_ok(format!("回报率已设为 {}", REPORT_RATES.get(v as usize).copied().unwrap_or(0)));
            return;
        }
        let r = (|| -> Result<(), String> {
            self.session()?.write_param(P_REPORT_RATE, 0, &[v], 1)?;
            Ok(())
        })();
        match r {
            Ok(()) => {
                self.status.report_rate = v;
                self.toast_ok(format!("回报率已设为 {} Hz", REPORT_RATES.get(v as usize).copied().unwrap_or(0)));
            }
            Err(e) => self.toast_bad(format!("写入失败：{e}")),
        }
    }

    fn set_input_mode(&mut self) {
        let data = [self.mac_mode as u8, self.win_locked as u8];
        if self.demo {
            self.toast_ok("系统模式已更新（演示）");
            return;
        }
        let r = (|| -> Result<(), String> {
            self.session()?.write_param(P_INPUT_MODE, 0, &data, 1)?;
            Ok(())
        })();
        match r {
            Ok(()) => self.toast_ok("系统模式已更新"),
            Err(e) => self.toast_bad(format!("写入失败：{e}")),
        }
    }

    fn set_sleep(&mut self) {
        let l = (self.sleep_light * 60).to_le_bytes();
        let d = (self.sleep_deep * 60).to_le_bytes();
        let data = [l[0], l[1], d[0], d[1]];
        if self.demo {
            self.status.sleep_light_min = self.sleep_light;
            self.status.sleep_deep_min = self.sleep_deep;
            self.toast_ok("休眠时间已更新（演示）");
            return;
        }
        let r = (|| -> Result<(), String> {
            self.session()?.write_param(P_SLEEP, 0, &data, 2)?;
            Ok(())
        })();
        match r {
            Ok(()) => {
                self.status.sleep_light_min = self.sleep_light;
                self.status.sleep_deep_min = self.sleep_deep;
                self.toast_ok("休眠时间已更新");
            }
            Err(e) => self.toast_bad(format!("写入失败：{e}")),
        }
    }

    fn set_debounce(&mut self) {
        let down = self.deb_down.clone();
        let up = self.deb_up.clone();
        if self.demo {
            self.toast_ok("消抖参数已更新（演示）");
            return;
        }
        let r = (|| -> Result<(), String> {
            let mut s = self.session()?;
            s.write_param(P_DEBOUNCE_DOWN, 0, &down, 1)?;
            s.write_param(P_DEBOUNCE_UP, 0, &up, 1)?;
            Ok(())
        })();
        match r {
            Ok(()) => self.toast_ok("消抖参数已更新"),
            Err(e) => self.toast_bad(format!("写入失败：{e}")),
        }
    }

    fn factory_reset(&mut self) {
        if self.demo {
            self.keymap = default_keymap();
            self.light = LightState::default();
            self.toast_ok("已恢复出厂（演示）");
            return;
        }
        let r = (|| -> Result<(), String> {
            self.session()?.factory_reset()?;
            Ok(())
        })();
        match r {
            Ok(()) => {
                self.toast_ok("已发送恢复出厂命令，稍后重新读取");
                self.jobs.extend([Job::Keymap, Job::Light, Job::Macros, Job::Advanced]);
            }
            Err(e) => self.toast_bad(format!("恢复失败：{e}")),
        }
    }

    fn switch_profile(&mut self, idx: usize) {
        if self.demo {
            self.status.config = idx;
            self.toast_ok(format!("已切换到 {}", self.config_names[idx]));
            return;
        }
        let r = (|| -> Result<(), String> {
            self.session()?.write_param(P_CURRENT_CONFIG, 0, &[idx as u8], 1)?;
            Ok(())
        })();
        match r {
            Ok(()) => {
                self.status.config = idx;
                self.toast_ok(format!("已切换到 {}", self.config_names[idx]));
                self.jobs.extend([Job::Keymap, Job::Light, Job::Macros, Job::Advanced]);
            }
            Err(e) => self.toast_bad(format!("切换失败：{e}")),
        }
    }

    // ———————————— 输入事件 ————————————

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        self.mouse = (x, y);
        if let Some(sl) = self.drag {
            self.apply_slider(sl, x);
        }
    }

    pub fn on_mouse_down(&mut self, x: f32, y: f32) {
        self.mouse = (x, y);
        let hit = self.hits.iter().rev().find(|h| h.rect.contains(x, y)).map(|h| h.act);
        if let Some(act) = hit {
            self.dispatch(act, x);
        }
    }

    pub fn on_mouse_up(&mut self) {
        self.drag = None;
    }

    pub fn on_wheel(&mut self, _x: f32, _y: f32, delta: f32) {
        let area = self
            .hits
            .iter()
            .rev()
            .find(|h| h.rect.contains(self.mouse.0, self.mouse.1))
            .and_then(|h| if let Act::Scroll(a) = h.act { Some(a) } else { None });
        if let Some(a) = area {
            self.bump_scroll(a, -delta * 42.0);
        } else {
            // 页面上滚：按当前页的主列表滚动
            let a = match self.page {
                Page::Lighting => ScrollArea::Effects,
                Page::Macro => ScrollArea::Actions,
                Page::Advanced => ScrollArea::AdvSlots,
                Page::Settings => ScrollArea::Settings,
                _ => ScrollArea::Chooser,
            };
            self.bump_scroll(a, -delta * 42.0);
        }
    }

    fn bump_scroll(&mut self, area: ScrollArea, dy: f32) {
        if let Some(slot) = self.scroll.iter_mut().find(|s| s.0 == area) {
            slot.1 = (slot.1 + dy).max(0.0);
        }
    }

    fn scroll_of(&self, area: ScrollArea) -> f32 {
        self.scroll.iter().find(|s| s.0 == area).map(|s| s.1).unwrap_or(0.0)
    }

    pub fn on_char(&mut self, ch: u32) {
        if !self.search_focus {
            return;
        }
        if let Some(c) = char::from_u32(ch) {
            if !c.is_control() {
                self.search.push(c);
                self.scroll_reset(ScrollArea::Chooser);
            }
        }
    }

    pub fn on_key_down(&mut self, vk: u16) {
        // 搜索框聚焦时接管退格与 Esc
        if self.search_focus {
            if vk == 0x08 {
                self.search.pop();
                self.scroll_reset(ScrollArea::Chooser);
                return;
            }
            if vk == 0x1B {
                self.search_focus = false;
                return;
            }
        }
        if self.recording {
            if vk == 0x1B {
                self.recording = false;
                return;
            }
            if let Some(code) = vk_to_keycode(vk) {
                let now = Instant::now();
                let delay = self
                    .rec_started
                    .and_then(|t| now.checked_duration_since(t))
                    .map(|d| d.as_millis().min(60000) as u16)
                    .unwrap_or(0);
                let actions = &mut self.macros[self.macro_sel].actions;
                actions.push(Action { keycode: code, down: true, delay_ms: delay });
                self.rec_started = Some(now);
            }
            return;
        }
    }

    pub fn on_key_up(&mut self, vk: u16) {
        if self.recording {
            if let Some(code) = vk_to_keycode(vk) {
                let now = Instant::now();
                let delay = self
                    .rec_started
                    .and_then(|t| now.checked_duration_since(t))
                    .map(|d| d.as_millis().min(60000) as u16)
                    .unwrap_or(0);
                let actions = &mut self.macros[self.macro_sel].actions;
                actions.push(Action { keycode: code, down: false, delay_ms: delay });
                self.rec_started = Some(now);
            }
        }
    }

    pub fn on_focus_lost(&mut self) {
        self.recording = false;
    }

    pub fn on_escape(&mut self) {
        self.recording = false;
        self.pick = None;
        self.drag = None;
    }

    pub fn hover_cursor(&self) -> u8 {
        self.hits
            .iter()
            .rev()
            .find(|h| h.rect.contains(self.mouse.0, self.mouse.1))
            .map(|h| h.cursor)
            .unwrap_or(0)
    }

    /// 定时器：跑后台作业、推实时灯效、过期提示。返回是否需要重绘
    /// 取走本帧脏区（None = 需要整窗重绘）
    pub fn take_dirty(&mut self) -> Option<Rect> {
        self.dirty.take()
    }

    pub fn on_tick(&mut self) -> bool {
        let mut redraw = false;
        // 只有灯效推流这一种刷新可以只重绘预览卡；出现任何别的重绘原因就整窗重绘
        let mut whole_window = false;
        if let Some(j) = self.jobs.pop_front() {
            self.run_job(j);
            redraw = true;
            whole_window = true;
        }
        if self.tick_screen() {
            redraw = true;
            whole_window = true;
        }
        if self.tick_rec() {
            redraw = true;
            whole_window = true;
        }
        if (self.screen_job.is_some() || self.rec.countdown.is_some()) && self.page == Page::Workshop {
            redraw = true;
            whole_window = true;
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        self.clock += dt;
        // 侧栏宽度与选中高亮缓动（换页时高亮块滑过去，不是跳）
        let k = (dt * 16.0).clamp(0.0, 1.0);
        let target_w = if self.sidebar_collapsed { SIDEBAR_MINI } else { SIDEBAR_FULL };
        if (self.sidebar_w - target_w).abs() > 0.05 {
            self.sidebar_w += (target_w - self.sidebar_w) * k;
            if (self.sidebar_w - target_w).abs() <= 0.05 {
                self.sidebar_w = target_w;
            }
            redraw = true;
            whole_window = true;
        }
        let target_y = self.page_y(self.page);
        if (self.sel_y - target_y).abs() > 0.05 {
            self.sel_y += (target_y - self.sel_y) * k;
            if (self.sel_y - target_y).abs() <= 0.05 {
                self.sel_y = target_y;
            }
            redraw = true;
        }
        // 跑几天后 f32 的秒精度不够，时钟到 3000 秒就折回，引擎同步基准保持连续
        if self.clock > 3000.0 {
            self.clock -= 3000.0;
            self.engine.rebase(3000.0);
        }
        if self.page == Page::Lighting && (self.streaming || self.static_mode) {
            redraw = true;
        }
        if self.streaming && self.page == Page::Lighting {
            // 逐键底色直接同步「静态配色」面板里的颜色
            self.engine.base = self.static_colors;
            // 有层要用频谱才去抓系统声音，避免白占资源
            let wants_audio = self.engine.layers.iter().any(|l| l.on && l.effect.needs_audio());
            if wants_audio && !self.audio.attached && self.audio.error.is_none() {
                let _ = self.audio.attach();
            }
            if wants_audio {
                if let Some(bands) = self.audio.poll() {
                    self.engine.feed_audio(&bands);
                }
            }
            let mut downs = *self.keys.down();
            if self.keys.events == 0 {
                // 还没收到真实按键（预览或不装键盘时）：用一个游走的虚拟按键保持画面有生命力
                self.demo_step += dt;
                let idx = ((self.clock * 2.2) as usize) % 81;
                downs[idx] = true;
            }
            let colors = self.engine.render(self.clock, dt, &downs);
            self.live_colors = colors;
            if !self.demo {
                // 只投帧给后台线程：界面不再同步等 HID 写完，2.4G 慢的时候也不会拖住消息循环
                self.ensure_streamer();
                if let Some(st) = &self.streamer {
                    st.push(&light::realtime_frame(&colors));
                }
            }
        }
        if !self.streaming {
            // 停流后不再占用后台线程发送（线程闲置等待，但把状态收一下更干净）
            self.stop_streamer();
        }
        if let Some(t) = &self.toast {
            if now.duration_since(t.at).as_secs_f32() > 3.2 {
                self.toast = None;
                redraw = true;
                whole_window = true;
            } else if now.duration_since(t.at).as_secs_f32() < 0.1 {
                redraw = true;
                whole_window = true;
            }
        }
        // 决定脏区：只有「刷新原因仅为灯效帧」时才只重绘预览卡，否则整窗
        self.dirty = if !whole_window && redraw && self.page == Page::Lighting && self.streaming {
            self.light_card
        } else {
            None
        };
        redraw
    }

    pub fn shutdown(&mut self) {
        // 退出前把最后一张静态画面写进去（关灯/保底），再收线程
        self.stop_streamer();
        if self.streaming && !self.demo {
            let frame = light::realtime_frame(&self.static_colors);
            let _ = self.with_session(|s| s.write_realtime(&frame));
        }
        self.drop_streamer();
    }

    fn apply_slider(&mut self, sl: Slider, x: f32) {
        // 由 paint 记录条的位置：这里用固定宽度换算（滑块宽度 220）
        let r = self.slider_rect(sl);
        if r.w <= 0.0 {
            return;
        }
        let t = ((x - r.x) / r.w).clamp(0.0, 1.0);
        match sl {
            Slider::Hue => {
                self.light.h = (t * 255.0) as u8;
                self.pick_hue = self.light.h;
            }
            Slider::Sat => self.light.s = (t * 255.0) as u8,
            Slider::Val => self.light.v = (t * 240.0) as u8,
            Slider::Speed => self.light.speed = (t * 255.0) as u8,
            Slider::RtSpeed => self.engine.layers[self.sel_layer].speed = 0.2 + t * 2.8,
            Slider::LLevel => self.engine.layers[self.sel_layer].level = t.clamp(0.0, 1.0),
            Slider::LWidth => self.engine.layers[self.sel_layer].width = 0.04 + t * 0.30,
            Slider::LPhase => self.engine.layers[self.sel_layer].phase = t * 8.0 - 4.0,
            Slider::LPan => self.engine.layers[self.sel_layer].pan = t - 0.5,
            Slider::Hold => {
                let v = (t * 255.0) as u8;
                self.adv[self.adv_sel].hold_10ms = v;
            }
        }
    }

    fn slider_rect(&self, sl: Slider) -> Rect {
        // 滑块在绘制时登记为 Slider 命中区，这里取最近一次登记的矩形
        self.hits
            .iter()
            .rev()
            .find(|h| matches!(h.act, Act::Slider(s) if s == sl))
            .map(|h| h.rect)
            .unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0))
    }


    /// 自检用：随机派发界面动作，验证状态机在乱点的情况下不崩
    pub fn fuzz_actions(&mut self, seed: u32, rounds: usize) -> usize {
        let mut x = seed | 1;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x
        };
        let pages = [Page::Keymap, Page::Lighting, Page::Macro, Page::Advanced, Page::Workshop, Page::Settings];
        let mut handled = 0usize;
        for _ in 0..rounds {
            let r = next();
            let act = match r % 25 {
                0 => Act::Nav(pages[(r as usize >> 5) % pages.len()]),
                1 => Act::LightCat((r as usize >> 3) % 2),
                2 => Act::LayerSel((r as usize >> 4) as u8 % 3),
                3 => Act::LayerOn((r as usize >> 6) as u8 % 3),
                4 => Act::LayerFx((r as usize >> 7) as usize % r75_light::EFFECT_ORDER.len()),
                5 => Act::LayerBlend((r as usize >> 8) % 4),
                6 => Act::PalettePick((r as usize >> 9) % 12),
                7 => Act::ToggleStream,
                8 => Act::LayerBase,
                9 => Act::Direction(r & 1 == 0),
                10 => Act::ToggleLight,
                11 => Act::ApplyLight,
                12 => Act::ResetLightParams,
                13 => Act::Slider(Slider::LLevel),
                14 => Act::Slider(Slider::LWidth),
                15 => Act::Slider(Slider::RtSpeed),
                16 => Act::EffectPick((r as usize >> 2) as u8 % 34),
                17 => Act::LightGroup((r as usize >> 11) % 7),
                18 => Act::Rate((r as usize >> 12) as u8 % 4),
                19 => Act::SelectAllLights,
                20 => Act::ClearStatic,
                21 => Act::BandPick((r as usize >> 5) % 6),
                22 => Act::LayerCopy,
                23 => Act::Slider(Slider::LPhase),
                _ => Act::Slider(Slider::LPan),
            };
            self.dispatch(act, ((r >> 3) % 900) as f32);
            handled += 1;
            // 顺带把鼠标事件也乱撒一遍
            if r % 7 == 0 {
                self.on_mouse_move(((r >> 5) % 1240) as f32, ((r >> 9) % 820) as f32);
                self.on_mouse_down(((r >> 13) % 1240) as f32, ((r >> 17) % 820) as f32);
                self.on_mouse_up();
            }
            let _ = self.on_tick();
            if self.engine.layers.iter().any(|l| l.level.is_nan() || l.speed.is_nan() || l.width.is_nan() || l.phase.is_nan() || l.pan.is_nan()) {
                return handled;
            }
        }
        handled
    }

    fn dispatch(&mut self, act: Act, x: f32) {
        match act {
            Act::ToggleSidebar => {
                self.sidebar_collapsed = !self.sidebar_collapsed;
            }
            Act::Nav(p) => {
                self.page = p;
                self.pick = None;
                // 进工坊且模块位是屏幕时自动重读一遍槽位，省得手动点「重新读取」
                if p == Page::Workshop && !self.demo && self.status.connected {
                    if self.detect.is_none() {
                        self.jobs.push_back(Job::DetectModule);
                    }
                    if self.module == Module::Screen && self.screen_job.is_none() {
                        self.jobs.push_back(Job::ScreenList);
                        self.jobs.push_back(Job::ScreenVersion);
                    }
                }
            }
            Act::Reconnect => {
                self.drop_streamer();
                self.session = None;
                self.status.connected = false;
                self.jobs.push_back(Job::Connect);
            }
            Act::Refresh => {
                if self.demo {
                    self.toast_ok("演示模式：数据未变");
                } else {
                    self.jobs.extend([Job::Status, Job::Keymap, Job::Light, Job::Macros, Job::Advanced, Job::Debounce, Job::Sleep, Job::Names]);
                    self.toast_ok("正在重新读取");
                }
            }
            Act::Layer(i) => {
                self.layer = i;
                self.sel_slot = Some(0);
            }
            Act::SelectSlot(slot) => {
                self.sel_slot = Some(slot);
                self.knob_sel = if slot >= 81 { Some(slot) } else { None };
                // 把「可分配的键值」切到这个键当前值所在的分类，避免选中项在别的分类里看不到
                if let Some(code) = self.draft[self.layer].get(slot).copied() {
                    if let Some(cat) = Self::cat_for_code(code) {
                        self.chooser_cat = cat;
                        self.scroll_reset(ScrollArea::Chooser);
                    }
                }
            }
            Act::Assign(code) => match self.pick {
                Some(PickTarget::AdvKey1) => self.adv[self.adv_sel].key1 = slot_of_code(code),
                Some(PickTarget::AdvKey2) => self.adv[self.adv_sel].key2 = slot_of_code(code),
                Some(PickTarget::AdvOut) => self.adv[self.adv_sel].out_key = code,
                None => {
                    if let Some(slot) = self.sel_slot {
                        if slot < SLOTS {
                            self.draft[self.layer][slot] = code;
                            // 改完立刻写进键盘，不再需要「写入键盘」这一步
                            self.write_slot(self.layer, slot, code);
                        }
                    }
                }
            },
            Act::ResetSlot => {
                if let Some(slot) = self.sel_slot {
                    if slot < SLOTS {
                        let code = if slot < 81 { KEYS[slot].default_code } else { 1000 };
                        self.draft[self.layer][slot] = code;
                        self.write_slot(self.layer, slot, code);
                    }
                }
            }
            Act::OpenKnob(slot) => {
                self.sel_slot = Some(slot);
                self.knob_sel = Some(slot);
            }
            Act::Scroll(_) => {}
            Act::Slider(sl) => {
                self.drag = Some(sl);
                self.apply_slider(sl, x);
            }
            Act::EffectPick(id) => {
                self.light.mode = id;
                self.static_mode = false;
            }
            Act::ApplyLight => self.apply_light(),
            Act::ToggleLight => {
                self.light.enabled = !self.light.enabled;
                self.apply_light();
            }
            Act::RtPick(i) => {
                if let Some(fx) = r75_light::EFFECT_ORDER.get(i) {
                    self.engine.layers[self.sel_layer].effect = *fx;
                    self.engine.layers[self.sel_layer].on = true;
                }
                self.streaming = true;
            }
            Act::LayerSel(i) => {
                self.sel_layer = (i as usize).min(r75_light::LAYERS - 1);
            }
            Act::LayerOn(i) => {
                let i = (i as usize).min(r75_light::LAYERS - 1);
                self.engine.layers[i].on = !self.engine.layers[i].on;
            }
            Act::LayerFx(i) => {
                if let Some(fx) = r75_light::EFFECT_ORDER.get(i) {
                    let li = self.sel_layer;
                    self.engine.layers[li].effect = *fx;
                    self.engine.layers[li].on = true;
                    if *fx == RtEffect::StaticBase && li == 0 {
                        // 选逐键底色时直接切到上色模式
                        self.static_mode = true;
                        if !self.demo {
                            self.jobs.push_back(Job::Static);
                        }
                    }
                }
            }
            Act::LayerBlend(i) => {
                if let Some(b) = r75_light::BLENDS.get(i) {
                    self.engine.layers[self.sel_layer].blend = *b;
                }
            }
            Act::AudioAttach => {
                self.audio.stop();
                self.audio.error = None;
                match self.audio.attach() {
                    Ok(()) => self.toast_ok("已接上系统声音，音乐律动可以跑了"),
                    Err(e) => self.toast_bad(&e),
                }
            }
            Act::ThemePick(i) => {
                if let Some(th) = r75_light::THEMES.get(i) {
                    self.engine.layers = th.layers;
                    self.engine.brightness = th.brightness;
                    self.sel_layer = 1;
                    self.streaming = true;
                    self.toast_ok(&format!("已套用「{}」：{}", th.name, th.desc));
                }
            }
            Act::BandPick(i) => {
                let b = (i as u8).min(3);
                self.engine.layers[self.sel_layer].band = b;
                let name = ["全频", "低频", "中频", "高频"][b as usize];
                self.toast_ok(&format!("层 {} 只听{}", self.sel_layer + 1, name));
            }
            Act::LayerCopy => {
                // 把当前层原样搬到下一层，再手动改相位 / 平移，就是为了比着调
                let cur = self.engine.layers[self.sel_layer];
                let from = self.sel_layer;
                let to = (from + 1) % r75_light::LAYERS;
                self.engine.layers[to] = cur;
                self.engine.layers[to].on = true;
                self.sel_layer = to;
                self.toast_ok(&format!("层 {} 已复制到层 {}，改相位就错拍了", from + 1, to + 1));
            }
            Act::LayerBase => {
                self.sel_layer = 0;
                self.engine.layers[0].effect = RtEffect::StaticBase;
                self.engine.layers[0].on = true;
                self.static_mode = true;
                if !self.demo {
                    self.jobs.push_back(Job::Static);
                }
            }
            Act::ToggleStream => {
                self.streaming = !self.streaming;
                if self.streaming {
                    self.static_mode = false;
                    self.toast_ok("实时灯效推流已开启（30fps）");
                } else {
                    self.toast_ok("实时灯效推流已停止，键盘恢复固件灯效");
                }
            }
            Act::PalettePick(i) => {
                if self.light_cat == 1 && !self.base_mode() {
                    // 软件模式：色块直接改选中层的色相 / 饱和度
                    let p = r75_light::PALETTES[i % r75_light::PALETTES.len()];
                    let li = self.sel_layer;
                    self.engine.layers[li].hue = p.hue;
                    self.engine.layers[li].hue2 = p.hue2;
                    self.engine.layers[li].sat = p.sat;
                    self.toast_ok(&format!("层 {} 已套用「{}」", li + 1, p.name));
                    return;
                }
                let c = self.palette[i];
                for l in 0..LIGHTS {
                    if self.static_sel[l] {
                        self.static_colors[l] = c;
                    }
                }
                // 未选灯位时给整键盘铺色
                if self.static_sel.iter().all(|s| !*s) {
                    self.static_colors = [c; LIGHTS];
                    self.static_sel = [true; LIGHTS];
                }
            }
            Act::ToggleStatic(i) => {
                if i < LIGHTS {
                    self.static_sel[i] = !self.static_sel[i];
                }
            }
            Act::SelectAllLights => {
                let all = self.static_sel.iter().all(|s| *s);
                self.static_sel = [!all; LIGHTS];
            }
            Act::ApplyStatic => self.apply_static(),
            Act::ClearStatic => self.clear_static(),
            Act::MacroPick(i) => {
                self.macro_sel = i;
                self.recording = false;
            }
            Act::MacroRecord => {
                self.recording = true;
                self.rec_started = Some(Instant::now());
                self.toast_ok("录制中：在键盘上敲按键，Esc 结束");
            }
            Act::MacroStop => self.recording = false,
            Act::MacroSave => self.save_macro(self.macro_sel),
            Act::MacroClear => self.clear_macro(self.macro_sel),
            Act::MacroDelay(i, d) => {
                if let Some(a) = self.macros[self.macro_sel].actions.get_mut(i) {
                    let v = a.delay_ms as i32 + d * 10;
                    a.delay_ms = v.clamp(0, 60000) as u16;
                }
            }
            Act::MacroDrop(i) => {
                if i < self.macros[self.macro_sel].actions.len() {
                    self.macros[self.macro_sel].actions.remove(i);
                }
            }
            Act::AdvPick(i) => self.adv_sel = i,
            Act::AdvMode(m) => {
                let rec = &mut self.adv[self.adv_sel];
                rec.mode = m;
                if m != 0 && rec.key1 == 0 {
                    if let Some(slot) = self.sel_slot {
                        rec.key1 = slot.min(80) as u8;
                    }
                }
                if m == 0 {
                    let i = self.adv_sel;
                    if !self.demo {
                        let _ = self.write_adv_off_at(i);
                    }
                } else {
                    self.adv_write_now();
                }
            }
            // 键位不再跳页去选，直接在本页键盘上点
            Act::AdvField(f) => {
                self.pick = Some(match f {
                    0 => PickTarget::AdvKey1,
                    1 => PickTarget::AdvKey2,
                    _ => PickTarget::AdvOut,
                });
            }
            Act::AdvApply => self.apply_adv(),
            Act::AdvClear => {
                self.adv[self.adv_sel] = AdvancedKey::default();
                if !self.demo {
                    let i = self.adv_sel;
                    let _ = self.write_adv_off_at(i);
                }
            }
            Act::AdvSocdTo(v) => {
                self.adv[self.adv_sel].socd = v.min(4);
                self.adv_write_now();
            }
            Act::AdvKeyFromBoard(slot) => {
                let slot = slot.min(80);
                let pending = self.pick.take();
                match pending {
                    Some(PickTarget::AdvOut) => {
                        self.adv[self.adv_sel].out_key = KEYS[slot].default_code;
                    }
                    Some(PickTarget::AdvKey2) => self.adv[self.adv_sel].key2 = slot as u8,
                    _ => {
                        let rec = &mut self.adv[self.adv_sel];
                        rec.key1 = slot as u8;
                        if rec.mode == 0 {
                            rec.mode = advanced::MODE_MT;
                        }
                        if rec.out_key == 0 {
                            rec.out_key = KEYS[slot].default_code;
                        }
                    }
                }
                self.sel_slot = Some(slot);
                self.adv_write_now();
            }
            Act::AdvDrop(i) => {
                if i < ADVANCED_SLOTS {
                    self.adv[i] = AdvancedKey::default();
                    if !self.demo {
                        let _ = self.write_adv_off_at(i);
                    }
                    if self.adv_sel == i {
                        self.adv_sel = i;
                    }
                }
            }
            Act::MacroBind(slot) => self.bind_macro_to(slot),
            Act::Rate(v) => self.set_rate(v),
            Act::MacMode(v) => {
                self.mac_mode = v;
                self.set_input_mode();
            }
            Act::WinLock => {
                self.win_locked = !self.win_locked;
                self.set_input_mode();
            }
            Act::DebTo(v) => {
                for d in self.deb_down.iter_mut() {
                    *d = v;
                }
                for d in self.deb_up.iter_mut() {
                    *d = v;
                }
                self.set_debounce();
            }
            Act::SleepLightTo(v) => {
                self.sleep_light = v;
                self.set_sleep();
            }
            Act::SleepDeepTo(v) => {
                self.sleep_deep = v;
                self.set_sleep();
            }
            Act::FactoryReset => self.factory_reset(),
            Act::Profile(i) => self.switch_profile(i),
            Act::ToggleProfile => {
                let c = self.status.config;
                self.enabled_configs[c] = !self.enabled_configs[c];
                if !self.demo {
                    let data = self.enabled_configs.iter().map(|b| *b as u8).collect::<Vec<u8>>();
                    if let Some(mut s) = self.sess() {
                        let _ = s.write_param(P_ENABLED_CONFIGS, 0, &data, 1);
                    }
                }
                self.toast_ok("配置启用状态已更新");
            }
            Act::ApplyKeys => self.apply_keys(),
            Act::RevertKeys => {
                self.draft = self.keymap.clone();
                self.dirty_keys = false;
                self.restore_all_confirm = false;
                self.toast_ok("已撤销未写入的键位改动");
            }
            Act::RestoreAll => {
                if self.restore_all_confirm {
                    for slot in 0..SLOTS {
                        self.draft[self.layer][slot] = if slot < 81 { KEYS[slot].default_code } else { 1000 };
                    }
                    self.dirty_keys = true;
                    self.restore_all_confirm = false;
                    self.toast_ok(format!("第 {} 层已恢复出厂默认，点「写入键盘」生效", self.layer + 1));
                } else {
                    self.restore_all_confirm = true;
                    self.toast_ok("再点一次「恢复全部默认」确认");
                }
            }
            Act::FocusSearch => self.search_focus = true,
            Act::ClearSearch => {
                self.search.clear();
                self.search_focus = true;
            }
            Act::ChooserCat(i) => {
                self.chooser_cat = i;
                self.scroll_reset(ScrollArea::Chooser);
            }
            Act::SetModule(m) => {
                let m = match m {
                    1 => Module::Knob,
                    2 => Module::Screen,
                    3 => Module::Matrix,
                    _ => Module::None,
                };
                self.module = m;
                self.scroll_reset(ScrollArea::Workshop);
                self.screen_msg = None;
                if m != Module::Knob {
                    if let Some(slot) = self.sel_slot {
                        if slot >= 81 {
                            self.sel_slot = Some(0);
                        }
                    }
                }
                self.toast_ok(match m {
                    Module::None => "模块位：空着（出厂默认）",
                    Module::Knob => "模块位：旋钮模块，可在工坊里分配三个旋钮动作",
                    Module::Screen => "模块位：IPS 屏幕，可在工坊里管理 4 个素材槽",
                    Module::Matrix => "模块位：矩阵屏（49 灯位），灯效编辑等接上实物再补",
                });
                if m == Module::Screen && !self.demo {
                    self.jobs.push_back(Job::ScreenList);
                    self.jobs.push_back(Job::ScreenVersion);
                }
            }
            Act::DetectModule => {
                if self.demo {
                    self.detect = Some(ModuleReport::matrix(Some(mmod::MatrixMode {
                        enabled: true,
                        mode: 5,
                        speed: 120,
                        direction: 1,
                        color_mode: 2,
                        raw: [1 | (5 << 2), 0, 0, 0, 120, 1, 0, 2],
                    })));
                    self.detect_conflict = None;
                    self.toast_ok("演示模式：识别结果按样例显示");
                } else {
                    self.jobs.push_back(Job::DetectModule);
                }
            }
            Act::ScreenSlot(v) => self.screen_slot = v.clamp(1, ips::SLOTS),
            Act::ScreenRefresh => {
                if self.demo {
                    self.load_demo_screen();
                    self.toast_ok("演示模式：屏幕数据是样例");
                } else {
                    self.jobs.push_back(Job::ScreenList);
                    self.jobs.push_back(Job::ScreenVersion);
                }
            }
            Act::ScreenRemove => {
                let slot = self.screen_slot;
                if self.demo {
                    self.screen_slots[(slot - 1) as usize] = None;
                    self.screen_msg = Some((format!("槽位 {slot} 已清空（演示）"), true));
                } else if self.screen_slots[(slot - 1) as usize].is_none() {
                    self.screen_msg = Some((format!("槽位 {slot} 本来就是空的"), false));
                } else if let Some(r) = self.with_session(|s| s.ips_remove(slot)) {
                    match r {
                        Ok(()) => {
                            self.screen_msg = Some((format!("槽位 {slot} 已删除"), true));
                            self.jobs.push_back(Job::ScreenList);
                        }
                        Err(e) => self.screen_msg = Some((e, false)),
                    }
                } else {
                    self.screen_msg = Some(("键盘没连上，先插 USB 线".into(), false));
                }
            }
            Act::ScreenUploadGif => {
                if let Some(gif) = self.rec.gif.clone() {
                    self.start_upload(ips::Ext::Gif, gif);
                } else if let Some(path) = crate::dialog::pick_screen_asset("选择 GIF 素材") {
                    match std::fs::read(&path) {
                        Ok(data) => self.start_upload(ips::Ext::Gif, data),
                        Err(e) => self.screen_msg = Some((format!("读不了文件：{e}"), false)),
                    }
                }
            }
            Act::ScreenUploadBin => {
                if let Some(path) = crate::dialog::pick_screen_asset("选择 BIN / PNG 素材") {
                    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                    match std::fs::read(&path) {
                        Ok(data) if ext == "bin" => self.start_upload(ips::Ext::Bin, data),
                        Ok(data) => {
                            let _ = data;
                            match crate::capture::load_png_as_frame(&path) {
                                Ok(rgba) => match ips::encode_bin(&rgba) {
                                    Ok(bin) => self.start_upload(ips::Ext::Bin, bin),
                                    Err(e) => self.screen_msg = Some((e, false)),
                                },
                                Err(e) => self.screen_msg = Some((e, false)),
                            }
                        }
                        Err(e) => self.screen_msg = Some((format!("读不了文件：{e}"), false)),
                    }
                }
            }
            Act::RecOpen => {
                self.rec.open = true;
                self.rec.gif = None;
                self.rec.err = None;
                self.rec.countdown = None;
                self.rec.elapsed = 0.0;
                self.rec.frames.clear();
                if !self.demo {
                    self.rec.wins = crate::capture::list_windows();
                }
                if self.rec.wins.is_empty() {
                    self.rec.src = 0;
                }
            }
            Act::RecStart => {
                if self.demo {
                    self.screen_msg = Some(("演示模式下不抓屏，接上键盘后在真机里录".into(), false));
                } else if self.rec.countdown.is_none() && self.rec.frames_done == 0 {
                    self.rec.gif = None;
                    self.rec.err = None;
                    self.rec.elapsed = 0.0;
                    self.rec.frames_done = 0;
                    self.rec.frames.clear();
                    self.rec.countdown = Some(3.0);
                }
            }
            Act::RecStop => {
                let recording = self.rec.countdown.is_some() || self.rec.frames_done > 0;
                if recording {
                    self.finish_rec();
                } else {
                    self.rec.open = false;
                }
            }
            Act::RecSrc(v) => {
                let max = self.rec.wins.len() as u8;
                self.rec.src = v.min(max);
            }
            Act::RecFps(v) => self.rec.fps = v.min(2),
            Act::RecSecs(v) => self.rec.secs = v.min(2),
            Act::Direction(v) => {
                if self.light_cat == 1 {
                    self.engine.layers[self.sel_layer].reverse = !v;
                } else {
                    self.light.direction = v as u8;
                }
            }
            Act::ColorMode(m) => self.light.color_mode = m,
            Act::LightCat(i) => {
                self.light_cat = i;
                self.scroll_reset(ScrollArea::Effects);
                self.static_mode = false;
                if i != 1 {
                    self.streaming = false;
                }
                if i == 2 && !self.demo {
                    self.jobs.push_back(Job::Static);
                }
            }
            Act::LightGroup(i) => {
                self.light_group = i;
                self.scroll_reset(ScrollArea::Effects);
            }
            Act::ResetLightParams => {
                let mut l = self.light;
                l.h = 160;
                l.s = 255;
                l.v = 230;
                l.speed = 120;
                l.direction = 0;
                l.color_mode = 0;
                self.light = l;
                self.toast_ok("灯效参数已恢复默认，点「应用到键盘」生效");
            }
        }
    }

    fn scroll_reset(&mut self, area: ScrollArea) {
        if let Some(slot) = self.scroll.iter_mut().find(|s| s.0 == area) {
            slot.1 = 0.0;
        }
    }

    /// 把草稿里与键盘不同的槽一次性写入（点「写入键盘」才走这里）
    /// 单个槽即时写入：改一下就落盘，写失败或未连接时退回草稿并提示
    fn write_slot(&mut self, layer: usize, slot: usize, code: i16) {
        if self.demo {
            self.keymap[layer][slot] = code;
            return;
        }
        if self.session.is_none() {
            self.dirty_keys = true;
            self.toast_bad("键盘未连接，改动只留在这台电脑上");
            return;
        }
        let r = (|| -> Result<(), String> {
            self.session()?
                .write_param(P_LAYER0 + layer as u8, (slot * 2) as u16, &code.to_le_bytes(), 2)?;
            Ok(())
        })();
        match r {
            Ok(()) => {
                self.keymap[layer][slot] = code;
                self.dirty_keys = self.draft[layer][slot] != self.keymap[layer][slot];
            }
            Err(e) => {
                self.dirty_keys = true;
                self.toast_bad(format!("写入失败：{e}"));
            }
        }
    }

    fn apply_keys(&mut self) {
        if !self.dirty_keys {
            self.toast_ok("没有需要写入的改动");
            return;
        }
        if self.demo {
            self.keymap = self.draft.clone();
            self.dirty_keys = false;
            self.toast_ok("演示模式：键位已在本地生效");
            return;
        }
        let mut written = 0usize;
        let mut fail: Option<String> = None;
        'outer: for layer in 0..LAYERS {
            for slot in 0..SLOTS {
                if self.draft[layer][slot] == self.keymap[layer][slot] {
                    continue;
                }
                let code = self.draft[layer][slot];
                let r = (|| -> Result<(), String> {
                    self.session()?
                        .write_param(P_LAYER0 + layer as u8, (slot * 2) as u16, &code.to_le_bytes(), 2)?;
                    Ok(())
                })();
                match r {
                    Ok(()) => {
                        self.keymap[layer][slot] = code;
                        written += 1;
                    }
                    Err(e) => {
                        fail = Some(e);
                        break 'outer;
                    }
                }
            }
        }
        match fail {
            None => {
                self.dirty_keys = false;
                self.toast_ok(format!("已写入 {written} 个键位 ✓"));
            }
            Some(e) => {
                // 失败时保留脏标记，剩余改动还能再写一次
                self.toast_bad(format!("写入中断：{e}"));
            }
        }
    }

    fn write_adv_off_at(&mut self, slot: usize) -> Result<(), String> {
        let data = self.adv[slot].encode();
        let off = 12 * slot;
        let mut s = self.session()?;
        s.write_param(P_ADV_DATA, off as u16, &data, 12)?;
        s.write_param(P_ADV_MODE, slot as u16, &[0], 1)?;
        Ok(())
    }
}

/// 键码 → 键位槽（高级键字段用；普通键码按第 1 层键表反查）
fn slot_of_code(code: i16) -> u8 {
    KEYS.iter().find(|k| k.default_code == code).map(|k| k.key_index as u8).unwrap_or(0)
}

/// Windows 虚拟键码 → 协议键码
fn vk_to_keycode(vk: u16) -> Option<i16> {
    Some(match vk {
        0x41..=0x5A => (vk - 0x41) as i16 + 4, // A..Z
        0x30..=0x39 => (vk - 0x30) as i16 + 30, // 1..0
        0x70..=0x7B => (vk - 0x70) as i16 + 58, // F1..F12
        0x0D => 40,
        0x1B => 41,
        0x08 => 42,
        0x09 => 43,
        0x20 => 44,
        0xBD => 45,
        0xBB => 46,
        0xDB => 47,
        0xDD => 48,
        0xDC => 49,
        0xBA => 51,
        0xDE => 52,
        0xC0 => 53,
        0xBC => 54,
        0xBE => 55,
        0xBF => 56,
        0x14 => 57,
        0x2C => 70,
        0x91 => 71,
        0x13 => 72,
        0x2D => 73,
        0x24 => 74,
        0x21 => 75,
        0x2E => 76,
        0x23 => 77,
        0x22 => 78,
        0x27 => 79,
        0x25 => 80,
        0x28 => 81,
        0x26 => 82,
        0x90 => 83,
        0x6F => 84,
        0x6A => 85,
        0x6D => 86,
        0x6B => 87,
        0xA0 => -7,
        0xA1 => -3,
        0xA2 => -6,
        0xA3 => -2,
        0x5B => -5,
        0x5C => -1,
        0x11 => -8,
        0x10 => -7,
        0x12 => -6,
        _ => return None,
    })
}

// —— 绘制辅助 ——

#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
    DangerSoft,
    Chip,
    ChipOn,
}

impl Ui {
    fn font_title(&self) -> f32 {
        21.0
    }

    fn draw_text(&self, c: &Canvas, s: &str, r: Rect, size: f32, bold: bool, color: Color, align: Align) {
        c.text(s, r, size, bold, color, align, VAlign::Middle);
    }

    fn draw_card(&self, c: &Canvas, r: Rect) {
        c.fill_round_rect(r, 14.0, CARD);
        c.stroke_round_rect(r, 14.0, 1.0, CARD_BORDER);
    }

    /// 统一的卡片头：左侧标题，右侧一句说明/计数
    fn card_head(&self, c: &Canvas, card: Rect, title: &str, right: &str) {
        self.draw_text(c, title, Rect::new(card.x + 20.0, card.y + 10.0, 240.0, 28.0), 14.5, true, TEXT, Align::Left);
        if !right.is_empty() {
            self.draw_text(c, right, Rect::new(card.right() - 20.0 - 220.0, card.y + 10.0, 220.0, 28.0), 11.5, false, TEXT_SUB, Align::Right);
        }
    }

    fn btn(&mut self, c: &Canvas, r: Rect, label: &str, kind: BtnKind, act: Act) {
        let hover = r.contains(self.mouse.0, self.mouse.1);
        let (bg, border, fg) = match kind {
            BtnKind::Primary => (if hover { ACCENT_HOVER } else { ACCENT }, Color::TRANSPARENT, Color::WHITE),
            BtnKind::Secondary => (if hover { CONTROL_HOVER } else { CONTROL_BG }, CONTROL_BORDER, TEXT),
            BtnKind::Ghost => (if hover { CONTROL_HOVER } else { Color::TRANSPARENT }, Color::TRANSPARENT, TEXT_SUB),
            BtnKind::Danger => (if hover { Color::hex(0xE5484D) } else { DANGER }, Color::TRANSPARENT, Color::WHITE),
            BtnKind::DangerSoft => (if hover { Color::hex(0xFDF2F2) } else { CONTROL_BG }, Color::hex(0xF0C6C7), DANGER),
            BtnKind::Chip => (if hover { CONTROL_HOVER } else { CONTROL_BG }, CONTROL_BORDER, TEXT_SUB),
            BtnKind::ChipOn => (ACCENT_SOFT, ACCENT_SOFT_BORDER, ACCENT_TEXT),
        };
        c.fill_round_rect(r, 8.0, bg);
        if border != Color::TRANSPARENT {
            c.stroke_round_rect(r, 8.0, 1.0, border);
        }
        let bold = kind == BtnKind::Primary || kind == BtnKind::ChipOn;
        let mut fs = 13.0;
        while fs > 10.5 && c.measure(label, fs, bold).0 > r.w - 14.0 {
            fs -= 0.5;
        }
        self.draw_text(c, label, r, fs, bold, fg, Align::Center);
        self.hits.push(Hit { rect: r, act, cursor: 1 });
    }

    fn toggle(&mut self, c: &Canvas, r: Rect, on: bool, act: Act) {
        let track = if on { ACCENT } else { Color::hex(0xCDCED6) };
        c.fill_round_rect(r, r.h / 2.0, track);
        let knob = r.h - 6.0;
        let kx = if on { r.right() - 3.0 - knob } else { r.x + 3.0 };
        c.fill_circle(kx + knob / 2.0, r.y + r.h / 2.0, knob / 2.0, Color::WHITE);
        self.hits.push(Hit { rect: r.inset(-6.0, -6.0), act, cursor: 1 });
    }

    fn slider(&mut self, c: &Canvas, r: Rect, t: f32, sl: Slider, label: &str, value: &str) {
        self.draw_text(c, label, Rect::new(r.x, r.y - 20.0, 120.0, 18.0), 12.5, false, TEXT_SUB, Align::Left);
        self.draw_text(c, value, Rect::new(r.right() - 120.0, r.y - 20.0, 120.0, 18.0), 12.5, false, TEXT_SUB, Align::Right);
        let band = Rect::new(r.x, r.y + r.h / 2.0 - 2.0, r.w, 4.0);
        if sl == Slider::Hue {
            hue_track(c, band);
        } else {
            c.fill_round_rect(band, 2.0, Color::hex(0xE4E5EA));
            c.fill_round_rect(Rect::new(band.x, band.y, band.w * t.clamp(0.0, 1.0), band.h), 2.0, ACCENT);
        }
        let kx = r.x + r.w * t.clamp(0.0, 1.0);
        c.fill_circle(kx, r.y + r.h / 2.0, 7.0, Color::WHITE);
        c.fill_circle_ring(kx, r.y + r.h / 2.0, 6.5, ACCENT);
        self.hits.push(Hit { rect: r.inset(0.0, -8.0), act: Act::Slider(sl), cursor: 1 });
    }

    fn section_title(&self, c: &Canvas, s: &str, x: f32, y: f32) {
        self.draw_text(c, s, Rect::new(x, y, 400.0, 20.0), 13.5, true, TEXT, Align::Left);
    }
}

// ———————————— 画出整页 ————————————

impl Ui {
    pub fn paint(&mut self, c: &Canvas, w: f32, h: f32) {
        self.hits.clear();
        self.tooltip = None;
        c.fill_rect(Rect::new(0.0, 0.0, w, h), PAGE_BG);
        self.draw_sidebar(c, h);
        let content_x = self.sidebar_w;
        self.draw_header(c, w, content_x);
        let body = Rect::new(content_x + 24.0, 78.0, w - content_x - 48.0, h - 102.0);
        match self.page {
            Page::Keymap => self.paint_keymap(c, body),
            Page::Lighting => self.paint_lighting(c, body),
            Page::Macro => self.paint_macro(c, body),
            Page::Advanced => self.paint_advanced(c, body),
            Page::Workshop => self.paint_workshop(c, body),
            Page::Settings => self.paint_settings(c, body),
        }
        // 侧栏收起时的悬停名称提示（画在最上层，避免被页面卡片盖住）
        if let Some((tr, txt)) = self.tooltip.clone() {
            c.fill_round_rect(Rect::new(tr.x, tr.y + 2.0, tr.w, tr.h), 7.0, Color::argb(0x1E, 0x0F, 0x1A, 0x2B));
            c.fill_round_rect(tr, 7.0, Color::WHITE);
            c.stroke_round_rect(Rect::new(tr.x + 0.5, tr.y + 0.5, tr.w - 1.0, tr.h - 1.0), 7.0, 0.5, CARD_BORDER);
            self.draw_text(c, &txt, tr, 12.0, false, TEXT, Align::Center);
        }
        self.draw_toast(c, w, h);
    }

    fn page_index(&self) -> usize {
        Page::ALL.iter().position(|p| *p == self.page).unwrap_or(0)
    }

    /// 导航起点随折叠程度插值（收起后整体上提，和 NUT75 一致）
    fn nav_top(&self) -> f32 {
        let t = ((SIDEBAR_FULL - self.sidebar_w) / (SIDEBAR_FULL - SIDEBAR_MINI)).clamp(0.0, 1.0);
        NAV_TOP_FULL + (NAV_TOP_MINI - NAV_TOP_FULL) * t
    }

    /// 预览 / 首帧用：把动画状态直接对齐到目标值
    pub fn snap_anim(&mut self) {
        self.sidebar_w = if self.sidebar_collapsed { SIDEBAR_MINI } else { SIDEBAR_FULL };
        self.sel_y = self.page_y(self.page);
    }

    /// 预览用：设置鼠标位置（触发悬停态）
    pub fn set_mouse(&mut self, x: f32, y: f32) {
        self.mouse = (x, y);
    }

    /// 导航图标（矢量，收起后只剩这些）
    fn draw_nav_icon(&self, c: &Canvas, p: Page, cx: f32, cy: f32, col: Color) {
        match p {
            Page::Keymap => {
                // 2×2 键帽
                for (dx, dy) in [(-6.5f32, -6.5f32), (1.5, -6.5), (-6.5, 1.5), (1.5, 1.5)] {
                    c.stroke_round_rect(Rect::new(cx + dx, cy + dy, 5.0, 5.0), 1.4, 1.3, col);
                }
            }
            Page::Lighting => {
                // 太阳：圆环 + 8 道光芒
                c.fill_circle_ring(cx, cy, 3.4, col);
                for k in 0..8 {
                    let a = k as f32 * std::f32::consts::FRAC_PI_4;
                    c.line(cx + a.cos() * 6.2, cy + a.sin() * 6.2, cx + a.cos() * 8.6, cy + a.sin() * 8.6, 1.5, col);
                }
            }
            Page::Macro => {
                // 录制：圆环 + 中心点
                c.fill_circle_ring(cx, cy, 7.2, col);
                c.fill_circle(cx, cy, 3.0, col);
            }
            Page::Advanced => {
                // 闪电折线
                c.line(cx + 2.5, cy - 8.0, cx - 4.0, cy + 0.5, 1.5, col);
                c.line(cx - 4.0, cy + 0.5, cx + 2.0, cy + 0.5, 1.5, col);
                c.line(cx + 2.0, cy + 0.5, cx - 2.0, cy + 8.0, 1.5, col);
            }
            Page::Workshop => {
                // 工坊：扳手感的斜杠 + 圆
                c.fill_circle_ring(cx - 4.0, cy - 4.0, 3.6, col);
                c.line(cx - 1.0, cy - 1.0, cx + 6.5, cy + 6.5, 1.6, col);
            }
            Page::Settings => {
                // 三条滑杆
                for (dy, knob) in [(-5.0f32, -3.0f32), (0.0, 3.5), (5.0, -1.0)] {
                    c.line(cx - 8.0, cy + dy, cx + 8.0, cy + dy, 1.4, col);
                    c.fill_circle(cx + knob, cy + dy, 2.6, SIDEBAR_BG);
                    c.fill_circle_ring(cx + knob, cy + dy, 2.4, col);
                }
            }
        }
    }

    fn draw_sidebar(&mut self, c: &Canvas, h: f32) {
        let sw = self.sidebar_w;
        // t：0 = 展开，1 = 收起（按栏宽换算，折叠过程中图标与文字位置连续变化）
        let t = ((SIDEBAR_FULL - sw) / (SIDEBAR_FULL - SIDEBAR_MINI)).clamp(0.0, 1.0);
        c.fill_rect(Rect::new(0.0, 0.0, sw, h), SIDEBAR_BG);
        c.line(sw - 0.5, 0.0, sw - 0.5, h, 0.5, Color::hex(0xE0E1E6));

        // ---- 品牌行：标志块 + 名称 + 连接状态 ----
        let mark_x = 18.0 + ((sw - 30.0) / 2.0 - 18.0) * t;
        let mark = Rect::new(mark_x, 18.0, 30.0, 30.0);
        c.fill_round_rect(mark, 8.0, ACCENT);
        self.draw_text(c, "雨", mark, 15.0, true, Color::WHITE, Align::Center);
        if t < 0.98 {
            let a = ((1.0 - t) * 255.0) as u8;
            let clip = c.clip(Rect::new(0.0, 0.0, sw - 40.0, 62.0));
            self.draw_text(c, "Rainy 75 V2", Rect::new(56.0, 18.0, 130.0, 30.0), 14.5, true, TEXT.with_alpha(a), Align::Left);
            c.restore(clip);
        }

        // ---- 折叠按钮：展开贴右缘，收起后移到标志块下方 ----
        let tb_y = 20.0 + (62.0 - 20.0) * t;
        let tb_x = sw - 16.0 - 26.0 + (((sw - 26.0) / 2.0) - (sw - 16.0 - 26.0)) * t;
        let tb = Rect::new(tb_x, tb_y, 26.0, 26.0);
        let tb_hover = tb.contains(self.mouse.0, self.mouse.1);
        c.fill_round_rect(tb, 6.0, if tb_hover { CONTROL_HOVER } else { Color::WHITE });
        c.stroke_round_rect(Rect::new(tb.x + 0.5, tb.y + 0.5, tb.w - 1.0, tb.h - 1.0), 6.0, 0.5, CARD_BORDER);
        let ccx = tb.x + 13.0;
        let ccy = tb.y + 13.0;
        let dir = if self.sidebar_collapsed { -1.0 } else { 1.0 };
        c.line(ccx + 3.0 * dir, ccy - 4.5, ccx - 2.5 * dir, ccy, 1.6, TEXT_SUB);
        c.line(ccx - 2.5 * dir, ccy, ccx + 3.0 * dir, ccy + 4.5, 1.6, TEXT_SUB);
        self.hits.push(Hit { rect: tb, act: Act::ToggleSidebar, cursor: 1 });

        // ---- 设备卡：三行，一行一件事（连接 / 电量 / 配置），型号在栏头已有 ----
        if t < 0.9 {
            let a8 = ((1.0 - t / 0.9) * 255.0) as u8;
            let card = Rect::new(12.0, 66.0, 192.0, 80.0);
            c.fill_round_rect(card, 10.0, Color::WHITE.with_alpha(a8));
            c.stroke_round_rect(Rect::new(card.x + 0.5, card.y + 0.5, card.w - 1.0, card.h - 1.0), 10.0, 0.5, CARD_BORDER.with_alpha(a8));
            let dot = if self.status.connected { GOOD } else { Color::hex(0xB0B3BB) };
            c.fill_circle(card.x + 17.0, card.y + 19.0, 3.6, dot.with_alpha(a8));
            self.draw_text(c, self.status.conn_text(), Rect::new(card.x + 26.0, card.y + 10.0, 150.0, 18.0), 11.0, false, TEXT_SUB.with_alpha(a8), Align::Left);
            if self.status.connected {
                // 电量：条 + 百分比同一行
                let lv = self.status.battery.unwrap_or(0) as f32 / 100.0;
                let pct = self.status.battery.map(|b| format!("{b}%")).unwrap_or_else(|| "—".into());
                let bar = Rect::new(card.x + 14.0, card.y + 42.0, 112.0, 6.0);
                c.fill_round_rect(bar, 3.0, Color::hex(0xE7E8EC).with_alpha(a8));
                if lv > 0.0 {
                    let col = if lv < 0.2 { DANGER } else { GOOD };
                    c.fill_round_rect(Rect::new(bar.x, bar.y, (bar.w * lv).max(6.0), 6.0), 3.0, col.with_alpha(a8));
                }
                let pcol = if self.status.charge != 0 { TEXT } else { TEXT_SUB };
                self.draw_text(c, &pct, Rect::new(card.x + 132.0, card.y + 35.0, 46.0, 20.0), 12.0, true, pcol.with_alpha(a8), Align::Right);
                let cfg = format!("配置 {} · {}", self.status.config + 1, self.status.rate_text());
                let mode = if self.status.win_locked { "Win 已锁" } else if self.status.mac_mode { "macOS" } else { "Windows" };
                self.draw_text(c, &cfg, Rect::new(card.x + 14.0, card.y + 58.0, 116.0, 16.0), 10.0, false, TEXT_DIM.with_alpha(a8), Align::Left);
                self.draw_text(c, mode, Rect::new(card.x + 130.0, card.y + 58.0, 48.0, 16.0), 10.0, false, TEXT_DIM.with_alpha(a8), Align::Right);
            } else {
                self.btn(c, Rect::new(card.x + 14.0, card.y + 36.0, 88.0, 28.0), "重新连接", BtnKind::Secondary, Act::Reconnect);
            }
        }

        // ---- 导航：分组标题 + 条目，选中高亮是随页面滑动的浅色凹槽 ----
        let item_x = 12.0 + (8.0 - 12.0) * t;
        let item_w = 192.0 + (48.0 - 192.0) * t;
        let pill = Rect::new(item_x, self.sel_y, item_w, NAV_H);
        c.fill_round_rect(pill, 7.0, ACCENT_SOFT);
        let slots = self.nav_slots();
        for (_gi, (gtitle, pages)) in NAV_GROUPS.iter().enumerate() {
            let first_y = slots.iter().find(|(p, _, _)| pages.contains(p)).map(|(_, y, _)| *y).unwrap_or(0.0);
            // 分组标题
            if t < 0.9 {
                let a = ((1.0 - t / 0.9) * 255.0) as u8;
                let clip = c.clip(Rect::new(0.0, first_y - GROUP_H, sw, GROUP_H));
                self.draw_text(c, gtitle, Rect::new(26.0, first_y - GROUP_H + 6.0, 120.0, 16.0), 11.0, true, TEXT_DIM.with_alpha(a), Align::Left);
                c.restore(clip);
            }
            for (p, y, _) in slots.iter().filter(|(p, _, _)| pages.contains(p)).collect::<Vec<_>>() {
                let r = Rect::new(item_x, *y, item_w, NAV_H);
                let sel = self.page == *p;
                let hover = r.contains(self.mouse.0, self.mouse.1) && !sel;
                if hover {
                    c.fill_round_rect(r, 7.0, Color::argb(0xB0, 0xFF, 0xFF, 0xFF));
                }
                let icx = r.x + (r.w / 2.0) * t + 30.0 * (1.0 - t);
                let icol = if sel { ACCENT_TEXT } else if hover { TEXT } else { TEXT_SUB };
                self.draw_nav_icon(c, *p, icx, r.y + r.h / 2.0, icol);
                if t < 0.9 {
                    let a = ((1.0 - t / 0.9) * 255.0) as u8;
                    let clip = c.clip(Rect::new(0.0, r.y, sw, r.h));
                    let col = if sel { ACCENT_TEXT } else { TEXT };
                    self.draw_text(c, p.title(), Rect::new(54.0, r.y, 110.0, r.h), 13.5, sel, col.with_alpha(a), Align::Left);
                    // 右侧附加信息
                    let badge = match p {
                        Page::Macro => self.macros.len().to_string(),
                        Page::Workshop => match self.module {
                            Module::None => "空位".into(),
                            Module::Knob => "旋钮".into(),
                            Module::Screen => "屏幕".into(),
                            Module::Matrix => "矩阵".into(),
                        },
                        _ => String::new(),
                    };
                    if !badge.is_empty() {
                        self.draw_text(c, &badge, Rect::new(r.x + 8.0, r.y, r.w - 20.0, r.h), 10.5, false, TEXT_DIM.with_alpha(a), Align::Right);
                    }
                    c.restore(clip);
                }
                self.hits.push(Hit { rect: r, act: Act::Nav(*p), cursor: 1 });
                if self.sidebar_collapsed && t > 0.6 && hover {
                    let tw = c.measure(p.title(), 12.0, false).0;
                    self.tooltip = Some((Rect::new(sw + 8.0, r.y + 8.0, tw + 24.0, 26.0), p.title().to_string()));
                }
            }
        }

        // ---- 底部：只有收起态留一个连接圆点（展开态不重复显示状态）----
        if t >= 0.5 {
            let dot = if self.status.connected { GOOD } else { Color::hex(0xB0B3BB) };
            c.fill_circle(sw / 2.0, h - 34.0, 5.0, dot);
            self.hits.push(Hit { rect: Rect::new(sw / 2.0 - 12.0, h - 46.0, 24.0, 24.0), act: Act::Reconnect, cursor: 1 });
        }
    }

    /// 每个页面的导航 y（含分组标题占位），供绘制与高亮缓动共用
    fn nav_slots(&self) -> Vec<(Page, f32, bool)> {
        let t = ((SIDEBAR_FULL - self.sidebar_w) / (SIDEBAR_FULL - SIDEBAR_MINI)).clamp(0.0, 1.0);
        let mut y = self.nav_top();
        let mut out = Vec::new();
        for (_, pages) in NAV_GROUPS.iter() {
            // 收起后分组标题不显示，留白同步压缩，图标保持等距
            y += GROUP_H * (1.0 - t);
            for p in pages.iter() {
                out.push((*p, y, false));
                y += NAV_STEP;
            }
            y += 8.0 * (1.0 - t);
        }
        out
    }

    /// 某页在侧栏里的 y
    fn page_y(&self, p: Page) -> f32 {
        self.nav_slots().iter().find(|(q, _, _)| *q == p).map(|(_, y, _)| *y).unwrap_or(self.nav_top())
    }

    /// Wooting 式页面工具条：左边页名，右边该页唯一主操作，底下一根发丝分隔线
    fn draw_header(&mut self, c: &Canvas, w: f32, x0: f32) {
        let x = x0 + 28.0;
        self.draw_text(c, self.page.title(), Rect::new(x, 18.0, 460.0, 30.0), 18.0, true, TEXT, Align::Left);
        let (bh, y) = (30.0, 19.0);
        let right = w - 24.0;
        match self.page {
            Page::Lighting => {
                if self.light_cat == 0 {
                    self.btn(c, Rect::new(right - 108.0, y, 108.0, bh), "写入键盘", BtnKind::Primary, Act::ApplyLight);
                } else {
                    let on = self.streaming;
                    let label = if on { "停止推流" } else { "开始推流" };
                    let kind = if on { BtnKind::DangerSoft } else { BtnKind::Primary };
                    self.btn(c, Rect::new(right - 108.0, y, 108.0, bh), label, kind, Act::ToggleStream);
                }
            }
            _ => {}
        }
        c.line(x0, 62.0, w, 62.0, 0.5, Color::hex(0xE7E8EC));
    }

    /// 小节标题（Wooting 的 "Quick Settings" 那种灰底小结）
    fn section_label(&self, c: &Canvas, text: &str, x: f32, y: f32) {
        self.draw_text(c, text, Rect::new(x, y, 400.0, 22.0), 13.0, true, TEXT_SUB, Align::Left);
    }

    /// 键盘卡右侧的层列（Wooting 的 Main Layer / Fn Layer 1… 竖排胶囊）
    fn draw_layer_rail(&mut self, c: &Canvas, card: Rect) {
        let w = 92.0;
        let x = card.right() - 18.0 - w;
        let mut y = card.y + 44.0;
        for layer in 0..LAYERS {
            let r = Rect::new(x, y, w, 34.0);
            let sel = layer == self.layer;
            let hover = r.contains(self.mouse.0, self.mouse.1) && !sel;
            c.fill_round_rect(r, 8.0, if sel { ACCENT_SOFT } else if hover { CONTROL_HOVER } else { Color::WHITE });
            c.stroke_round_rect(r, 8.0, 0.5, if sel { ACCENT_SOFT_BORDER } else { Color::hex(0xE3E4E8) });
            if sel {
                c.fill_round_rect(Rect::new(r.x + 1.0, r.y + 8.0, 3.0, r.h - 16.0), 1.5, ACCENT);
            }
            let label = if layer == 0 { "主层".to_string() } else { format!("Fn 层 {}", layer) };
            self.draw_text(c, &label, Rect::new(r.x + 12.0, r.y, w - 18.0, r.h), 11.5, sel, if sel { ACCENT_TEXT } else { TEXT }, Align::Left);
            self.hits.push(Hit { rect: r, act: Act::Layer(layer), cursor: 1 });
            y += 38.0;
        }
    }

    /// 带禁用态的按钮：禁用时只有灰底，不登记点击
    fn btn_enabled(&mut self, c: &Canvas, r: Rect, label: &str, kind: BtnKind, enabled: bool, act: Act) {
        if enabled {
            self.btn(c, r, label, kind, act);
            return;
        }
        c.fill_round_rect(r, 8.0, Color::hex(0xF2F2F5));
        c.stroke_round_rect(r, 8.0, 0.5, Color::hex(0xE3E4E8));
        self.draw_text(c, label, r, 12.5, false, TEXT_DISABLED, Align::Center);
    }

    fn draw_toast(&mut self, c: &Canvas, w: f32, h: f32) {
        if let Some(t) = &self.toast {
            let text = t.text.clone();
            let (tw, _) = c.measure(&text, 12.5, false);
            let bw = (tw + 44.0).min(w - 320.0);
            let r = Rect::new((w - bw) / 2.0, h - 68.0, bw, 40.0);
            let bg = if t.bad { Color::hex(0xFFEFEF) } else { Color::hex(0x1C2024) };
            let fg = if t.bad { DANGER } else { Color::WHITE };
            c.fill_round_rect(r, 10.0, bg);
            self.draw_text(c, &text, r, 12.5, false, fg, Align::Center);
        }
    }
}

// ———————————— 键盘绘制 ————————————

impl Ui {
    /// 画出 75% 键盘；`colors` 为 Some 时按灯位着色（预览），否则按键位草稿着色（编辑）
    fn draw_board(&mut self, c: &Canvas, area: Rect, colors: Option<&[[u8; 3]; LIGHTS]>, click: BoardClick) {
        let pad = 10.0;
        let unit = ((area.w - pad * 2.0) / 16.5).min((area.h - pad * 2.0) / 6.25).max(10.0);
        let total_w = unit * 16.5;
        let ox = area.x + ((area.w - total_w) / 2.0).max(pad);
        let oy = area.y + pad;
        let gap = 4.0;
        for k in KEYS.iter() {
            let r = Rect::new(ox + k.x * unit, oy + k.y * unit, (k.w * unit - gap).max(6.0), (k.h * unit - gap).max(6.0));
            let hover = r.contains(self.mouse.0, self.mouse.1);
            let selected = self.sel_slot == Some(k.key_index);
            let cur = self.draft[self.layer][k.key_index];
            let modified = cur != k.default_code;
            let (fill, border, bw, fg) = if let Some(cols) = colors {
                let [rr, gg, bb] = cols[k.light_index];
                let lum = (rr as u32 * 30 + gg as u32 * 59 + bb as u32 * 11) / 100;
                (
                    Color::rgb(rr, gg, bb),
                    Color::rgb(rr, gg, bb).mix(Color::hex(0x000000), 0.28),
                    0.5,
                    if lum < 120 { Color::WHITE } else { Color::hex(0x1C2024) },
                )
            } else if selected {
                (Color::hex(0xE1F0FF), ACCENT, 1.0, ACCENT_TEXT)
            } else if hover {
                (Color::hex(0xF4FAFF), ACCENT_SOFT_BORDER, 0.5, TEXT)
            } else {
                (KEY_BG, KEY_BORDER, 0.5, if modified { ACCENT_TEXT } else { TEXT })
            };
            // 键帽底边阴影（灯效预览时不画，避免盖住灯色）
            if colors.is_none() && !selected {
                c.fill_round_rect(Rect::new(r.x, r.y + 2.0, r.w, r.h), 6.0, KEY_SHADOW);
            }
            c.fill_round_rect(Rect::new(r.x, r.y, r.w, (r.h - 2.0).max(6.0)), 6.0, fill);
            if bw > 0.0 {
                c.stroke_round_rect(Rect::new(r.x + bw / 2.0, r.y + bw / 2.0, r.w - bw, (r.h - 2.0 - bw).max(4.0)), 6.0, bw, border);
            }
            let label = if colors.is_some() {
                k.name.to_string()
            } else if modified {
                keys::label(cur)
            } else {
                k.name.to_string()
            };
            let bold = selected || (colors.is_none() && modified);
            let mut size = if unit < 34.0 { 8.5 } else if unit < 44.0 { 10.0 } else { 11.5 };
            while size > 5.0 && c.measure(&label, size, bold).0 > r.w - 5.0 {
                size -= 0.5;
            }
            let clip = c.clip(Rect::new(r.x, r.y, r.w, (r.h - 2.0).max(6.0)));
            c.text(&label, Rect::new(r.x + 1.0, r.y, r.w - 2.0, (r.h - 2.0).max(6.0)), size, bold, fg, Align::Center, VAlign::Middle);
            c.restore(clip);
            if colors.is_none() && modified {
                c.fill_circle(r.right() - 6.0, r.y + 6.0, 2.6, ACCENT);
            }
            match click {
                BoardClick::Slot => self.hits.push(Hit { rect: r, act: Act::SelectSlot(k.key_index), cursor: 1 }),
                BoardClick::Static => {
                    let on = self.static_sel[k.light_index];
                    if on {
                        c.stroke_round_rect(r, 5.0, 2.0, Color::WHITE);
                    }
                    self.hits.push(Hit { rect: r, act: Act::ToggleStatic(k.light_index), cursor: 1 });
                }
                BoardClick::AdvKey => self.hits.push(Hit { rect: r, act: Act::AdvKeyFromBoard(k.key_index), cursor: 1 }),
                BoardClick::Macro => self.hits.push(Hit { rect: r, act: Act::MacroBind(k.key_index), cursor: 1 }),
                BoardClick::None => {}
            }
        }
    }

}

// ———————————— 按键映射 ————————————

impl Ui {
    /// 全部可分配键码，附带所属显示分类
    fn candidate_items() -> Vec<(usize, i16, String)> {
        let mut rows = Vec::new();
        for (gi, g) in keys::GROUPS.iter().enumerate() {
            let cat = CAT_OF_GROUP.get(gi).copied().unwrap_or(0);
            for (i, label) in g.labels.iter().enumerate() {
                rows.push((cat, g.base + i as i16, label.to_string()));
            }
        }
        // 宏引用（151..=170）归到「鼠标·设备·宏」分类
        for i in 0..MACRO_COUNT {
            rows.push((5, 151 + i as i16, format!("宏 {}", i + 1)));
        }
        rows
    }

    /// 按搜索词或分类过滤后的候选键码
    /// 键码落在「可分配的键值」的哪个分类（找不到就返回 None）
    fn cat_for_code(code: i16) -> Option<usize> {
        Self::candidate_items()
            .into_iter()
            .find(|(_, c, _)| *c == code)
            .map(|(cat, _, _)| cat)
    }

    fn filtered_options(&self) -> Vec<(i16, String)> {
        let all = Self::candidate_items();
        let q = self.search.trim().to_lowercase();
        if !q.is_empty() {
            all.into_iter()
                .filter(|(_, _, l)| l.to_lowercase().contains(&q))
                .map(|(_, c, l)| (c, l))
                .collect()
        } else {
            all.into_iter()
                .filter(|(cat, _, _)| *cat == self.chooser_cat)
                .map(|(_, c, l)| (c, l))
                .collect()
        }
    }

    fn paint_keymap(&mut self, c: &Canvas, body: Rect) {
        // —— 上：整宽键盘卡（Wooting 的键盘区：键盘居中 + 右侧层列）——
        let kb = Rect::new(body.x, body.y, body.w, 372.0);
        self.draw_card(c, kb);
        self.draw_text(c, "75% · 81 键", Rect::new(kb.x + 20.0, kb.y + 12.0, 200.0, 24.0), 12.0, true, TEXT_SUB, Align::Left);

        // 右上：「恢复全部默认」（二次确认）
        let b_all = Rect::new(kb.right() - 20.0 - 104.0, kb.y + 8.0, 104.0, 28.0);
        if self.restore_all_confirm {
            c.fill_round_rect(b_all, 6.0, DANGER);
            self.draw_text(c, "再点确认恢复", b_all, 11.5, true, Color::WHITE, Align::Center);
        } else {
            let hover = b_all.contains(self.mouse.0, self.mouse.1);
            c.fill_round_rect(b_all, 6.0, if hover { CONTROL_HOVER } else { CONTROL_BG });
            c.stroke_round_rect(b_all, 6.0, 0.5, CONTROL_BORDER);
            self.draw_text(c, "恢复全部默认", b_all, 11.5, false, TEXT, Align::Center);
        }
        self.hits.push(Hit { rect: b_all, act: Act::RestoreAll, cursor: 1 });

        if self.dirty_keys {
            c.fill_circle(b_all.x - 14.0, kb.y + 22.0, 3.0, ACCENT);
            self.draw_text(c, "未写入", Rect::new(b_all.x - 60.0, kb.y + 12.0, 44.0, 22.0), 11.5, true, ACCENT_TEXT, Align::Right);
        }

        let rail_w = 110.0;
        let board_area = Rect::new(kb.x + 14.0, kb.y + 38.0, kb.w - 28.0 - rail_w, kb.h - 56.0);
        self.draw_board(c, board_area, None, BoardClick::Slot);
        self.draw_layer_rail(c, kb);

        // —— 下：Quick Settings（键值 + 选中的键）——
        let top = kb.bottom() + 34.0;
        self.section_label(c, "快速设置", body.x + 2.0, top - 24.0);
        self.draw_chooser(c, top, body);
    }
}

// ———————————— 灯效 ————————————

impl Ui {
    /// 把窗口登记成后台键盘监听
    pub fn attach_keys(&mut self, hwnd: windows::Win32::Foundation::HWND) {
        if let Err(e) = self.keys.attach(hwnd) {
            self.toast_bad(&e);
        }
    }

    /// WM_INPUT：把原始键事件转成 82 灯位状态
    pub fn on_raw_input(&mut self, lp: windows::Win32::Foundation::LPARAM) {
        let before = self.keys.events;
        self.keys.on_raw(lp);
        // 收到真实按键后就不再灌演示脉冲
        if self.keys.events != before && self.demo_step > 0.0 {
            self.demo_step = 0.0;
        }
    }

    /// 当前是否在「逐键底色」上色模式（层 1 且效果为逐键底色）
    fn base_mode(&self) -> bool { self.light_cat == 1 && self.sel_layer == 0 && self.engine.layers[0].effect == RtEffect::StaticBase }

    fn paint_lighting(&mut self, c: &Canvas, body: Rect) {
        // ================= 上：整宽深色键盘预览（Wooting 的键盘区） =================
        let pv_card = Rect::new(body.x, body.y, body.w, 366.0);
        self.light_card = Some(pv_card);
        self.draw_card(c, pv_card);
        let pv = Rect::new(pv_card.x + 14.0, pv_card.y + 12.0, pv_card.w - 28.0, pv_card.h - 24.0);
        c.fill_round_rect(pv, 12.0, Color::hex(0x1C2024));

        let (title, tag) = if self.base_mode() {
            ("逐键底色".to_string(), "上色中")
        } else if self.light_cat == 1 {
            let l = self.engine.layers[self.sel_layer];
            let tag = if !l.on { "层已关" } else if self.streaming { "推流中" } else { "待开始" };
            (format!("{}", l.effect.name()), tag)
        } else {
            let e = light::effect(self.light.mode).unwrap_or(&EFFECTS[0]);
            (e.name.to_string(), if self.light.enabled { "固件运行" } else { "已关闭" })
        };
        self.draw_text(c, &title, Rect::new(pv.x + 16.0, pv.y + 8.0, 420.0, 24.0), 14.5, true, Color::WHITE, Align::Left);
        let tag_r = Rect::new(pv.right() - 16.0 - 80.0, pv.y + 9.0, 80.0, 22.0);
        c.fill_round_rect(tag_r, 11.0, Color::hex(0x2E343B));
        self.draw_text(c, tag, tag_r, 10.5, false, Color::hex(0xC9CED6), Align::Center);

        let mut static_copy = self.static_colors;
        for (i, sel) in self.static_sel.iter().enumerate() {
            if !*sel {
                static_copy[i] = [70, 76, 86];
            }
        }
        let live_copy = self.live_colors;
        let fw_copy = firmware_preview(&self.light);
        let colors = if self.base_mode() {
            Some(&static_copy)
        } else if self.light_cat == 1 {
            Some(&live_copy)
        } else {
            Some(&fw_copy)
        };
        self.draw_board(
            c,
            Rect::new(pv.x + 10.0, pv.y + 34.0, pv.w - 20.0, pv.h - 42.0),
            colors,
            if self.base_mode() { BoardClick::Static } else { BoardClick::None },
        );

        // ================= 下：左效果库 / 右参数 =================
        let top = pv_card.bottom() + 16.0;
        let h = (body.bottom() - top).max(180.0);
        let left_w = 452.0;
        let left = Rect::new(body.x, top, left_w, h);
        let right = Rect::new(left.right() + 16.0, top, body.w - left_w - 16.0, h);
        self.draw_card(c, left);
        self.draw_card(c, right);

        // 分类切换（固件 / 软件）
        let cats = ["固件灯效", "软件效果"];
        let cw = (left.w - 36.0 - 8.0 - 88.0) / 2.0;
        for (i, name) in cats.iter().enumerate() {
            let r = Rect::new(left.x + 18.0 + i as f32 * (cw + 6.0), left.y + 12.0, cw, 28.0);
            let sel = self.light_cat == i;
            let hover = r.contains(self.mouse.0, self.mouse.1) && !sel;
            let (bg, fg, bd) = if sel {
                (ACCENT_SOFT, ACCENT_TEXT, ACCENT_SOFT_BORDER)
            } else if hover {
                (CONTROL_HOVER, TEXT, CONTROL_BORDER)
            } else {
                (CONTROL_BG, TEXT, CONTROL_BORDER)
            };
            c.fill_round_rect(r, 7.0, bg);
            c.stroke_round_rect(r, 7.0, 0.5, bd);
            self.draw_text(c, name, r, 11.5, sel, fg, Align::Center);
            self.hits.push(Hit { rect: r, act: Act::LightCat(i), cursor: 1 });
        }
        let sw_r = Rect::new(left.right() - 18.0 - 82.0, left.y + 12.0, 82.0, 28.0);
        let sw_sel = self.streaming;
        c.fill_round_rect(sw_r, 7.0, if sw_sel { ACCENT_SOFT } else { CONTROL_BG });
        c.stroke_round_rect(sw_r, 7.0, 0.5, if sw_sel { ACCENT_SOFT_BORDER } else { CONTROL_BORDER });
        self.draw_text(c, if sw_sel { "推流中" } else { "已停止" }, sw_r, 10.5, sw_sel, if sw_sel { ACCENT_TEXT } else { TEXT_SUB }, Align::Center);
        self.hits.push(Hit { rect: sw_r, act: Act::ToggleStream, cursor: 1 });

        let mut list_top = left.y + 50.0;
        if self.light_cat == 0 {
            let names = ["全部", "基础", "彩虹", "动感", "随机", "按键响应", "星语"];
            let gw = (left.w - 36.0 - 6.0 * 4.0) / 7.0;
            for (i, name) in names.iter().enumerate() {
                let r = Rect::new(left.x + 18.0 + i as f32 * (gw + 4.0), left.y + 48.0, gw, 24.0);
                let sel = self.light_group == i;
                let hover = r.contains(self.mouse.0, self.mouse.1) && !sel;
                let bg = if sel { ACCENT_SOFT } else if hover { CONTROL_HOVER } else { Color::hex(0xF7F7F9) };
                c.fill_round_rect(r, 6.0, bg);
                self.draw_text(c, name, r, 9.5, sel, if sel { ACCENT_TEXT } else { TEXT_SUB }, Align::Center);
                self.hits.push(Hit { rect: r, act: Act::LightGroup(i), cursor: 1 });
            }
            list_top = left.y + 80.0;
        }

        let list = Rect::new(left.x + 10.0, list_top, left.w - 20.0, (left.bottom() - list_top - 10.0).max(60.0));
        match self.light_cat {
            0 => {
                // Wooting 的 preset effects 网格：四列小卡，带代表色点
                let items: Vec<&light::Effect> = EFFECTS
                    .iter()
                    .filter(|e| self.light_group == 0 || light::EFFECT_GROUPS.get(self.light_group - 1) == Some(&e.group))
                    .collect();
                let cols = 3usize;
                let gap = 6.0;
                let cw2 = (list.w - (cols as f32 - 1.0) * gap) / cols as f32;
                let ch = 36.0;
                let rows = (items.len() + cols - 1) / cols;
                let total = rows as f32 * (ch + gap);
                let off = self.scroll_of(ScrollArea::Effects).min((total - list.h).max(0.0));
                let clip = c.clip(list);
                for (idx, e) in items.iter().enumerate() {
                    let r = Rect::new(
                        list.x + (idx % cols) as f32 * (cw2 + gap),
                        list.y - off + (idx / cols) as f32 * (ch + gap),
                        cw2,
                        ch,
                    );
                    if r.bottom() > list.y && r.y < list.bottom() {
                        let on = self.light.mode == e.id && self.light_cat == 0;
                        let hover = r.contains(self.mouse.0, self.mouse.1);
                        let bg = if on { ACCENT_SOFT } else if hover { CONTROL_HOVER } else { Color::WHITE };
                        c.fill_round_rect(r, 8.0, bg);
                        c.stroke_round_rect(r, 8.0, if on { 1.0 } else { 0.5 }, if on { ACCENT } else { Color::hex(0xE3E4E8) });
                        let (rr, gg, bb) = light::hsv_to_rgb(e.id.wrapping_mul(11), 190, 230);
                        c.fill_circle(r.x + 13.0, r.y + r.h / 2.0, 4.0, Color::rgb(rr, gg, bb));
                        let name = if e.name.chars().count() > 6 {
                            e.name.chars().take(6).collect::<String>()
                        } else {
                            e.name.to_string()
                        };
                        self.draw_text(c, &name, Rect::new(r.x + 24.0, r.y, r.w - 30.0, r.h), 11.0, on, if on { ACCENT_TEXT } else { TEXT }, Align::Left);
                        self.hits.push(Hit { rect: r, act: Act::EffectPick(e.id), cursor: 1 });
                    }
                }
                c.restore(clip);
                let total_h = total;
                if total_h > list.h + 0.5 {
                    let track = Rect::new(list.right() - 3.0, list.y + 2.0, 3.0, list.h - 4.0);
                    c.fill_round_rect(track, 1.5, Color::hex(0xE8E8EC));
                    let o = self.scroll_of(ScrollArea::Effects).min(total_h - list.h);
                    let vis = (list.h / total_h).clamp(0.12, 1.0);
                    let th = track.h * vis;
                    let ty = track.y + (track.h - th) * (o / (total_h - list.h)).clamp(0.0, 1.0);
                    c.fill_round_rect(Rect::new(track.x, ty, 3.0, th), 1.5, Color::hex(0xA8AAB4));
                }
                self.hits.push(Hit { rect: list, act: Act::Scroll(ScrollArea::Effects), cursor: 0 });
            }
            1 => {
                // 图层栈：三层竖排 + 预设主题（放不下时随卡滚动）
                let names = ["底色层", "前景层 1", "前景层 2"];
                let clip = c.clip(list);
                let mut y = list.y + 2.0 - self.scroll_of(ScrollArea::Effects);
                for i in 0..r75_light::LAYERS {
                    let l = self.engine.layers[i];
                    let r = Rect::new(list.x, y, list.w, 84.0);
                    let sel = self.sel_layer == i;
                    c.fill_round_rect(r, 10.0, if sel { Color::hex(0xF2F8FF) } else { Color::hex(0xFBFBFC) });
                    c.stroke_round_rect(r, 10.0, if sel { 1.2 } else { 0.5 }, if sel { ACCENT } else { CARD_BORDER });
                    self.draw_text(c, &format!("{} · {}", i + 1, names[i]), Rect::new(r.x + 14.0, r.y + 7.0, 150.0, 20.0), 12.0, true, if sel { ACCENT_TEXT } else { TEXT }, Align::Left);
                    let tg = Rect::new(r.right() - 58.0, r.y + 6.0, 44.0, 22.0);
                    self.toggle(c, tg, l.on, Act::LayerOn(i as u8));
                    self.draw_text(c, l.effect.name(), Rect::new(r.x + 14.0, r.y + 27.0, r.w - 28.0, 18.0), 11.0, false, TEXT, Align::Left);
                    let meta = format!("{} · 速度 {:.1} · 宽度 {:.2}", l.blend.name(), l.speed, l.width);
                    self.draw_text(c, &meta, Rect::new(r.x + 14.0, r.y + 45.0, r.w - 28.0, 16.0), 9.5, false, TEXT_DIM, Align::Left);
                    let bar = Rect::new(r.x + 14.0, r.y + 66.0, r.w - 28.0, 5.0);
                    c.fill_round_rect(bar, 2.5, Color::hex(0xEBEBF0));
                    let fill = bar.w * l.level.clamp(0.0, 1.0);
                    if fill > 0.5 {
                        c.fill_round_rect(Rect::new(bar.x, bar.y, fill, 5.0), 2.5, if l.on { ACCENT } else { Color::hex(0xC4C6CC) });
                    }
                    self.hits.push(Hit { rect: r, act: Act::LayerSel(i as u8), cursor: 1 });
                    y += 90.0;
                }
                c.restore(clip);
                self.hits.push(Hit { rect: list, act: Act::Scroll(ScrollArea::Effects), cursor: 0 });
            }
            _ => {
                let notes = [
                    "点键盘上的灯位选中 / 取消",
                    "点色块给已选中的灯位上色",
                    "未选中的灯位继续跟随固件灯效",
                    "写入时同时下发 48 / 49 号参数",
                ];
                let mut y = list.y + 4.0;
                for n in notes {
                    self.draw_text(c, n, Rect::new(list.x + 4.0, y, list.w - 8.0, 20.0), 11.0, false, TEXT_SUB, Align::Left);
                    y += 24.0;
                }
            }
        }

        // ================= 右卡：参数 =================
        let x = right.x + 20.0;
        let w = right.w - 40.0;
        let y0 = right.y + 34.0;
        if self.base_mode() {
            let mut px = x;
            for (i, col) in self.palette.iter().enumerate() {
                let r = Rect::new(px, y0, 34.0, 34.0);
                let cc = Color::rgb(col[0], col[1], col[2]);
                c.fill_round_rect(r, 8.0, cc);
                c.stroke_round_rect(r, 8.0, 1.0, Color::hex(0xD5D6DC));
                self.hits.push(Hit { rect: r, act: Act::PalettePick(i), cursor: 1 });
                px += 42.0;
            }
            let sel_count = self.static_sel.iter().filter(|s| **s).count();
            self.draw_text(c, &format!("已选 {sel_count} / {LIGHTS} 个灯位"), Rect::new(x, y0 + 52.0, 300.0, 20.0), 11.5, false, TEXT_SUB, Align::Left);
            self.btn(c, Rect::new(x, y0 + 84.0, 124.0, 32.0), "应用到键盘", BtnKind::Primary, Act::ApplyStatic);
            self.btn(c, Rect::new(x + 134.0, y0 + 84.0, 124.0, 32.0), "恢复动态灯效", BtnKind::Secondary, Act::ClearStatic);
            self.btn(c, Rect::new(x + 268.0, y0 + 84.0, 100.0, 32.0), "全选/反选", BtnKind::Chip, Act::SelectAllLights);

            // 预设主题（一键换整套灯效配置）
            let mut ty = y0 + 136.0;
            self.section_label(c, "预设主题", x, ty);
            ty += 28.0;
            let tw = (w - 16.0) / 3.0;
            for (i, th) in r75_light::THEMES.iter().enumerate() {
                let r = Rect::new(x + (i % 3) as f32 * (tw + 8.0), ty + (i / 3) as f32 * 36.0, tw, 30.0);
                let hover = r.contains(self.mouse.0, self.mouse.1);
                let cur = self.engine.layers[0].effect == th.layers[0].effect
                    && self.engine.layers[1].effect == th.layers[1].effect;
                c.fill_round_rect(r, 8.0, if cur { ACCENT_SOFT } else if hover { CONTROL_HOVER } else { Color::hex(0xF7F7F9) });
                c.stroke_round_rect(r, 8.0, 0.5, if cur { ACCENT_SOFT_BORDER } else { CONTROL_BORDER });
                self.draw_text(c, th.name, r, 11.0, cur, if cur { ACCENT_TEXT } else { TEXT }, Align::Center);
                self.hits.push(Hit { rect: r, act: Act::ThemePick(i), cursor: 1 });
            }
            let by = right.bottom() - 44.0;
            self.btn(c, Rect::new(x, by, 132.0, 30.0), "退出底色编辑", BtnKind::Secondary, Act::LayerBase);
        } else if self.light_cat == 1 {
            let l = self.engine.layers[self.sel_layer];
            let mut ly = y0;
            let cols = 7usize;
            let cw = (w - 6.0 * 5.0) / cols as f32;
            for (i, fx) in r75_light::EFFECT_ORDER.iter().enumerate() {
                let r = Rect::new(x + (i % cols) as f32 * (cw + 5.0), ly + (i / cols) as f32 * 29.0, cw, 25.0);
                let on = l.effect == *fx;
                self.btn(c, r, fx.name(), if on { BtnKind::ChipOn } else { BtnKind::Chip }, Act::LayerFx(i));
            }
            ly += ((r75_light::EFFECT_ORDER.len() + cols - 1) / cols) as f32 * 29.0 + 10.0;

            self.draw_text(c, "混合", Rect::new(x, ly + 1.0, 36.0, 24.0), 11.0, false, TEXT_SUB, Align::Left);
            for (i, b) in r75_light::BLENDS.iter().enumerate() {
                let r = Rect::new(x + 40.0 + i as f32 * 66.0, ly, 62.0, 25.0);
                let on = l.blend == *b;
                self.btn(c, r, b.name(), if on { BtnKind::ChipOn } else { BtnKind::Chip }, Act::LayerBlend(i));
            }
            let r = Rect::new(x + 40.0 + 4.0 * 66.0 + 8.0, ly, 56.0, 25.0);
            self.btn(c, r, if l.reverse { "反向" } else { "正向" }, if l.reverse { BtnKind::ChipOn } else { BtnKind::Chip }, Act::Direction(l.reverse));
            self.btn(c, Rect::new(r.right() + 10.0, ly, 104.0, 25.0), "复制到下一层", BtnKind::Chip, Act::LayerCopy);
            ly += 56.0;

            let sw = (w - 24.0) / 3.0;
            self.slider(c, Rect::new(x, ly, sw, 12.0), l.level.clamp(0.0, 1.0), Slider::LLevel, "层亮度", &format!("{:.0}%", l.level * 100.0));
            self.slider(c, Rect::new(x + sw + 12.0, ly, sw, 12.0), ((l.speed - 0.2) / 2.8).clamp(0.0, 1.0), Slider::RtSpeed, "速度", &format!("{:.1}", l.speed));
            self.slider(c, Rect::new(x + 2.0 * (sw + 12.0), ly, sw, 12.0), ((l.width - 0.04) / 0.30).clamp(0.0, 1.0), Slider::LWidth, "响应宽度", &format!("{:.2}", l.width));
            ly += 42.0;

            self.slider(c, Rect::new(x, ly, sw, 12.0), ((l.phase + 4.0) / 8.0).clamp(0.0, 1.0), Slider::LPhase, "相位", &format!("{:+.1}s", l.phase));
            self.slider(c, Rect::new(x + sw + 12.0, ly, sw, 12.0), (l.pan + 0.5).clamp(0.0, 1.0), Slider::LPan, "平移", &format!("{:+.2}", l.pan));
            let bx = x + 2.0 * (sw + 12.0);
            if l.effect.needs_audio() {
                let names = ["全频", "低频", "中频", "高频"];
                for (i, n) in names.iter().enumerate() {
                    let rr = Rect::new(bx + i as f32 * 46.0, ly - 8.0, 42.0, 24.0);
                    let on = l.band as usize == i;
                    self.btn(c, rr, n, if on { BtnKind::ChipOn } else { BtnKind::Chip }, Act::BandPick(i));
                }
            }
            ly += 44.0;

            self.draw_text(c, "配色", Rect::new(x, ly + 2.0, 36.0, 24.0), 11.0, false, TEXT_SUB, Align::Left);
            for (i, p) in r75_light::PALETTES.iter().enumerate() {
                let rr = Rect::new(x + 40.0 + i as f32 * 36.0, ly + 1.0, 30.0, 26.0);
                let (cr, cg, cb) = light::hsv_to_rgb((p.hue * 255.0) as u8, (p.sat * 255.0) as u8, 240);
                c.fill_round_rect(rr, 7.0, Color::rgb(cr, cg, cb));
                let sel = (l.hue - p.hue).abs() < 0.01;
                c.stroke_round_rect(rr, 7.0, if sel { 2.0 } else { 0.8 }, if sel { ACCENT } else { Color::hex(0xD5D6DC) });
                self.hits.push(Hit { rect: rr, act: Act::PalettePick(i), cursor: 1 });
            }
            let (a_txt, a_col) = if self.audio.attached { ("声音 ✓".to_string(), GOOD) } else { ("声音未接".to_string(), TEXT_DIM) };
            let ar = Rect::new(x + 40.0 + 8.0 * 36.0 + 6.0, ly + 1.0, 74.0, 26.0);
            self.draw_text(c, &a_txt, ar, 10.0, false, a_col, Align::Left);
            self.hits.push(Hit { rect: ar, act: Act::AudioAttach, cursor: 1 });

            let by = right.bottom() - 44.0;
            self.toggle(c, Rect::new(x, by + 4.0, 44.0, 22.0), self.streaming, Act::ToggleStream);
            self.draw_text(c, if self.streaming { "软件效果运行中" } else { "软件效果已停止" }, Rect::new(x + 54.0, by + 4.0, 200.0, 22.0), 11.5, false, TEXT_SUB, Align::Left);
            self.btn(c, Rect::new(x + 232.0, by, 124.0, 30.0), "编辑逐键底色", BtnKind::Secondary, Act::LayerBase);
        } else {
            let col_w = (w - 24.0) / 2.0;
            let rx = x + col_w + 24.0;
            self.slider(c, Rect::new(x, y0 + 20.0, col_w, 12.0), self.light.v as f32 / 240.0, Slider::Val, "亮度", &format!("{}", self.light.v));
            self.slider(c, Rect::new(rx, y0 + 20.0, col_w, 12.0), self.light.speed as f32 / 255.0, Slider::Speed, "速度", &format!("{}", self.light.speed));
            self.slider(c, Rect::new(x, y0 + 62.0, col_w, 12.0), self.light.h as f32 / 255.0, Slider::Hue, "色相 H", &format!("{}", self.light.h));
            self.slider(c, Rect::new(rx, y0 + 62.0, col_w, 12.0), self.light.s as f32 / 255.0, Slider::Sat, "饱和度 S", &format!("{}", self.light.s));

            let my = y0 + 108.0;
            self.draw_text(c, "配色模式", Rect::new(x, my, 80.0, 28.0), 11.5, false, TEXT_SUB, Align::Left);
            let modes = ["单色", "渐变", "彩虹", "纵向"];
            for (i, name) in modes.iter().enumerate() {
                let r = Rect::new(x + 84.0 + i as f32 * 76.0, my, 72.0, 28.0);
                self.btn(c, r, name, if self.light.color_mode as usize == i { BtnKind::ChipOn } else { BtnKind::Chip }, Act::ColorMode(i as u8));
            }
            self.draw_text(c, "方向", Rect::new(x, my + 38.0, 80.0, 28.0), 11.5, false, TEXT_SUB, Align::Left);
            for (i, name) in ["左右", "上下"].iter().enumerate() {
                let r = Rect::new(x + 84.0 + i as f32 * 76.0, my + 38.0, 72.0, 28.0);
                self.btn(c, r, name, if self.light.direction as usize == i { BtnKind::ChipOn } else { BtnKind::Chip }, Act::Direction(i == 1));
            }

            let by = right.bottom() - 44.0;
            self.toggle(c, Rect::new(x, by + 4.0, 44.0, 22.0), self.light.enabled, Act::ToggleLight);
            self.draw_text(c, if self.light.enabled { "灯效已开启" } else { "灯效已关闭" }, Rect::new(x + 54.0, by + 4.0, 140.0, 22.0), 11.5, false, TEXT_SUB, Align::Left);
            self.btn(c, Rect::new(x + 210.0, by, 112.0, 30.0), "恢复默认参数", BtnKind::Secondary, Act::ResetLightParams);
        }
    }
}

// ———————————— 宏 ————————————

impl Ui {
    fn paint_macro(&mut self, c: &Canvas, body: Rect) {
        // —— 上：键盘热区（点键 = 把当前宏绑到这个键）——
        let kb = Rect::new(body.x, body.y, body.w, 348.0);
        self.draw_card(c, kb);
        self.draw_text(c, "点键盘上的键，把当前宏绑上去", Rect::new(kb.x + 20.0, kb.y + 10.0, 420.0, 26.0), 11.5, false, TEXT_SUB, Align::Left);
        let info = format!("宏 {} · {} 动作", self.macro_sel + 1, self.macros[self.macro_sel].actions.len());
        let pill = Rect::new(kb.right() - 20.0 - 118.0, kb.y + 9.0, 118.0, 26.0);
        c.fill_round_rect(pill, 13.0, Color::hex(0xF2F2F5));
        self.draw_text(c, &info, pill, 11.5, false, TEXT_SUB, Align::Center);
        let area = Rect::new(kb.x + 16.0, kb.y + 34.0, kb.w - 32.0, kb.h - 46.0);
        // 已经绑了这个宏的键点亮，方便看出宏挂在哪
        let prev_sel = self.sel_slot;
        if let Some(b) = self.bindings.iter().find(|b| !b.is_empty() && b.macro_index as usize == self.macro_sel) {
            self.sel_slot = Some(b.key as usize);
        }
        self.draw_board(c, area, None, BoardClick::Macro);
        self.sel_slot = prev_sel;

        let top = kb.bottom() + 12.0;
        let left_w = 300.0;
        let left = Rect::new(body.x, top, left_w, body.bottom() - top);
        self.draw_card(c, left);
        self.draw_text(c, "宏库（20 个）", Rect::new(left.x + 20.0, left.y + 10.0, 260.0, 28.0), 14.5, true, TEXT, Align::Left);
        let list = Rect::new(left.x + 8.0, left.y + 46.0, left.w - 16.0, left.h - 60.0);
        let row_h = 44.0;
        let total = MACRO_COUNT as f32 * row_h;
        let off = self.scroll_of(ScrollArea::Macros).min((total - list.h).max(0.0));
        let clip = c.clip(list);
        let mut y = list.y - off;
        for i in 0..MACRO_COUNT {
            let r = Rect::new(list.x + 4.0, y + 2.0, list.w - 8.0, row_h - 4.0);
            let on = self.macro_sel == i;
            let hover = r.contains(self.mouse.0, self.mouse.1);
            if on {
                c.fill_round_rect(r, 8.0, ACCENT_SOFT);
                c.stroke_round_rect(r, 8.0, 1.0, ACCENT_SOFT_BORDER);
            } else if hover {
                c.fill_round_rect(r, 8.0, CONTROL_HOVER);
            }
            let m = &self.macros[i];
            self.draw_text(c, &format!("宏 {}", i + 1), Rect::new(r.x + 12.0, r.y + 6.0, 120.0, 18.0), 13.0, on, if on { ACCENT_TEXT } else { TEXT }, Align::Left);
            let status = format!("{} 动作 · {}", m.actions.len(), if m.enabled { "已启用" } else { "未保存" });
            self.draw_text(c, &status, Rect::new(r.x + 12.0, r.y + 25.0, 200.0, 16.0), 10.5, false, TEXT_SUB, Align::Left);
            self.hits.push(Hit { rect: r, act: Act::MacroPick(i), cursor: 1 });
            y += row_h;
        }
        c.restore(clip);
        self.hits.push(Hit { rect: list, act: Act::Scroll(ScrollArea::Macros), cursor: 0 });
        if total > list.h + 0.5 {
            let track = Rect::new(list.right() - 3.0, list.y + 2.0, 3.0, list.h - 4.0);
            c.fill_round_rect(track, 1.5, Color::hex(0xE8E8EC));
            let off2 = self.scroll_of(ScrollArea::Macros).min(total - list.h);
            let vis = (list.h / total).clamp(0.12, 1.0);
            let th = track.h * vis;
            let ty = track.y + (track.h - th) * (off2 / (total - list.h)).clamp(0.0, 1.0);
            c.fill_round_rect(Rect::new(track.x, ty, 3.0, th), 1.5, Color::hex(0xA8AAB4));
        }

        // 右侧动作编辑
        let right = Rect::new(left.right() + 16.0, top, body.w - left_w - 16.0, body.bottom() - top);
        self.draw_card(c, right);
        self.draw_text(c, &format!("宏 {} 的动作", self.macro_sel + 1), Rect::new(right.x + 18.0, right.y + 14.0, 300.0, 26.0), 16.0, true, TEXT, Align::Left);
        if self.recording {
            self.draw_text(c, "录制中：直接在键盘上敲，Esc 结束", Rect::new(right.x + 18.0, right.y + 40.0, 520.0, 18.0), 11.0, true, ACCENT_TEXT, Align::Left);
        }

        let btn_y = right.y + 66.0;
        self.btn(c, Rect::new(right.x + 18.0, btn_y, 108.0, 32.0), if self.recording { "停止录制" } else { "开始录制" }, if self.recording { BtnKind::DangerSoft } else { BtnKind::Primary }, if self.recording { Act::MacroStop } else { Act::MacroRecord });
        self.btn(c, Rect::new(right.x + 138.0, btn_y, 108.0, 32.0), "保存到键盘", BtnKind::Secondary, Act::MacroSave);
        self.btn(c, Rect::new(right.x + 258.0, btn_y, 92.0, 32.0), "清空", BtnKind::Ghost, Act::MacroClear);
        let bind = self.bindings.iter().enumerate().find(|(_, b)| !b.is_empty() && b.macro_index as usize == self.macro_sel);
        let bind_text = match bind {
            Some((_, b)) => format!(
                "绑定：{} · 第 {} 层 · {}",
                keys::slot_name(b.key as usize),
                b.layer + 1,
                macros::stop_label(b.stop_type)
            ),
            None => "绑定：未绑定（可在按键映射里把键码设为「宏 N」）".to_string(),
        };
        self.draw_text(c, &bind_text, Rect::new(right.right() - 420.0, btn_y, 402.0, 32.0), 11.5, false, TEXT_SUB, Align::Right);

        let list = Rect::new(right.x + 8.0, btn_y + 46.0, right.w - 16.0, right.h - 60.0 - 46.0 - 56.0);
        c.fill_round_rect(list, 10.0, Color::hex(0xF7F7F9));
        let row_h = 38.0;
        let actions = self.macros[self.macro_sel].actions.clone();
        if actions.is_empty() {
            self.draw_text(c, "还没有动作。开始录制或用键盘敲几下。", list.inset(16.0, 16.0), 12.5, false, TEXT_SUB, Align::Left);
        }
        let total = actions.len() as f32 * row_h + 8.0;
        let off = self.scroll_of(ScrollArea::Actions).min((total - list.h).max(0.0));
        let clip = c.clip(list);
        let mut y = list.y + 6.0 - off;
        for (i, a) in actions.iter().enumerate() {
            let r = Rect::new(list.x + 8.0, y, list.w - 16.0, row_h - 4.0);
            if r.bottom() > list.y && r.y < list.bottom() {
                let dir = if a.down { "按下" } else { "抬起" };
                let accent = if a.down { TEXT } else { TEXT_SUB };
                self.draw_text(c, &format!("{:02}", i + 1), Rect::new(r.x + 6.0, r.y, 30.0, r.h), 11.0, false, TEXT_DIM, Align::Left);
                self.draw_text(c, &format!("{dir} {}", keys::label(a.keycode)), Rect::new(r.x + 38.0, r.y, 160.0, r.h), 12.5, false, accent, Align::Left);
                self.draw_text(c, &format!("{} ms", a.delay_ms), Rect::new(r.x + 220.0, r.y, 80.0, r.h), 11.5, false, TEXT_SUB, Align::Left);
                self.btn(c, Rect::new(r.right() - 148.0, r.y + 5.0, 36.0, 24.0), "-10", BtnKind::Ghost, Act::MacroDelay(i, -1));
                self.btn(c, Rect::new(r.right() - 108.0, r.y + 5.0, 40.0, 24.0), "+10", BtnKind::Ghost, Act::MacroDelay(i, 1));
                self.btn(c, Rect::new(r.right() - 60.0, r.y + 5.0, 52.0, 24.0), "删除", BtnKind::Ghost, Act::MacroDrop(i));
            }
            y += row_h;
        }
        c.restore(clip);
        self.hits.push(Hit { rect: list, act: Act::Scroll(ScrollArea::Actions), cursor: 0 });

    }
}

// ———————————— 高级键 ————————————

impl Ui {
    fn paint_advanced(&mut self, c: &Canvas, body: Rect) {
        // —— 上：键盘热区（Wootility 的做法：直接在键盘上点键）——
        let kb = Rect::new(body.x, body.y, body.w, 348.0);
        self.draw_card(c, kb);
        self.draw_text(c, "点键盘上的键，给这个键加高级键", Rect::new(kb.x + 20.0, kb.y + 10.0, 420.0, 26.0), 11.5, false, TEXT_SUB, Align::Left);
        let used = self.adv.iter().filter(|r| r.mode != 0).count();
        let pill = Rect::new(kb.right() - 20.0 - 88.0, kb.y + 9.0, 88.0, 26.0);
        c.fill_round_rect(pill, 13.0, Color::hex(0xF2F2F5));
        self.draw_text(c, &format!("{}/{} 已用", used, ADVANCED_SLOTS), pill, 11.5, false, TEXT_SUB, Align::Center);
        let area = Rect::new(kb.x + 16.0, kb.y + 34.0, kb.w - 32.0, kb.h - 46.0);
        // 当前槽的主键在键盘上点亮
        let prev_sel = self.sel_slot;
        self.sel_slot = Some(self.adv[self.adv_sel].key1 as usize);
        self.draw_board(c, area, None, BoardClick::AdvKey);
        self.sel_slot = prev_sel;

        // —— 下左：当前槽的设置 ——
        let top = kb.bottom() + 12.0;
        let left_w = 372.0;
        let left = Rect::new(body.x, top, left_w, body.bottom() - top);
        self.draw_card(c, left);
        let rec = self.adv[self.adv_sel];
        self.draw_text(c, &format!("槽 {}", self.adv_sel + 1), Rect::new(left.x + 20.0, left.y + 11.0, 120.0, 26.0), 15.0, true, TEXT, Align::Left);
        self.draw_text(
            c,
            if rec.mode == 0 { "未启用" } else { advanced::mode_label(rec.mode) },
            Rect::new(left.x + 90.0, left.y + 13.0, left.w - 130.0, 22.0),
            12.0,
            false,
            if rec.mode == 0 { TEXT_DIM } else { ACCENT_TEXT },
            Align::Left,
        );
        let clr = Rect::new(left.right() - 20.0 - 68.0, left.y + 10.0, 68.0, 26.0);
        let hov = clr.contains(self.mouse.0, self.mouse.1);
        c.fill_round_rect(clr, 6.0, if hov { CONTROL_HOVER } else { CONTROL_BG });
        c.stroke_round_rect(clr, 6.0, 0.5, CONTROL_BORDER);
        self.draw_text(c, "清空", clr, 11.5, false, TEXT, Align::Center);
        self.hits.push(Hit { rect: clr, act: Act::AdvClear, cursor: 1 });

        // 模式：一排胶囊
        let my = left.y + 48.0;
        let modes: [(u8, &str); 5] = [
            (0, "关闭"),
            (advanced::MODE_MT, "MT 长短按"),
            (advanced::MODE_TGL, "TGL 切换"),
            (advanced::MODE_SOCD, "SOCD 双键"),
            (advanced::MODE_OVERRIDE, "按键覆盖"),
        ];
        let mut mx = left.x + 20.0;
        let mw = (left.w - 40.0 - 4.0 * 6.0) / 5.0;
        for (m, label) in modes {
            self.btn(c, Rect::new(mx, my, mw, 32.0), label, if rec.mode == m { BtnKind::ChipOn } else { BtnKind::Chip }, Act::AdvMode(m));
            mx += mw + 6.0;
        }

        // 键位
        let field_y = my + 46.0;
        let waiting1 = matches!(self.pick, Some(PickTarget::AdvKey1));
        let waiting2 = matches!(self.pick, Some(PickTarget::AdvKey2));
        let waitingo = matches!(self.pick, Some(PickTarget::AdvOut));
        let k1_title = if waiting1 { "键 1（点键盘选）" } else { "键 1" };
        self.field(c, Rect::new(left.x + 20.0, field_y, 160.0, 60.0), k1_title, &keys::slot_name(rec.key1 as usize), Act::AdvField(0));
        if rec.mode == advanced::MODE_SOCD {
            let t = if waiting2 { "键 2（点键盘选）" } else { "键 2" };
            self.field(c, Rect::new(left.x + 190.0, field_y, 160.0, 60.0), t, &keys::slot_name(rec.key2 as usize), Act::AdvField(1));
        } else {
            let t = if waitingo { "输出键（点键盘选）" } else { "输出键" };
            self.field(c, Rect::new(left.x + 190.0, field_y, 160.0, 60.0), t, &keys::label(rec.out_key), Act::AdvField(2));
        }

        let dy = field_y + 74.0;
        match rec.mode {
            advanced::MODE_SOCD => {
                self.draw_text(c, "两键同时按下时的裁决", Rect::new(left.x + 20.0, dy, 300.0, 18.0), 11.0, false, TEXT_SUB, Align::Left);
                let short = ["最后优先", "键 1 优先", "键 2 优先", "两键抵消", "同时输出"];
                let items: Vec<(String, Act)> = short
                    .iter()
                    .enumerate()
                    .map(|(i, n)| (n.to_string(), Act::AdvSocdTo(i as u8)))
                    .collect();
                self.segments(c, Rect::new(left.x + 20.0, dy + 22.0, left.w - 40.0, 30.0), &items, rec.socd as usize);
            }
            advanced::MODE_MT | advanced::MODE_TGL => {
                self.slider(c, Rect::new(left.x + 20.0, dy + 16.0, left.w - 40.0, 12.0), rec.hold_10ms as f32 / 255.0, Slider::Hold, "长按阈值", &format!("{}0 ms", rec.hold_10ms));
            }
            advanced::MODE_OVERRIDE => {
                self.draw_text(c, &format!("输入修饰：{}", advanced::mods_label(rec.in_mods)), Rect::new(left.x + 20.0, dy, 300.0, 18.0), 11.5, false, TEXT_SUB, Align::Left);
            }
            _ => {}
        }

        // —— 下右：当前绑定列表（Wootility 的 Current bindings）——
        let right = Rect::new(left.right() + 16.0, top, body.w - left_w - 16.0, body.bottom() - top);
        self.draw_card(c, right);
        self.draw_text(c, "当前绑定", Rect::new(right.x + 20.0, right.y + 11.0, 200.0, 26.0), 15.0, true, TEXT, Align::Left);
        let used_n = self.adv.iter().filter(|r| r.mode != 0).count();
        let cp = Rect::new(right.x + 108.0, right.y + 14.0, 76.0, 22.0);
        c.fill_round_rect(cp, 11.0, Color::hex(0xF2F2F5));
        self.draw_text(c, &format!("{:02}/{}", used_n, ADVANCED_SLOTS), cp, 11.0, true, TEXT_SUB, Align::Center);

        let list = Rect::new(right.x + 12.0, right.y + 44.0, right.w - 24.0, right.h - 56.0);
        let row_h = 50.0;
        let items: Vec<usize> = (0..ADVANCED_SLOTS).filter(|i| self.adv[*i].mode != 0).collect();
        if items.is_empty() {
            self.draw_text(c, "还没有高级键。上面点一个键，选个模式就行。", Rect::new(list.x + 8.0, list.y + 10.0, list.w - 16.0, 24.0), 12.0, false, TEXT_DIM, Align::Left);
        }
        let total = items.len() as f32 * row_h;
        let off = self.scroll_of(ScrollArea::AdvSlots).min((total - list.h).max(0.0));
        let clip = c.clip(list);
        let mut y = list.y - off;
        for idx in items {
            let r = Rect::new(list.x + 4.0, y + 3.0, list.w - 8.0, row_h - 6.0);
            if r.bottom() > list.y && r.y < list.bottom() {
                let on = self.adv_sel == idx;
                let rec = self.adv[idx];
                c.fill_round_rect(r, 9.0, if on { ACCENT_SOFT } else { Color::hex(0xF7F7F9) });
                c.stroke_round_rect(r, 9.0, if on { 1.0 } else { 0.5 }, if on { ACCENT_SOFT_BORDER } else { CARD_BORDER });
                // 主键胶囊
                let kc = Rect::new(r.x + 10.0, r.y + 11.0, 92.0, 24.0);
                c.fill_round_rect(kc, 6.0, Color::hex(0xEDEDF1));
                self.draw_text(c, keys::slot_name(rec.key1 as usize), kc, 11.5, true, TEXT, Align::Center);
                // 模式胶囊
                let mc = Rect::new(kc.right() + 8.0, r.y + 11.0, 74.0, 24.0);
                c.fill_round_rect(mc, 6.0, if on { Color::hex(0xD9ECFF) } else { Color::hex(0xEDEDF1) });
                self.draw_text(c, advanced::mode_short(rec.mode), mc, 11.0, true, if on { ACCENT_TEXT } else { TEXT }, Align::Center);
                // 输出/键2
                let oc = Rect::new(mc.right() + 8.0, r.y + 11.0, 96.0, 24.0);
                let out_label = if rec.mode == advanced::MODE_SOCD { keys::slot_name(rec.key2 as usize).to_string() } else { keys::label(rec.out_key) };
                c.fill_round_rect(oc, 6.0, Color::hex(0xEDEDF1));
                self.draw_text(c, &out_label, oc, 11.5, true, TEXT, Align::Center);
                // 规则
                if rec.mode == advanced::MODE_SOCD {
                    self.draw_text(c, advanced::socd_label(rec.socd), Rect::new(oc.right() + 10.0, r.y + 13.0, r.w - 190.0, 20.0), 11.0, false, TEXT_SUB, Align::Left);
                }
                // 删除
                let del = Rect::new(r.right() - 38.0, r.y + 11.0, 28.0, 24.0);
                let dh = del.contains(self.mouse.0, self.mouse.1);
                c.fill_round_rect(del, 6.0, if dh { DANGER_SOFT } else { CONTROL_BG });
                c.stroke_round_rect(del, 6.0, 0.5, CONTROL_BORDER);
                self.draw_text(c, "✕", del, 12.0, false, if dh { DANGER } else { TEXT_SUB }, Align::Center);
                self.hits.push(Hit { rect: del, act: Act::AdvDrop(idx), cursor: 1 });
                self.hits.push(Hit { rect: Rect::new(r.x, r.y, r.w - 44.0, r.h), act: Act::AdvPick(idx), cursor: 1 });
            }
            y += row_h;
        }
        c.restore(clip);
        self.hits.push(Hit { rect: list, act: Act::Scroll(ScrollArea::AdvSlots), cursor: 0 });
        if total > list.h + 0.5 {
            let track = Rect::new(list.right() - 3.0, list.y + 2.0, 3.0, list.h - 4.0);
            c.fill_round_rect(track, 1.5, Color::hex(0xE8E8EC));
            let vis = (list.h / total).clamp(0.12, 1.0);
            let th = track.h * vis;
            let ty = track.y + (track.h - th) * (off / (total - list.h)).clamp(0.0, 1.0);
            c.fill_round_rect(Rect::new(track.x, ty, 3.0, th), 1.5, Color::hex(0xA8AAB4));
        }
    }

    fn field(&mut self, c: &Canvas, r: Rect, title: &str, value: &str, act: Act) {
        let hover = r.contains(self.mouse.0, self.mouse.1);
        c.fill_round_rect(r, 10.0, if hover { CONTROL_HOVER } else { Color::hex(0xF7F7F9) });
        c.stroke_round_rect(r, 10.0, 1.0, CONTROL_BORDER);
        self.draw_text(c, title, Rect::new(r.x + 12.0, r.y + 8.0, r.w - 24.0, 16.0), 10.5, false, TEXT_SUB, Align::Left);
        self.draw_text(c, value, Rect::new(r.x + 12.0, r.y + 24.0, r.w - 24.0, 26.0), 13.5, true, TEXT, Align::Left);
        self.hits.push(Hit { rect: r, act, cursor: 1 });
    }
}


// ———————————— 设置 ————————————

impl Ui {
    /// 整宽的「可分配的键值」面板：搜索 + 分类 + 5 列网格。按键映射页与工坊旋钮页共用。
    fn draw_chooser(&mut self, c: &Canvas, top: f32, body: Rect) {
        // —— 下：整宽的「可分配的键值」面板 ——
        let side_w = 292.0;
        let panel = Rect::new(body.x, top, body.w - side_w - 14.0, (body.bottom() - top).max(120.0));
        self.draw_card(c, panel);
        // 第一行：标题 + 目标按键 + 搜索框
        self.draw_text(c, "可分配的键值", Rect::new(panel.x + 20.0, panel.y + 10.0, 130.0, 28.0), 14.5, true, TEXT, Align::Left);
        let target = match self.sel_slot {
            Some(slot) => format!("第 {} 层", self.layer + 1),
            None => "先在上方点选一个按键".to_string(),
        };
        self.draw_text(c, &target, Rect::new(panel.x + 136.0, panel.y + 10.0, (panel.w - 136.0 - 260.0).max(80.0), 30.0), 12.0, false, TEXT_SUB, Align::Left);

        // 搜索框（点一下聚焦，输入键名跨分类过滤）
        let sbox = Rect::new(panel.right() - 20.0 - 232.0, panel.y + 10.0, 232.0, 30.0);
        let sfocus = self.search_focus;
        c.fill_round_rect(sbox, 7.0, if sfocus { Color::WHITE } else { CONTROL_BG });
        c.stroke_round_rect(sbox, 7.0, if sfocus { 1.0 } else { 0.5 }, if sfocus { ACCENT } else { CONTROL_BORDER });
        c.fill_circle_ring(sbox.x + 15.0, sbox.y + 14.0, 4.2, TEXT_DIM);
        c.line(sbox.x + 18.2, sbox.y + 17.2, sbox.x + 21.2, sbox.y + 20.2, 1.4, TEXT_DIM);
        self.hits.push(Hit { rect: sbox, act: Act::FocusSearch, cursor: 2 });
        let text_x = sbox.x + 28.0;
        let text_w = sbox.w - 28.0 - 32.0;
        if self.search.is_empty() {
            self.draw_text(c, "搜索键值（F5 / 音量 / 鼠标…）", Rect::new(text_x, sbox.y, text_w, sbox.h), 12.0, false, TEXT_DIM, Align::Left);
        } else {
            let clip = c.clip(Rect::new(text_x, sbox.y, text_w, sbox.h));
            self.draw_text(c, &self.search, Rect::new(text_x, sbox.y, text_w, sbox.h), 12.0, false, TEXT, Align::Left);
            c.restore(clip);
            let clr = Rect::new(sbox.right() - 28.0, sbox.y + 5.0, 20.0, 20.0);
            let ch = clr.contains(self.mouse.0, self.mouse.1);
            if ch {
                c.fill_circle(clr.x + 10.0, clr.y + 10.0, 9.0, Color::hex(0xE8E8EC));
            }
            let ccol = if ch { TEXT } else { TEXT_SUB };
            c.line(clr.x + 6.5, clr.y + 6.5, clr.x + 13.5, clr.y + 13.5, 1.4, ccol);
            c.line(clr.x + 13.5, clr.y + 6.5, clr.x + 6.5, clr.y + 13.5, 1.4, ccol);
            self.hits.push(Hit { rect: clr.inset(-4.0, -4.0), act: Act::ClearSearch, cursor: 1 });
        }

        // 第二行：分类标签（左侧排开，搜索时统一弱化）
        let searching = !self.search.trim().is_empty();
        let mut tx = panel.x + 20.0;
        for (i, name) in CHOOSER_CATS.iter().enumerate() {
            let r = Rect::new(tx, panel.y + 50.0, 72.0, 28.0);
            let sel = !searching && self.chooser_cat == i;
            let hover = r.contains(self.mouse.0, self.mouse.1) && !sel;
            let bg = if sel { ACCENT_SOFT } else if hover { CONTROL_HOVER } else { CONTROL_BG };
            c.fill_round_rect(r, 7.0, bg);
            c.stroke_round_rect(r, 7.0, 0.5, if sel { ACCENT_SOFT_BORDER } else { CONTROL_BORDER });
            self.draw_text(c, name, r, 12.0, sel, if sel { ACCENT_TEXT } else if searching { TEXT_SUB } else { TEXT }, Align::Center);
            self.hits.push(Hit { rect: r, act: Act::ChooserCat(i), cursor: 1 });
            tx += 76.0;
        }

        // 拾取态提示（从高级键页跳过来选键时）
        if let Some(p) = self.pick {
            let hint = match p {
                PickTarget::AdvKey1 => "正在为高级键选择「键 1」",
                PickTarget::AdvKey2 => "正在为高级键选择「键 2」",
                PickTarget::AdvOut => "正在为高级键选择「输出键」",
            };
            let r = Rect::new(panel.right() - 20.0 - 320.0, panel.y + 50.0, 320.0, 28.0);
            c.fill_round_rect(r, 7.0, ACCENT_SOFT);
            self.draw_text(c, hint, r, 11.5, true, ACCENT_TEXT, Align::Center);
        } else if searching {
            let n = self.filtered_options().len();
            self.draw_text(c, &format!("搜索「{}」：{n} 项", self.search.trim()), Rect::new(tx + 8.0, panel.y + 50.0, 320.0, 28.0), 11.5, false, ACCENT_TEXT, Align::Left);
        }

        // 候选网格：6 列，带裁剪滚动
        let grid = Rect::new(panel.x + 20.0, panel.y + 88.0, panel.w - 48.0, (panel.h - 102.0).max(40.0));
        let opts = self.filtered_options();
        // 网格高度取整行，末行不再被裁成一半
        let rows_total = (opts.len() + 4) / 5;
        let grid = Rect::new(grid.x, grid.y, grid.w, (rows_total as f32 * 46.0 - 6.0).min(grid.h).max(40.0));
        let sel_code = self.sel_slot.and_then(|s| self.draft[self.layer].get(s).copied());
        if opts.is_empty() {
            self.draw_text(c, "没有匹配的键值", Rect::new(grid.x, grid.y + 24.0, grid.w, 24.0), 12.0, false, TEXT_DIM, Align::Center);
        }
        let cols = 5usize;
        let col_gap = 10.0;
        let col_w = (grid.w - col_gap * (cols as f32 - 1.0)) / cols as f32;
        let row_h = 40.0;
        let step = 46.0;
        let rows = (opts.len() + cols - 1) / cols;
        let max_off = (rows as f32 * step - grid.h).max(0.0);
        let off = self.scroll_of(ScrollArea::Chooser).min(max_off);
        let clip = c.clip(grid);
        for (idx, (code, label)) in opts.iter().enumerate() {
            let cx = grid.x + (idx % cols) as f32 * (col_w + col_gap);
            let cy = grid.y + (idx / cols) as f32 * step - off;
            if cy + row_h < grid.y || cy > grid.bottom() {
                continue;
            }
            let r = Rect::new(cx, cy, col_w, row_h);
            let sel = sel_code == Some(*code);
            let hover = r.contains(self.mouse.0, self.mouse.1) && self.sel_slot.is_some();
            let bg = if sel { ACCENT_SOFT } else if hover { Color::hex(0xF4FAFF) } else { CONTROL_BG };
            c.fill_round_rect(r, 7.0, bg);
            c.stroke_round_rect(r, 7.0, if sel { 1.0 } else { 0.5 }, if sel { ACCENT } else { CONTROL_BORDER });
            let mut size = 12.5;
            while size > 8.5 && c.measure(label, size, sel).0 > r.w - 24.0 {
                size -= 0.5;
            }
            self.draw_text(c, label, Rect::new(r.x + 12.0, r.y, r.w - 20.0, r.h), size, sel, if sel { ACCENT_TEXT } else { TEXT }, Align::Left);
            self.hits.push(Hit { rect: r, act: Act::Assign(*code), cursor: 1 });
        }
        c.restore(clip);
        self.hits.push(Hit { rect: grid, act: Act::Scroll(ScrollArea::Chooser), cursor: 0 });
        if max_off > 0.0 {
            let track = Rect::new(grid.right() + 6.0, grid.y, 4.0, grid.h);
            c.fill_round_rect(track, 2.0, Color::hex(0xE8E8EC));
            let vis = (grid.h / (grid.h + max_off)).clamp(0.15, 1.0);
            let th = grid.h * vis;
            let ty = grid.y + (grid.h - th) * (off / max_off).clamp(0.0, 1.0);
            c.fill_round_rect(Rect::new(track.x, ty, 4.0, th), 2.0, Color::hex(0x8B8D98));
        }

        // —— 右：选中键卡（Wooting 的 bindings 行式）——
        let side = Rect::new(panel.right() + 14.0, top, side_w, panel.h);
        self.draw_card(c, side);
        self.card_head(c, side, "选中的键", "");
        let mut sy = side.y + 34.0;
        match self.sel_slot {
            None => {
                self.draw_text(c, "点键盘上的任意键", Rect::new(side.x + 20.0, sy, side.w - 40.0, 22.0), 12.0, false, TEXT_SUB, Align::Left);
                self.draw_text(c, "这里显示它的键值与灯色", Rect::new(side.x + 20.0, sy + 22.0, side.w - 40.0, 20.0), 11.0, false, TEXT_DIM, Align::Left);
            }
            Some(slot) => {
                let name = keys::slot_name(slot);
                self.draw_text(c, &name, Rect::new(side.x + 20.0, sy, side.w - 90.0, 32.0), 19.0, true, TEXT, Align::Left);
                let lg = Rect::new(side.right() - 20.0 - 58.0, sy + 3.0, 58.0, 24.0);
                c.fill_round_rect(lg, 12.0, Color::hex(0xF2F2F5));
                self.draw_text(c, &format!("第 {} 层", self.layer + 1), lg, 10.5, false, TEXT_SUB, Align::Center);
                sy += 42.0;
                let cur = self.draft[self.layer].get(slot).copied().unwrap_or(0);
                let orig = self.keymap.get(self.layer).and_then(|l| l.get(slot)).copied().unwrap_or(0);
                self.stat_row(c, side, sy, "当前键值", &keys::label(cur));
                sy += 30.0;
                if cur != orig {
                    self.stat_row(c, side, sy, "键盘里还是", &keys::label(orig));
                    sy += 30.0;
                }
                self.stat_row(c, side, sy, "按键编号", &format!("#{slot}"));
                sy += 30.0;
                // 灯色行
                let rgb = self.static_colors.get(slot).copied().unwrap_or([0, 0, 0]);
                self.draw_text(c, "这个键的灯色", Rect::new(side.x + 20.0, sy, 110.0, 24.0), 11.0, false, TEXT_DIM, Align::Left);
                let chip = Rect::new(side.right() - 20.0 - 24.0, sy + 4.0, 24.0, 16.0);
                c.fill_round_rect(chip, 4.0, Color::rgb(rgb[0], rgb[1], rgb[2]));
                c.stroke_round_rect(chip, 4.0, 0.5, CARD_BORDER);
                self.draw_text(
                    c,
                    &format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]),
                    Rect::new(side.x + 130.0, sy, side.w - 180.0, 24.0),
                    11.5,
                    false,
                    TEXT,
                    Align::Right,
                );
                sy += 34.0;
                c.line(side.x + 20.0, sy, side.right() - 20.0, sy, 0.5, Color::hex(0xE7E8EC));
                sy += 14.0;

                // 快捷入口贴卡底
                let bw = side.w - 40.0;
                let half = (bw - 8.0) / 2.0;
                let by = (side.bottom() - 84.0).max(sy + 8.0);
                self.btn(c, Rect::new(side.x + 20.0, by, half, 32.0), "设为高级键", BtnKind::Secondary, Act::Nav(Page::Advanced));
                self.btn(c, Rect::new(side.x + 28.0 + half, by, half, 32.0), "录进宏", BtnKind::Secondary, Act::Nav(Page::Macro));
                self.btn(c, Rect::new(side.x + 20.0, by + 38.0, half, 32.0), "清除绑定", BtnKind::Ghost, Act::Assign(0));
                self.btn(c, Rect::new(side.x + 28.0 + half, by + 38.0, half, 32.0), "恢复默认", BtnKind::Ghost, Act::ResetSlot);
            }
        }
    }

    /// 行式「标签 → 值」，用在选中键卡里
    fn stat_row(&self, c: &Canvas, card: Rect, y: f32, label: &str, value: &str) {
        self.draw_text(c, label, Rect::new(card.x + 20.0, y, 110.0, 24.0), 11.0, false, TEXT_DIM, Align::Left);
        self.draw_text(c, value, Rect::new(card.x + 120.0, y, card.w - 140.0, 24.0), 12.0, true, TEXT, Align::Right);
    }

    fn paint_settings(&mut self, c: &Canvas, body: Rect) {
        let st = self.status.clone();

        // —— 顶部左：设备信息（行式）——
        let top_h = 178.0;
        let info_w = (body.w * 0.62).max(420.0);
        let info = Rect::new(body.x, body.y, info_w, top_h);
        self.draw_card(c, info);
        self.draw_text(c, "设备信息", Rect::new(info.x + 20.0, info.y + 10.0, 220.0, 28.0), 14.5, true, TEXT, Align::Left);
        let rf = Rect::new(info.right() - 20.0 - 112.0, info.y + 10.0, 112.0, 30.0);
        self.btn(c, rf, "刷新设备数据", BtnKind::Secondary, Act::Refresh);
        let mut y = info.y + 46.0;
        self.row_text(c, info, y, "型号", "Rainy75 V2（75% 81 键）");
        y += 24.0;
        let conn = if st.connected {
            if st.wireless { "2.4G 接收器 0x3071".to_string() } else { "USB 有线 0x3075".to_string() }
        } else {
            "未连接".to_string()
        };
        self.row_text(c, info, y, "连接", &conn);
        y += 24.0;
        let ver = format!(
            "固件 {} · 接收器 {}",
            st.fw_text(),
            match st.receiver_fw {
                Some(v) => format_receiver_version(&v),
                None => "—".to_string(),
            }
        );
        self.row_text(c, info, y, "版本", &ver);
        y += 24.0;
        self.row_text(c, info, y, "回报率", &st.rate_text());
        y += 24.0;
        self.row_text(c, info, y, "协议", "单帧 256 字节 · 数据上限读 245 / 写 240");

        // —— 顶部右：电量 ——
        let batt = Rect::new(info.right() + 16.0, body.y, body.w - info_w - 16.0, top_h);
        self.draw_card(c, batt);
        self.draw_text(c, "电量", Rect::new(batt.x + 20.0, batt.y + 10.0, 180.0, 28.0), 14.5, true, TEXT, Align::Left);
        let pct = st.battery.unwrap_or(0);
        self.draw_text(c, &format!("{pct}%"), Rect::new(batt.x + 22.0, batt.y + 38.0, 220.0, 46.0), 32.0, true, TEXT, Align::Left);
        let state_text = match (st.battery.is_some(), st.charge) {
            (false, _) => "未读到电量".to_string(),
            (true, 1) => "充电中".to_string(),
            (true, 0) => "电池供电".to_string(),
            (true, _) => "有线供电".to_string(),
        };
        self.draw_text(c, &state_text, Rect::new(batt.x + 22.0, batt.y + 86.0, batt.w - 44.0, 18.0), 11.5, false, TEXT_SUB, Align::Left);
        let cfg_line = format!("配置 {}", st.config + 1);
        self.draw_text(c, &cfg_line, Rect::new(batt.x + 22.0, batt.y + 132.0, batt.w - 44.0, 20.0), 11.0, false, TEXT_DIM, Align::Left);
        let bar = Rect::new(batt.x + 22.0, batt.y + 112.0, batt.w - 44.0, 8.0);
        c.fill_round_rect(bar, 4.0, Color::hex(0xE8E8EC));
        c.fill_round_rect(Rect::new(bar.x, bar.y, bar.w * (pct as f32 / 100.0).clamp(0.0, 1.0), bar.h), 4.0, GOOD);

        // —— 下方：单列行式设置卡（可滚动）——
        let card = Rect::new(body.x, info.bottom() + 16.0, body.w, (body.bottom() - info.bottom() - 16.0).max(160.0));
        self.draw_card(c, card);
        let view_h = card.h - 24.0;
        let max_off = (SETTINGS_CONTENT_H - view_h).max(0.0);
        let off = self.scroll_of(ScrollArea::Settings).min(max_off);
        let clip = c.clip(Rect::new(card.x + 1.0, card.y + 1.0, card.w - 2.0, card.h - 2.0));
        let mut y = card.y + 12.0 - off;

        // 回报率
        let sel_rate = st.report_rate as usize;
        self.setting_row(c, card, y, "回报率", "", |ui, cc, r| {
            let items: Vec<(String, Act)> = REPORT_RATES
                .iter()
                .enumerate()
                .map(|(i, hz)| (format!("{hz} Hz"), Act::Rate(i as u8)))
                .collect();
            let w = 384.0;
            ui.segments(cc, Rect::new(r.right() - w - 12.0, r.y + 10.0, w, 32.0), &items, sel_rate);
        });
        y += 52.0;

        // 系统模式
        let mac = self.mac_mode;
        self.setting_row(c, card, y, "系统模式", "", |ui, cc, r| {
            let items = vec![("Windows".to_string(), Act::MacMode(false)), ("macOS".to_string(), Act::MacMode(true))];
            ui.segments(cc, Rect::new(r.right() - 384.0 - 12.0, r.y + 10.0, 384.0, 32.0), &items, mac as usize);
        });
        y += 52.0;

        // 锁定 Win 键
        let win_locked = self.win_locked;
        self.setting_row(c, card, y, "锁定 Win 键", "", |ui, cc, r| {
            ui.toggle(cc, Rect::new(r.right() - 12.0 - 48.0, r.y + 14.0, 48.0, 24.0), win_locked, Act::WinLock);
        });
        y += 52.0;

        // 模块位：旋钮与屏幕是同位置的替换件，出厂两个都不装
        let module = self.module;
        self.setting_row(c, card, y, "模块位", "", |ui, cc, r| {
            let items = vec![
                ("空着".to_string(), Act::SetModule(0)),
                ("旋钮".to_string(), Act::SetModule(1)),
                ("IPS 屏".to_string(), Act::SetModule(2)),
                ("矩阵屏".to_string(), Act::SetModule(3)),
            ];
            let sel = match module {
                Module::None => 0,
                Module::Knob => 1,
                Module::Screen => 2,
                Module::Matrix => 3,
            };
            ui.segments(cc, Rect::new(r.right() - 348.0 - 12.0, r.y + 10.0, 348.0, 32.0), &items, sel);
        });
        y += 52.0;

        // 按键消抖
        let deb = self.deb_down.first().copied().unwrap_or(5);
        let deb_sel = (deb as usize).min(5).saturating_sub(1);
        self.setting_row(c, card, y, "按键消抖", "", |ui, cc, r| {
            let items: Vec<(String, Act)> = (1..=5u8).map(|v| (format!("{v} ms"), Act::DebTo(v))).collect();
            ui.segments(cc, Rect::new(r.right() - 384.0 - 12.0, r.y + 10.0, 384.0, 32.0), &items, deb_sel);
        });
        y += 52.0;

        // 空闲休眠
        let sl = self.sleep_light;
        let sl_sel = SLEEP_PRESETS.iter().position(|v| *v as u16 == sl).unwrap_or(0);
        self.setting_row(c, card, y, "空闲休眠", "", |ui, cc, r| {
            let items: Vec<(String, Act)> = SLEEP_PRESETS
                .iter()
                .map(|v| {
                    let t = if *v == 0 { "关闭".to_string() } else { format!("{v} 分钟") };
                    (t, Act::SleepLightTo(*v as u16))
                })
                .collect();
            ui.segments(cc, Rect::new(r.right() - 384.0 - 12.0, r.y + 10.0, 384.0, 32.0), &items, sl_sel);
        });
        y += 52.0;

        // 深度休眠
        let sd = self.sleep_deep;
        let sd_sel = SLEEP_PRESETS.iter().position(|v| *v as u16 == sd).unwrap_or(0);
        self.setting_row(c, card, y, "深度休眠", "", |ui, cc, r| {
            let items: Vec<(String, Act)> = SLEEP_PRESETS
                .iter()
                .map(|v| {
                    let t = if *v == 0 { "关闭".to_string() } else { format!("{v} 分钟") };
                    (t, Act::SleepDeepTo(*v as u16))
                })
                .collect();
            ui.segments(cc, Rect::new(r.right() - 384.0 - 12.0, r.y + 10.0, 384.0, 32.0), &items, sd_sel);
        });
        y += 52.0;

        // 配置档
        let cur_cfg = st.config;
        self.setting_row(c, card, y, "配置档", "", |ui, cc, r| {
            let items: Vec<(String, Act)> = (0..CONFIGS)
                .map(|i| (format!("配置 {}", i + 1), Act::Profile(i)))
                .collect();
            ui.segments(cc, Rect::new(r.right() - 384.0 - 12.0, r.y + 10.0, 384.0, 32.0), &items, cur_cfg);
        });
        y += 52.0;

        // 启用当前配置
        let cfg_on = self.enabled_configs[st.config];
        let enabled_list: Vec<String> = (0..CONFIGS).filter(|i| self.enabled_configs[*i]).map(|i| (i + 1).to_string()).collect();
        let en_text = if enabled_list.is_empty() { "已启用：无（切配置时会被跳过）".to_string() } else { format!("已启用：{}", enabled_list.join("、")) };
        self.setting_row(c, card, y, "启用当前配置", &en_text, |ui, cc, r| {
            let n = st.config + 1;
            let label = if cfg_on { format!("停用配置 {n}") } else { format!("启用配置 {n}") };
            ui.btn(cc, Rect::new(r.right() - 12.0 - 132.0, r.y + 10.0, 132.0, 32.0), &label, BtnKind::Secondary, Act::ToggleProfile);
        });
        y += 52.0;

        // 维护
        y += 10.0;
        self.section_title(c, "维护", card.x + 22.0, y);
        y += 28.0;
        let bx = card.x + 22.0;
        self.btn(c, Rect::new(bx, y, 148.0, 34.0), "重新读取键盘", BtnKind::Secondary, Act::Refresh);
        self.btn(c, Rect::new(bx + 160.0, y, 148.0, 34.0), "恢复出厂设置", BtnKind::DangerSoft, Act::FactoryReset);
        self.draw_text(c, "恢复出厂会清空键位、灯效、宏与高级键，不可撤销；写入后键盘自行重启", Rect::new(bx + 320.0, y, card.w - 360.0, 34.0), 11.0, false, TEXT_SUB, Align::Left);
        y += 46.0;

        // 固件升级
        y += 10.0;
        self.section_title(c, "固件升级", card.x + 22.0, y);
        y += 26.0;
        self.draw_text(c, "刷固件走官方 WOB HUB（本驱动不写固件区，避免变砖）。", Rect::new(card.x + 22.0, y, card.w - 44.0, 18.0), 11.0, false, TEXT_SUB, Align::Left);
        y += 20.0;
        self.draw_text(c, "本驱动只读写配置参数：键位、灯效、宏、高级键、回报率、休眠与系统模式。", Rect::new(card.x + 22.0, y, card.w - 44.0, 18.0), 11.0, false, TEXT_SUB, Align::Left);
        y += 24.0;

        // 关于
        y += 10.0;
        self.section_title(c, "关于", card.x + 22.0, y);
        y += 26.0;
        self.draw_text(c, &format!("Rainy 75 V2 驱动 v{} · 纯 Rust + Win32/GDI+ 原生界面", env!("CARGO_PKG_VERSION")), Rect::new(card.x + 22.0, y, card.w - 44.0, 18.0), 11.5, false, TEXT_SUB, Align::Left);
        y += 20.0;

        c.restore(clip);
        self.hits.push(Hit { rect: card, act: Act::Scroll(ScrollArea::Settings), cursor: 0 });

        // 滚动条
        if max_off > 0.0 {
            let track = Rect::new(card.right() - 12.0, card.y + 12.0, 4.0, card.h - 24.0);
            c.fill_round_rect(track, 2.0, Color::hex(0xE8E8EC));
            let vis = (view_h / SETTINGS_CONTENT_H).clamp(0.15, 1.0);
            let th = track.h * vis;
            let ty = track.y + (track.h - th) * (off / max_off).clamp(0.0, 1.0);
            c.fill_round_rect(Rect::new(track.x, ty, 4.0, th), 2.0, Color::hex(0x8B8D98));
        }
    }

    /// 设置页的单行：左侧标题 + 描述，右侧控件，行底一条发丝分隔线
    fn setting_row(&mut self, c: &Canvas, card: Rect, y: f32, title: &str, desc: &str, draw: impl FnOnce(&mut Ui, &Canvas, Rect)) {
        let row = Rect::new(card.x + 12.0, y, card.w - 24.0, 52.0);
        self.draw_text(c, title, Rect::new(card.x + 22.0, y + 2.0, 340.0, 24.0), 13.5, true, TEXT, Align::Left);
        self.draw_text(c, desc, Rect::new(card.x + 22.0, y + 24.0, 460.0, 20.0), 11.5, false, TEXT_SUB, Align::Left);
        draw(self, c, row);
        c.line(card.x + 20.0, y + 51.5, card.right() - 20.0, y + 51.5, 0.5, Color::hex(0xE8E8EC));
    }

    /// 一排互斥分段按钮
    fn segments(&mut self, c: &Canvas, rect: Rect, items: &[(String, Act)], sel: usize) {
        let n = items.len() as f32;
        if n <= 0.0 {
            return;
        }
        let gap = 6.0;
        let w = (rect.w - gap * (n - 1.0)) / n;
        for (i, (text, act)) in items.iter().enumerate() {
            let r = Rect::new(rect.x + i as f32 * (w + gap), rect.y, w, rect.h);
            let kind = if i == sel { BtnKind::ChipOn } else { BtnKind::Chip };
            self.btn(c, r, text, kind, *act);
        }
    }

    fn row_text(&mut self, c: &Canvas, card: Rect, y: f32, k: &str, v: &str) {
        self.draw_text(c, k, Rect::new(card.x + 18.0, y, 96.0, 22.0), 12.0, false, TEXT_SUB, Align::Left);
        self.draw_text(c, v, Rect::new(card.x + 108.0, y, card.w - 210.0, 22.0), 12.5, false, TEXT, Align::Left);
    }
}

/// 固件灯效的近似配色预览（固件在键盘里跑，界面只能按参数模拟走向）
fn firmware_preview(l: &LightState) -> [[u8; 3]; LIGHTS] {
    let mut out = [[0u8; 3]; LIGHTS];
    if !l.enabled {
        return out;
    }
    let lamps = r75_light::layout();
    for lamp in lamps.iter() {
        let pos = if l.direction == 0 { lamp.cx } else { lamp.cy };
        let hue = l.h.wrapping_add((pos * 96.0) as u8);
        let (r, g, b) = light::hsv_to_rgb(hue, l.s, l.v);
        out[lamp.light] = [r, g, b];
    }
    // 46 号灯位跟随 Caps
    out[CAPS_LIGHT] = out[CAPS_LIGHT];
    out
}

/// 色相条：渐变底色替代纯色滑槽
fn hue_track(c: &Canvas, r: Rect) {
    let steps = 64;
    let w = r.w / steps as f32;
    for i in 0..steps {
        let h = (i as f32 / steps as f32 * 255.0) as u8;
        let (rr, gg, bb) = light::hsv_to_rgb(h, 225, 235);
        c.fill_rect(Rect::new(r.x + i as f32 * w, r.y, w + 0.6, r.h), Color::rgb(rr, gg, bb));
    }
    c.stroke_round_rect(r, r.h / 2.0, 1.0, CARD_BORDER);
}

// ———————————— 工坊：旋转编码器与 IPS 屏幕都在这个模块位上 ————————————

impl Ui {
    fn paint_workshop(&mut self, c: &Canvas, body: Rect) {
        // —— 模块仓：一个位置，四种可能（空 / 旋钮 / IPS 屏幕 / 矩阵屏）——
        let card = Rect::new(body.x, body.y, body.w, 148.0);
        self.draw_card(c, card);
        self.draw_text(c, "模块位里的替换件", Rect::new(card.x + 20.0, card.y + 10.0, 220.0, 28.0), 14.5, true, TEXT, Align::Left);

        // 右上：固件识别结果 + 重新识别
        let badge = Rect::new(card.x + 200.0, card.y + 10.0, card.w - 420.0, 26.0);
        let (dot, btext, bcolor) = match &self.detect {
            None => (Color::hex(0xB0B3BB), "还没探测模块位".to_string(), TEXT_SUB),
            Some(r) => {
                let col = if r.warn {
                    DANGER
                } else if r.kind.is_detectable() {
                    GOOD
                } else {
                    Color::hex(0xB0B3BB)
                };
                (col, r.note.clone(), col)
            }
        };
        c.fill_circle(badge.x + 5.0, badge.y + badge.h / 2.0, 3.5, dot);
        let mut size = 11.0;
        while size > 9.0 && c.measure(&btext, size, false).0 > badge.w - 12.0 {
            size -= 0.5;
        }
        self.draw_text(c, &btext, Rect::new(badge.x + 16.0, badge.y, badge.w - 16.0, badge.h), size, false, bcolor, Align::Left);
        self.btn(c, Rect::new(card.right() - 148.0, card.y + 8.0, 128.0, 30.0), "重新识别", BtnKind::Secondary, Act::DetectModule);


        let gap = 10.0;
        let cw = (card.w - 40.0 - gap * 3.0) / 4.0;
        let cy = card.y + 50.0;
        let cards: [(&str, &str, &str, Module, u8); 4] = [
            ("空", "空着", "出厂状态", Module::None, 0),
            ("钮", "旋钮", "三个动作可分配键值", Module::Knob, 1),
            ("屏", "IPS 屏幕", "320×172 · GIF / 静图", Module::Screen, 2),
            ("阵", "矩阵屏", "49 灯位点阵", Module::Matrix, 3),
        ];
        for (i, (icon, name, desc, m, idx)) in cards.iter().enumerate() {
            let r = Rect::new(card.x + 20.0 + i as f32 * (cw + gap), cy, cw, 84.0);
            self.module_card(c, r, *idx, icon, name, desc, *m);
        }

        let top = card.bottom() + 12.0;
        match self.module {
            Module::None => self.paint_workshop_empty(c, Rect::new(body.x, top, body.w, body.bottom() - top)),
            Module::Knob => {
                let knob_card = Rect::new(body.x, top, body.w, 168.0);
                self.draw_card(c, knob_card);
                self.draw_knob_body(c, knob_card);
                self.draw_chooser(c, knob_card.bottom() + 12.0, body);
            }
            Module::Screen => self.paint_workshop_screen(c, Rect::new(body.x, top, body.w, body.bottom() - top)),
            Module::Matrix => self.paint_workshop_matrix(c, Rect::new(body.x, top, body.w, body.bottom() - top)),
        }
    }

    fn module_card(&mut self, c: &Canvas, r: Rect, idx: u8, icon: &str, name: &str, desc: &str, m: Module) {
        let on = self.module == m;
        let hover = r.contains(self.mouse.0, self.mouse.1);
        // 固件识别到的配件，在卡上加一个「已识别」小点
        let detected = match (&self.detect, m) {
            (Some(rep), Module::Screen) => rep.kind == ModuleKind::Ips,
            (Some(rep), Module::Matrix) => rep.kind == ModuleKind::Matrix,
            _ => false,
        };
        c.fill_round_rect(
            r,
            10.0,
            if on {
                Color::hex(0xF4FAFF)
            } else if hover {
                Color::hex(0xF7F7F9)
            } else {
                Color::WHITE
            },
        );
        c.stroke_round_rect(r, 10.0, if on { 1.4 } else { 1.0 }, if on { ACCENT } else { CARD_BORDER });
        let ib = Rect::new(r.x + 14.0, r.y + 14.0, 30.0, 30.0);
        c.fill_round_rect(ib, 9.0, if on { ACCENT } else { Color::hex(0xEDEEF2) });
        self.draw_text(c, icon, ib, 13.5, true, if on { Color::WHITE } else { TEXT_SUB }, Align::Center);
        self.draw_text(c, name, Rect::new(r.x + 52.0, r.y + 16.0, r.w - 68.0, 26.0), 12.5, true, TEXT, Align::Left);
        self.draw_text(c, desc, Rect::new(r.x + 14.0, r.y + 52.0, r.w - 28.0, 20.0), 10.0, false, TEXT_SUB, Align::Left);
        if on {
            let tag = Rect::new(r.right() - 14.0 - 52.0, r.y + 10.0, 52.0, 20.0);
            c.fill_round_rect(tag, 10.0, ACCENT_SOFT);
            self.draw_text(c, "使用中", tag, 10.0, false, ACCENT_TEXT, Align::Center);
        }
        if detected {
            c.fill_circle(r.right() - 17.0, r.y + 40.0, 3.5, GOOD);
        }
        self.hits.push(Hit { rect: r, act: Act::SetModule(idx), cursor: 1 });
    }

    /// 矩阵屏：识别到了，但灯位编辑等真机确认排布后再补
    fn paint_workshop_matrix(&mut self, c: &Canvas, area: Rect) {
        let r = Rect::new(area.x, area.y, area.w, area.h);
        self.draw_card(c, r);
        self.draw_text(c, "矩阵屏 · 49 灯位", Rect::new(r.x + 20.0, r.y + 10.0, 260.0, 28.0), 14.5, true, TEXT, Align::Left);

        let (ok, note) = match (&self.detect, &self.detect_conflict) {
            (_, Some(conf)) => (false, conf.clone()),
            (Some(rep), None) if rep.kind == ModuleKind::Matrix => (true, rep.note.clone()),
            (Some(rep), None) => (false, rep.note.clone()),
            (None, None) => (false, "还没探测，点右上「重新识别」".to_string()),
        };
        let conflict = self.detect_conflict.is_some();
        let col = if conflict {
            ACCENT_TEXT
        } else if ok {
            GOOD
        } else {
            TEXT_SUB
        };
        c.fill_circle(r.x + 26.0, r.y + 54.0, 3.5, col);
        self.draw_text(c, &note, Rect::new(r.x + 38.0, r.y + 44.0, r.w - 60.0, 20.0), 11.5, false, col, Align::Left);

        // 已读到的三层参数（官方 assertMatrixBaseline 的三组）
        let rows: [(&str, &str, &str); 3] = [
            ("灯位颜色", "参数 54 · 147 字节", "49 个灯位 × RGB"),
            ("静态标记", "参数 55 · 49 字节", "每个灯位是否用静态色"),
            ("灯效参数", "参数 56 · 8 字节", "模式 / 速度 / 方向 / 配色模式"),
        ];
        let mut y = r.y + 78.0;
        let mode = self.detect.as_ref().and_then(|d| d.matrix_mode);
        for (i, (title, param, desc)) in rows.iter().enumerate() {
            let row = Rect::new(r.x + 20.0, y, r.w - 40.0, 46.0);
            c.fill_round_rect(row, 8.0, Color::hex(0xFAFAFB));
            c.stroke_round_rect(row, 8.0, 1.0, Color::hex(0xEFEFF3));
            self.draw_text(c, title, Rect::new(row.x + 14.0, row.y, 100.0, row.h), 12.0, true, TEXT, Align::Left);
            self.draw_text(c, param, Rect::new(row.x + 116.0, row.y, 160.0, row.h), 11.0, false, TEXT_SUB, Align::Left);
            let extra = if i == 2 {
                match mode {
                    Some(m) => format!("{desc} · 当前：{}（{}）", m.name(), m.mode),
                    None => desc.to_string(),
                }
            } else {
                desc.to_string()
            };
            self.draw_text(c, &extra, Rect::new(row.x + 282.0, row.y, row.w - 300.0, row.h), 11.0, false, TEXT_SUB, Align::Left);
            y += 52.0;
        }

        // 下半：点阵排布（暂定）+ 说明
        let y2 = y + 6.0;
        let left = Rect::new(r.x + 20.0, y2, 292.0, r.bottom() - y2 - 18.0);
        c.fill_round_rect(left, 10.0, Color::hex(0xFAFAFB));
        c.stroke_round_rect(left, 10.0, 1.0, Color::hex(0xEFEFF3));
        self.draw_text(c, "灯位编号（暂定 7×7）", Rect::new(left.x + 14.0, left.y + 10.0, 220.0, 20.0), 12.0, true, TEXT, Align::Left);
        self.draw_text(c, "等真机确认实际排布", Rect::new(left.x + 14.0, left.y + 28.0, 220.0, 18.0), 10.5, false, TEXT_DIM, Align::Left);
        let cols = 7usize;
        let step = 27.0;
        let gx = left.x + (left.w - ((cols as f32 - 1.0) * step + 18.0)) / 2.0;
        let gy = left.y + 58.0;
        for i in 0..49usize {
            let cx = gx + (i % cols) as f32 * step;
            let cyy = gy + (i / cols) as f32 * step;
            c.fill_circle(cx + 9.0, cyy + 9.0, 9.0, Color::hex(0xE8EEF6));
            self.draw_text(
                c,
                &format!("{}", i + 1),
                Rect::new(cx, cyy, 18.0, 18.0),
                8.0,
                false,
                Color::hex(0x50607A),
                Align::Center,
            );
        }

        let right_x = left.right() + 12.0;
        let note_card = Rect::new(right_x, y2, r.right() - 20.0 - right_x, 132.0);
        c.fill_round_rect(note_card, 10.0, Color::hex(0xF4FAFF));
        c.stroke_round_rect(note_card, 10.0, 1.0, Color::hex(0xD6E9FF));
        self.draw_text(c, "这一个板块本轮先只做识别", Rect::new(note_card.x + 16.0, note_card.y + 14.0, 400.0, 20.0), 12.0, true, ACCENT_TEXT, Align::Left);
        let mode_line = match mode {
            Some(m) => format!("当前灯效：{}（模式 {}，速度 {}，方向 {}，配色模式 {}）", m.name(), m.mode, m.speed, m.direction, m.color_mode),
            None => "还没读到灯效参数（56）。".to_string(),
        };
        for (i, line) in [
            mode_line.as_str(),
            "灯位上色、静态图案、改灯效模式这些编辑能力，等你的键盘到了、确认 49 个灯位实际怎么排之后再补。",
            "固件这边已经能读三组参数：长度不对会直接说是哪一组不对，不会瞎写；类型不是 0/1/2 时只提示、不改界面。",
        ]
        .iter()
        .enumerate()
        {
            self.draw_text(
                c,
                line,
                Rect::new(note_card.x + 16.0, note_card.y + 42.0 + i as f32 * 22.0, note_card.w - 32.0, 22.0),
                11.0,
                false,
                TEXT_SUB,
                Align::Left,
            );
        }

        // 右下：接上实物之后的顺序，先讲清楚再等真机
        let next = Rect::new(right_x, note_card.bottom() + 12.0, note_card.w, y2 + left.h - note_card.bottom() - 12.0);
        c.fill_round_rect(next, 10.0, Color::hex(0xFAFAFB));
        c.stroke_round_rect(next, 10.0, 1.0, Color::hex(0xEFEFF3));
        self.draw_text(c, "接上实物之后按这个顺序补", Rect::new(next.x + 16.0, next.y + 12.0, 360.0, 20.0), 12.0, true, TEXT, Align::Left);
        for (i, line) in [
            "① 先「重新识别」一遍，确认 131 还是不是 2、54/55/56 三组长度是否都齐。",
            "② 再试着点亮 1、7、43、49 四个角，确认灯位是不是 7×7 逐行排。",
            "③ 排布确认后开编辑：灯位上色、静态图案、灯效模式（复用键盘那 34 种）。",
        ]
        .iter()
        .enumerate()
        {
            self.draw_text(c, line, Rect::new(next.x + 16.0, next.y + 40.0 + i as f32 * 22.0, next.w - 32.0, 22.0), 11.0, false, TEXT_SUB, Align::Left);
        }
    }

    fn paint_workshop_empty(&mut self, c: &Canvas, area: Rect) {
        let r = Rect::new(area.x, area.y, area.w, area.h);
        self.draw_card(c, r);
        let cx = r.x + r.w / 2.0;
        let cy = r.y + r.h / 2.0 - 34.0;
        for (i, glyph) in ["钮", "屏", "阵"].iter().enumerate() {
            let ox = cx - 68.0 + i as f32 * 68.0;
            c.fill_circle(ox, cy, 22.0, Color::hex(0xF0F1F4));
            self.draw_text(c, glyph, Rect::new(ox - 22.0, cy - 11.0, 44.0, 22.0), 13.0, true, TEXT_DIM, Align::Center);
        }
        self.draw_text(c, "模块位现在是空着的", Rect::new(r.x, cy + 40.0, r.w, 26.0), 15.0, true, TEXT, Align::Center);
        self.draw_text(
            c,
            "这就是出厂状态。旋钮、IPS 屏幕、矩阵屏都只能装在那一个位置上，插上后驱动会自动认出来",
            Rect::new(r.x + 40.0, cy + 68.0, r.w - 80.0, 22.0),
            12.0,
            false,
            TEXT_SUB,
            Align::Center,
        );
        self.draw_text(
            c,
            "屏幕和矩阵屏能自动认；旋钮没有电子 ID，装好后在这里手动选一下「旋钮」",
            Rect::new(r.x + 40.0, cy + 92.0, r.w - 80.0, 22.0),
            11.5,
            false,
            TEXT_DIM,
            Align::Center,
        );
    }

    fn draw_knob_body(&mut self, c: &Canvas, card: Rect) {
        self.draw_text(c, "旋钮", Rect::new(card.x + 20.0, card.y + 10.0, 140.0, 28.0), 14.5, true, TEXT, Align::Left);
        self.draw_text(c, "铭牌上的三个动作就是这三个槽，值来自第 1 层键表", Rect::new(card.x + 88.0, card.y + 14.0, 420.0, 22.0), 11.0, false, TEXT_SUB, Align::Left);

        // 实物外观：深色旋钮盘 + 指示缺口
        let kx = card.x + 96.0;
        let ky = card.y + 88.0;
        c.fill_circle(kx, ky, 46.0, Color::hex(0x2B3038));
        c.fill_circle(kx, ky, 38.0, Color::hex(0x1B1F25));
        c.fill_circle(kx, ky, 10.0, Color::hex(0x2B3038));
        let ang = -std::f32::consts::PI * 0.72;
        c.line(kx + ang.cos() * 14.0, ky + ang.sin() * 14.0, kx + ang.cos() * 34.0, ky + ang.sin() * 34.0, 4.0, Color::hex(0xD5D8DF));
        self.draw_text(c, "旋钮（选装）", Rect::new(kx - 60.0, card.bottom() - 26.0, 120.0, 20.0), 11.0, false, TEXT_SUB, Align::Center);

        // 三向动作槽
        let labels = ["按下", "顺时针转", "逆时针转"];
        let x = card.x + 200.0;
        let w = card.right() - 20.0 - x;
        for (i, name) in labels.iter().enumerate() {
            let r = Rect::new(x, card.y + 44.0 + i as f32 * 40.0, w, 34.0);
            let slot = 81 + i;
            let on = self.sel_slot == Some(slot);
            let hover = r.contains(self.mouse.0, self.mouse.1);
            c.fill_round_rect(r, 8.0, if on { ACCENT_SOFT } else if hover { Color::hex(0xF7F7F9) } else { Color::hex(0xFAFAFB) });
            c.stroke_round_rect(r, 8.0, if on { 1.4 } else { 1.0 }, if on { ACCENT } else { CARD_BORDER });
            self.draw_text(c, name, Rect::new(r.x + 14.0, r.y, 96.0, r.h), 11.5, false, TEXT_SUB, Align::Left);
            let code = self.draft[0][slot];
            self.draw_text(c, &keys::label(code), Rect::new(r.x + 112.0, r.y, r.w - 130.0, r.h), 13.0, on, if on { ACCENT_TEXT } else { TEXT }, Align::Left);
            if self.dirty_keys && code != self.keymap[0][slot] {
                c.fill_circle(r.right() - 14.0, r.y + r.h / 2.0, 3.5, ACCENT);
            }
            self.hits.push(Hit { rect: r, act: Act::OpenKnob(slot), cursor: 1 });
        }
    }

    fn paint_workshop_screen(&mut self, c: &Canvas, area: Rect) {
        // —— 4 个素材槽 ——
        let gap = 12.0;
        let cw = (area.w - gap * 3.0) / 4.0;
        for i in 0..4u8 {
            let r = Rect::new(area.x + i as f32 * (cw + gap), area.y, cw, 176.0);
            self.screen_slot_card(c, r, i + 1);
        }

        // —— 操作行 ——
        let mut y = area.y + 176.0 + 12.0;
        let mut x = area.x;
        let acts: [(&str, Act, bool); 5] = [
            ("上传 GIF", Act::ScreenUploadGif, false),
            ("上传 BIN", Act::ScreenUploadBin, false),
            ("录屏幕/窗口", Act::RecOpen, false),
            ("删除槽位", Act::ScreenRemove, true),
            ("重新读取", Act::ScreenRefresh, false),
        ];
        for (label, act, danger) in acts {
            let w = if label == "录屏幕/窗口" { 118.0 } else { 96.0 };
            let enabled = self.status.connected || self.demo;
            self.btn_enabled(
                c,
                Rect::new(x, y, w, 34.0),
                label,
                if danger { BtnKind::DangerSoft } else { BtnKind::Secondary },
                enabled,
                act,
            );
            x += w + 8.0;
        }
        let ver = match self.screen_ver {
            Some(v) => format!("屏幕固件 {}.{}", v[0], v[1]),
            None => "未检测到屏幕".to_string(),
        };
        self.draw_text(c, &ver, Rect::new(area.right() - 200.0, y, 200.0, 34.0), 11.5, false, TEXT_SUB, Align::Right);

        // —— 录制面板 or 状态卡 ——
        y += 46.0;
        let rest = Rect::new(area.x, y, area.w, (area.bottom() - y).max(80.0));
        if self.rec.open {
            self.draw_rec_panel(c, rest);
        } else {
            self.draw_screen_status(c, rest);
        }
    }

    fn screen_slot_card(&mut self, c: &Canvas, r: Rect, slot: u8) {
        let sel = self.screen_slot == slot;
        let hover = r.contains(self.mouse.0, self.mouse.1);
        let f = self.screen_slots[(slot - 1) as usize].clone();
        c.fill_round_rect(r, 10.0, if sel { Color::hex(0xF4FAFF) } else { Color::WHITE });
        c.stroke_round_rect(r, 10.0, if sel { 1.4 } else { 1.0 }, if sel { ACCENT } else { CARD_BORDER });

        let no = Rect::new(r.x + 12.0, r.y + 10.0, 30.0, 22.0);
        c.fill_round_rect(no, 6.0, if sel { ACCENT } else { Color::hex(0xF0F1F4) });
        self.draw_text(c, &format!("{slot}"), no, 11.5, true, if sel { Color::WHITE } else { TEXT_SUB }, Align::Center);

        let kind = f.as_ref().and_then(|v| v.ext).map(|e| e.as_str()).unwrap_or("空");
        self.draw_text(c, kind, Rect::new(r.x + 50.0, r.y + 10.0, r.w - 60.0, 22.0), 11.5, true, if f.is_some() { GOOD } else { TEXT_DIM }, Align::Left);

        // 预览块：屏幕上这个槽的样子（等比缩略）
        let pw = r.w - 24.0;
        let ph = (pw * 172.0 / 320.0).round();
        let pv = Rect::new(r.x + 12.0, r.y + 36.0, pw, ph.min(96.0));
        c.fill_round_rect(pv, 6.0, Color::hex(0x101216));
        match &f {
            Some(v) => {
                let (c1, c2) = match v.ext {
                    Some(ips::Ext::Gif) => (Color::hex(0x2B1B54), Color::hex(0x2F6F9E)),
                    _ => (Color::hex(0x1D2B26), Color::hex(0x2F6455)),
                };
                let steps = 28;
                let w = pv.w / steps as f32;
                for i in 0..steps {
                    let t = i as f32 / (steps - 1) as f32;
                    c.fill_rect(Rect::new(pv.x + i as f32 * w, pv.y, w + 0.6, pv.h), c1.mix(c2, t));
                }
                self.draw_text(c, v.ext.map(|e| e.as_str()).unwrap_or("?"), pv, 13.0, true, Color::hex(0xE6EAF0), Align::Center);
            }
            None => {
                self.draw_text(c, "空", pv, 13.0, false, Color::hex(0x4A4F58), Align::Center);
            }
        }
        let info = match &f {
            Some(v) => format!("{} · {}", fmt_bytes(v.size as u64), slot_hint(v)),
            None => if hover { "点这里选中，再上传素材".to_string() } else { "没有素材".to_string() },
        };
        let iy = pv.bottom() + 6.0;
        self.draw_text(c, &info, Rect::new(r.x + 12.0, iy, r.w - 24.0, 20.0), 10.5, false, if f.is_some() { TEXT_SUB } else { TEXT_DIM }, Align::Left);
        self.hits.push(Hit { rect: r, act: Act::ScreenSlot(slot), cursor: 1 });
    }

    fn draw_screen_status(&mut self, c: &Canvas, r: Rect) {
        self.draw_card(c, r);
        let mut y = r.y + 16.0;
        if let Some(job) = &self.screen_job {
            let label = format!("正在写槽位 {}：{}", job.slot, job.ext.as_str());
            self.draw_text(c, &label, Rect::new(r.x + 20.0, y, 400.0, 22.0), 12.5, true, TEXT, Align::Left);
            let pct = job.progress();
            self.draw_text(
                c,
                &format!("{} / {} 字节 · {:.0}%", job.done, job.data.len(), pct * 100.0),
                Rect::new(r.right() - 260.0, y, 240.0, 22.0),
                11.5,
                false,
                TEXT_SUB,
                Align::Right,
            );
            y += 28.0;
            let bar = Rect::new(r.x + 20.0, y, r.w - 40.0, 8.0);
            c.fill_round_rect(bar, 4.0, Color::hex(0xEDEEF2));
            if pct > 0.0 {
                c.fill_round_rect(Rect::new(bar.x, bar.y, bar.w * pct, bar.h), 4.0, ACCENT);
            }
            y += 22.0;
            self.draw_text(
                c,
                "整份素材按 232 字节分片写，每片等屏幕回确认；中途拔线会中止",
                Rect::new(r.x + 20.0, y, r.w - 40.0, 20.0),
                11.0,
                false,
                TEXT_SUB,
                Align::Left,
            );
            return;
        }
        if let Some((msg, ok)) = &self.screen_msg {
            let color = if *ok { GOOD } else { DANGER };
            c.fill_round_rect(Rect::new(r.x + 20.0, y, 6.0, 20.0), 3.0, color);
            self.draw_text(c, msg, Rect::new(r.x + 36.0, y, r.w - 60.0, 20.0), 12.0, true, color, Align::Left);
            y += 30.0;
        }
        if let Some(gif) = &self.rec.gif {
            self.draw_text(
                c,
                &format!("刚录好的 GIF 有 {}，点「上传 GIF」会直接把它写到槽位 {}", fmt_bytes(gif.len() as u64), self.screen_slot),
                Rect::new(r.x + 20.0, y, r.w - 40.0, 20.0),
                11.5,
                false,
                TEXT_SUB,
                Align::Left,
            );
            y += 28.0;
        }
        self.draw_text(c, "屏幕素材的规矩", Rect::new(r.x + 20.0, y, 200.0, 22.0), 12.0, true, TEXT, Align::Left);
        y += 24.0;
        for line in [
            "· 屏幕只认 320×172；BIN 必须正好 110080 字节（RGB565），GIF 不超过 5 MiB、500 帧",
            "· 4 个槽位轮流播放，屏幕上电就从第 1 个槽开始",
            "· 屏幕通道只能走 USB 有线，2.4G 无线状态下传不了",
            "· 素材写进去就存在屏幕自己的存储里，换到别的机器上照样播",
            "· 想直接录一段：点上面「录屏幕/窗口」，选窗口和帧率，录完点「传到选中槽」",
        ] {
            self.draw_text(c, line, Rect::new(r.x + 20.0, y, r.w - 40.0, 20.0), 11.0, false, TEXT_SUB, Align::Left);
            y += 20.0;
        }
        // 底部三列硬指标
        y += 16.0;
        c.line(r.x + 20.0, y, r.right() - 20.0, y, 1.0, Color::hex(0xEDEEF2));
        y += 16.0;
        let items = [
            ("画布", "320 × 172"),
            ("槽位", "4 个，轮流播放"),
            ("接口", "仅 USB 有线"),
            ("单份上限", "5 MiB / 500 帧"),
        ];
        let cw = (r.w - 40.0 - 36.0) / 4.0;
        for (i, (k, v)) in items.iter().enumerate() {
            let x = r.x + 20.0 + i as f32 * (cw + 12.0);
            self.draw_text(c, k, Rect::new(x, y, cw, 18.0), 10.5, false, TEXT_DIM, Align::Left);
            self.draw_text(c, v, Rect::new(x, y + 18.0, cw, 20.0), 12.5, true, TEXT, Align::Left);
        }
    }

    fn draw_rec_panel(&mut self, c: &Canvas, r: Rect) {
        self.draw_card(c, r);
        self.draw_text(c, "录成 GIF", Rect::new(r.x + 20.0, r.y + 10.0, 220.0, 28.0), 14.5, true, TEXT, Align::Left);
        self.draw_text(
            c,
            "录整个屏幕或某一个窗口，按 320×172 出帧，录完直接编码成 GIF 送进选中槽位",
            Rect::new(r.x + 108.0, r.y + 16.0, r.w - 140.0, 22.0),
            11.0,
            false,
            TEXT_SUB,
            Align::Left,
        );

        let mut y = r.y + 48.0;
        // 源
        self.draw_text(c, "画面来源", Rect::new(r.x + 20.0, y, 80.0, 32.0), 12.0, false, TEXT_SUB, Align::Left);
        let mut items: Vec<(String, Act)> = vec![("整个屏幕".to_string(), Act::RecSrc(0))];
        for (i, w) in self.rec.wins.iter().take(4).enumerate() {
            let mut t = w.title.clone();
            if t.chars().count() > 16 {
                t = t.chars().take(15).collect::<String>() + "…";
            }
            items.push((t, Act::RecSrc(i as u8 + 1)));
        }
        let seg_w = (r.w - 40.0 - 96.0).min(items.len() as f32 * 180.0);
        self.segments(c, Rect::new(r.x + 96.0, y, seg_w, 32.0), &items, self.rec.src as usize);
        self.btn(c, Rect::new(r.right() - 108.0, y, 88.0, 32.0), "刷新窗口", BtnKind::Secondary, Act::RecOpen);
        y += 42.0;

        // 帧率 / 时长
        self.draw_text(c, "帧率", Rect::new(r.x + 20.0, y, 80.0, 32.0), 12.0, false, TEXT_SUB, Align::Left);
        let fps: Vec<(String, Act)> = ["8 fps", "12 fps", "15 fps"].iter().enumerate().map(|(i, t)| (t.to_string(), Act::RecFps(i as u8))).collect();
        self.segments(c, Rect::new(r.x + 96.0, y, 252.0, 32.0), &fps, self.rec.fps as usize);
        self.draw_text(c, "时长", Rect::new(r.x + 368.0, y, 60.0, 32.0), 12.0, false, TEXT_SUB, Align::Left);
        let secs: Vec<(String, Act)> = ["3 秒", "5 秒", "8 秒"].iter().enumerate().map(|(i, t)| (t.to_string(), Act::RecSecs(i as u8))).collect();
        self.segments(c, Rect::new(r.x + 428.0, y, 252.0, 32.0), &secs, self.rec.secs as usize);
        y += 44.0;

        // 进度 / 结果
        let state_txt = if let Some(cd) = self.rec.countdown {
            format!("{:.0} 秒后开始录 {}", cd.ceil(), self.rec.src_name())
        } else if self.rec.gif.is_some() {
            format!("已生成 GIF：{}，共 {} 帧", fmt_bytes(self.rec.gif.as_ref().map(|g| g.len() as u64).unwrap_or(0)), self.rec.frames_done)
        } else if self.rec.err.is_some() {
            self.rec.err.clone().unwrap_or_default()
        } else if self.rec.frames_done > 0 {
            format!("正在录 {} · 已抓 {} 帧 · {:.1} 秒", self.rec.src_name(), self.rec.frames_done, self.rec.elapsed)
        } else {
            "选好来源和参数，点右下「开始录制」".to_string()
        };
        let color = if self.rec.err.is_some() { DANGER } else { TEXT_SUB };
        self.draw_text(c, &state_txt, Rect::new(r.x + 20.0, y, r.w - 200.0, 22.0), 11.5, false, color, Align::Left);
        let bar = Rect::new(r.x + 20.0, y + 26.0, r.w - 40.0, 8.0);
        c.fill_round_rect(bar, 4.0, Color::hex(0xEDEEF2));
        let total = self.rec.secs_value();
        let pct = (self.rec.elapsed / total).clamp(0.0, 1.0);
        if pct > 0.0 {
            let col = if self.rec.gif.is_some() { GOOD } else { ACCENT };
            c.fill_round_rect(Rect::new(bar.x, bar.y, bar.w * pct, bar.h), 4.0, col);
        }

        // 提示行（把下半截空间用起来）
        self.draw_text(
            c,
            "录制时保持目标窗口在最前面：被别的窗口挡住的部分会录成黑块；帧率和时长越大 GIF 越大，5 MiB 大约够 8 秒 12 fps",
            Rect::new(r.x + 20.0, bar.bottom() + 14.0, r.w - 40.0, 20.0),
            11.0,
            false,
            TEXT_DIM,
            Align::Left,
        );

        // 按钮：只有「传到选中槽」是主按钮
        let by = r.bottom() - 46.0;
        let recording = self.rec.countdown.is_some() || self.rec.frames_done > 0;
        if self.rec.gif.is_some() {
            self.btn(c, Rect::new(r.right() - 126.0, by, 126.0, 34.0), "传到选中槽", BtnKind::Primary, Act::ScreenUploadGif);
            self.btn(c, Rect::new(r.right() - 126.0 - 8.0 - 96.0, by, 96.0, 34.0), "重新录", BtnKind::Secondary, Act::RecStart);
            self.btn(c, Rect::new(r.right() - 126.0 - 8.0 - 96.0 - 8.0 - 76.0, by, 76.0, 34.0), "关闭", BtnKind::Secondary, Act::RecStop);
        } else if recording {
            self.btn(c, Rect::new(r.right() - 88.0, by, 88.0, 34.0), "停止", BtnKind::Danger, Act::RecStop);
            self.btn(c, Rect::new(r.right() - 88.0 - 8.0 - 96.0, by, 96.0, 34.0), "放弃", BtnKind::Secondary, Act::RecStop);
        } else {
            self.btn(c, Rect::new(r.right() - 96.0, by, 96.0, 34.0), "开始录制", BtnKind::Primary, Act::RecStart);
            self.btn(c, Rect::new(r.right() - 96.0 - 8.0 - 76.0, by, 76.0, 34.0), "关闭", BtnKind::Secondary, Act::RecStop);
        }
    }
}

/// 槽位里那份素材的一句说明
fn slot_hint(v: &ips::SlotFile) -> String {
    match v.ext {
        Some(ips::Ext::Bin) => "静态图".to_string(),
        Some(ips::Ext::Gif) => "动图".to_string(),
        None => "未知格式".to_string(),
    }
}

/// 字节数转人看的尺寸
fn fmt_bytes(n: u64) -> String {
    if n >= 1024 * 1024 {
        format!("{:.1} MB", n as f64 / (1024.0 * 1024.0))
    } else if n >= 1024 {
        format!("{:.0} KB", n as f64 / 1024.0)
    } else {
        format!("{n} B")
    }
}

// ———————————— 工坊：屏幕任务与录制推进 ————————————

impl Ui {
    /// 开始往选中槽位写一份素材
    fn start_upload(&mut self, ext: ips::Ext, data: Vec<u8>) {
        if self.demo {
            self.screen_msg = Some(("演示模式下不会真写屏幕；接上屏幕模块后再传".into(), false));
            return;
        }
        if self.screen_job.is_some() {
            self.screen_msg = Some(("上一份素材还在写，等它写完".into(), false));
            return;
        }
        if let Err(e) = ext.check_len(data.len()) {
            self.screen_msg = Some((e, false));
            return;
        }
        if self.status.wireless {
            self.screen_msg = Some(("屏幕只能走 USB 有线，2.4G 下传不了".into(), false));
            return;
        }
        if self.session.is_none() {
            self.screen_msg = Some(("键盘没连上，先插 USB 线".into(), false));
            return;
        }
        let crc = ips::crc16(&data);
        self.screen_msg = None;
        self.screen_job = Some(ScreenJob {
            slot: self.screen_slot,
            ext,
            data,
            crc,
            seq: 0,
            done: 0,
            phase: ScreenPhase::Begin,
        });
    }

    /// 推进屏幕任务一步（每个 tick 调一次），返回是否需要重绘
    fn tick_screen(&mut self) -> bool {
        let Some(mut job) = self.screen_job.take() else {
            return false;
        };
        let mut finished = false;
        let outcome: Result<(), String> = (|| {
            let arc = match self.session.clone() {
                Some(a) => a,
                None => return Err("键盘没连上，先插 USB 线".to_string()),
            };
            let mut sess = light_stream::lock_session(&arc);
            match job.phase {
                ScreenPhase::Begin => {
                    sess.ips_send(&ips::begin_req(job.slot, job.ext, job.data.len(), job.crc, true)?)?;
                    job.phase = ScreenPhase::WaitBegin;
                }
                ScreenPhase::WaitBegin => {
                    let a = sess.ips_ack()?;
                    if a.status == ips::status::WAIT {
                        // 还在准备，下一个 tick 再看
                    } else if a.is_ok() || a.status == ips::status::REPLACED {
                        job.phase = ScreenPhase::Data;
                    } else {
                        return Err(format!("屏幕拒绝写入：{}", a.text()));
                    }
                }
                ScreenPhase::Data => {
                    // 一个 tick 内连发几片，进度不走得太慢
                    for _ in 0..4 {
                        if job.done >= job.data.len() {
                            break;
                        }
                        let take = (job.data.len() - job.done).min(ips::CHUNK);
                        let f = ips::data_req(job.seq, &job.data[job.done..job.done + take])?;
                        sess.ips_send(&f)?;
                        if sess.ips_wait_value(ips::Op::Data as u8, Some(job.seq), 1500)?.is_ok() {
                            job.done += take;
                            job.seq = job.seq.wrapping_add(1);
                        } else {
                            let _ = sess.ips_send(&ips::control(ips::Op::Abort));
                            return Err(format!("第 {} 片屏幕没确认，已中止", job.seq));
                        }
                    }
                    if job.done >= job.data.len() {
                        job.phase = ScreenPhase::End;
                    }
                }
                ScreenPhase::End => {
                    sess.ips_send(&ips::end_req(job.crc))?;
                    job.phase = ScreenPhase::WaitEnd;
                }
                ScreenPhase::WaitEnd => {
                    let a = sess.ips_ack()?;
                    if a.status == ips::status::WAIT {
                        // 等屏幕校验整份素材
                    } else if a.is_ok() {
                        finished = true;
                    } else {
                        return Err(format!("收尾校验失败：{}", a.text()));
                    }
                }
            }
            Ok(())
        })();

        match outcome {
            Ok(()) => {
                if finished {
                    self.screen_msg = Some((
                        format!("槽位 {} 写入成功：{} {}", job.slot, job.ext.as_str(), fmt_bytes(job.data.len() as u64)),
                        true,
                    ));
                    self.rec.gif = None;
                    self.jobs.push_back(Job::ScreenList);
                } else {
                    self.screen_job = Some(job);
                }
            }
            Err(e) => {
                self.screen_msg = Some((e, false));
            }
        }
        true
    }

    /// 录制推进：倒计时 → 抓帧 → 到时长自动收尾
    fn tick_rec(&mut self) -> bool {
        if !self.rec.open {
            return false;
        }
        if let Some(cd) = self.rec.countdown {
            let left = cd - 0.12;
            if left <= 0.0 {
                self.rec.countdown = None;
                self.rec.elapsed = 0.0;
                self.rec.next_at = self.clock;
                self.rec.frames.clear();
                self.rec.frames_done = 0;
            } else {
                self.rec.countdown = Some(left);
            }
            return true;
        }
        if self.rec.gif.is_some() || self.rec.err.is_some() {
            return false;
        }
        let total = self.rec.secs_value();
        if self.rec.elapsed >= total {
            self.finish_rec();
            return true;
        }
        if self.clock >= self.rec.next_at {
            match crate::capture::grab_frame(self.rec.src_handle()) {
                Ok(f) => {
                    self.rec.frames.push(f);
                    self.rec.frames_done += 1;
                    let step = 1.0 / self.rec.fps_value() as f32;
                    self.rec.elapsed += step;
                    self.rec.next_at = self.clock + step;
                }
                Err(e) => {
                    self.rec.err = Some(e);
                    self.rec.frames.clear();
                }
            }
            return true;
        }
        false
    }

    /// 结束录制并编码 GIF
    fn finish_rec(&mut self) {
        self.rec.countdown = None;
        if self.rec.frames.is_empty() {
            self.rec.open = false;
            return;
        }
        let delay = (100u32 / self.rec.fps_value().max(1) as u32) as u16;
        let frames = std::mem::take(&mut self.rec.frames);
        self.rec.frames_done = frames.len();
        match crate::capture::encode_gif(&frames, delay.max(2)) {
            Ok(gif) => {
                let n = gif.len();
                self.rec.gif = Some(gif);
                self.rec.err = None;
                self.screen_msg = Some((format!("录好了：{}，点「上传 GIF」写进槽位 {}", fmt_bytes(n as u64), self.screen_slot), true));
            }
            Err(e) => self.rec.err = Some(e),
        }
    }

    /// 预览/演示用的屏幕数据
    fn load_demo_screen(&mut self) {
        self.screen_slots = [
            Some(ips::SlotFile { slot: Some(1), ext: Some(ips::Ext::Gif), size: 1_204_512, name: "S1.GIF".into() }),
            Some(ips::SlotFile { slot: Some(2), ext: Some(ips::Ext::Bin), size: ips::BIN_BYTES as u32, name: "S2.BIN".into() }),
            None,
            Some(ips::SlotFile { slot: Some(4), ext: Some(ips::Ext::Gif), size: 486_912, name: "S4.GIF".into() }),
        ];
        self.screen_ver = Some([1, 4]);
    }
}

/// 模块位的中文名（提示文案用）
fn module_label(m: Module) -> &'static str {
    match m {
        Module::None => "空着",
        Module::Knob => "旋钮",
        Module::Screen => "IPS 屏幕",
        Module::Matrix => "矩阵屏",
    }
}
