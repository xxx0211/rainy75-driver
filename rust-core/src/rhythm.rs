//! PC-side real-time lighting engine ("高级灯光 · 音乐律动").
//!
//! Audio frames come from WASAPI loopback analysis (`audio.rs`), are rendered
//! into 82 key-light colours, and the resulting 82×RGB565 frame (164 bytes) is
//! streamed to the keyboard's realtime lighting register (0x3F) at ~30 fps.

use crate::audio::{AudioFrame, BANDS, WAVE};
use crate::layout::{KEYS, LIGHTS};

pub const MODES: [&str; 6] = ["中央扩散", "波形", "声波", "心跳", "S 形跳动", "节拍柱"];
pub const THEMES: [&str; 10] = [
    "霓虹青", "霓虹紫", "霓虹绿", "霓虹橙", "霓虹蓝",
    "霓虹粉", "霓虹黄", "彩虹", "电弧白", "火焰",
];

/// Official theme tricolours (left, middle, right).
const THEME_RGB: [[[f32; 3]; 3]; 10] = [
    [[0.0, 1.0, 1.0], [0.0, 1.0, 0.5], [0.0, 0.5, 1.0]],       // 霓虹青
    [[0.5, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, 0.5]],       // 霓虹紫
    [[0.0, 1.0, 0.0], [0.5, 1.0, 0.0], [1.0, 1.0, 0.0]],       // 霓虹绿
    [[1.0, 0.5, 0.0], [1.0, 0.25, 0.0], [1.0, 0.0, 0.0]],      // 霓虹橙
    [[0.0, 0.5, 1.0], [0.0, 0.25, 1.0], [0.5, 0.0, 1.0]],      // 霓虹蓝
    [[1.0, 0.0, 0.5], [1.0, 0.0, 1.0], [0.5, 0.0, 1.0]],       // 霓虹粉
    [[1.0, 1.0, 0.0], [1.0, 0.5, 0.0], [1.0, 0.0, 0.0]],       // 霓虹黄
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],       // 彩虹 (special-cased)
    [[0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [0.0, 0.5, 1.0]],       // 电弧白
    [[1.0, 0.0, 0.0], [1.0, 0.5, 0.0], [1.0, 1.0, 0.0]],       // 火焰
];

#[derive(Clone, Copy)]
pub struct RhythmConfig {
    pub mode: usize,
    pub theme: usize,
    /// Sensitivity in percent (0..=200).
    pub low_amp: u16,
    pub mid_amp: u16,
    pub high_amp: u16,
    /// Overall brightness percent (0..=100).
    pub brightness: u8,
    /// Trail smoothing percent (0..=100).
    pub smoothness: u8,
}

impl Default for RhythmConfig {
    fn default() -> Self {
        RhythmConfig {
            mode: 0,
            theme: 0,
            low_amp: 100,
            mid_amp: 100,
            high_amp: 100,
            brightness: 80,
            smoothness: 100,
        }
    }
}

struct KeyPos {
    light: usize,
    nx: f32,
    ny: f32,
    col: usize,
}

fn key_positions() -> Vec<KeyPos> {
    KEYS.iter()
        .map(|k| {
            let nx = ((k.x + k.w * 0.5) / 16.0).clamp(0.0, 1.0);
            // Rows sit at y = 0, 1.25, 2.25 ... 5.25 and span 6.25u vertically.
            let ny = ((k.y + k.h * 0.5) / 6.25).clamp(0.0, 1.0);
            KeyPos {
                light: k.light as usize,
                nx,
                ny,
                col: ((nx * 15.0).round() as usize).min(15),
            }
        })
        .collect()
}

fn theme_color(theme: usize, x: f32) -> [f32; 3] {
    let x = x.clamp(0.0, 1.0);
    if theme == 7 {
        // Rainbow theme: a true spectrum sweep across the board.
        let (r, g, b) = crate::proto::hsv_to_rgb((x * 255.0).round() as u8, 230, 255);
        return [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0];
    }
    let stops = THEME_RGB[theme.min(THEME_RGB.len() - 1)];
    if x < 0.5 {
        let t = x * 2.0;
        [
            stops[0][0] + (stops[1][0] - stops[0][0]) * t,
            stops[0][1] + (stops[1][1] - stops[0][1]) * t,
            stops[0][2] + (stops[1][2] - stops[0][2]) * t,
        ]
    } else {
        let t = (x - 0.5) * 2.0;
        [
            stops[1][0] + (stops[2][0] - stops[1][0]) * t,
            stops[1][1] + (stops[2][1] - stops[1][1]) * t,
            stops[1][2] + (stops[2][2] - stops[1][2]) * t,
        ]
    }
}

fn follow(cur: f32, target: f32, attack: f32, release: f32) -> f32 {
    let k = if target > cur { attack } else { release };
    cur + (target - cur) * k
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub struct RhythmEngine {
    pub cfg: RhythmConfig,
    pub active: bool,
    pub frame: [[u8; 3]; LIGHTS],
    keys: Vec<KeyPos>,
    s_low: f32,
    s_mid: f32,
    s_high: f32,
    s_energy: f32,
    s_beat: f32,
    bands: [f32; BANDS],
    wave: [f32; WAVE],
    cols: [f32; 16],
    peaks: [f32; 16],
    expand: f32,
    phase: f32,
    head: f32,
    hb_phase: f32,
    time: f32,
}

impl RhythmEngine {
    pub fn new() -> RhythmEngine {
        RhythmEngine {
            cfg: RhythmConfig::default(),
            active: false,
            frame: [[0u8; 3]; LIGHTS],
            keys: key_positions(),
            s_low: 0.0,
            s_mid: 0.0,
            s_high: 0.0,
            s_energy: 0.0,
            s_beat: 0.0,
            bands: [0.0; BANDS],
            wave: [0.0; WAVE],
            cols: [0.0; 16],
            peaks: [0.0; 16],
            expand: 0.0,
            phase: 0.0,
            head: 0.0,
            hb_phase: 0.0,
            time: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.frame = [[0u8; 3]; LIGHTS];
        self.s_low = 0.0;
        self.s_mid = 0.0;
        self.s_high = 0.0;
        self.s_energy = 0.0;
        self.s_beat = 0.0;
        self.bands = [0.0; BANDS];
        self.wave = [0.0; WAVE];
        self.cols = [0.0; 16];
        self.peaks = [0.0; 16];
        self.expand = 0.0;
        self.phase = 0.0;
        self.head = 0.0;
        self.hb_phase = 0.0;
        self.time = 0.0;
    }

    fn waveform_levels(&self, dt: f32) -> [f32; 16] {
        let mut out = [0.0f32; 16];
        let release = 0.08 + (self.cfg.smoothness as f32 / 100.0) * 0.32;
        let k_rel = 1.0 - (-dt / release).exp();
        let k_atk = 1.0 - (-dt / 0.025).exp();
        for c in 0..16 {
            let b0 = self.bands[(c * 2).min(BANDS - 1)];
            let b1 = self.bands[(c * 2 + 1).min(BANDS - 1)];
            let w = (self.wave[(c * 2).min(WAVE - 1)].abs() + self.wave[(c * 2 + 1).min(WAVE - 1)].abs()) * 0.5;
            // low bands lean on the low/mid sensitivities, high bands on high/mid
            let band_gain = if c < 5 {
                self.cfg.low_amp as f32 / 100.0 * 0.65 + self.cfg.mid_amp as f32 / 100.0 * 0.35
            } else if c < 11 {
                self.cfg.mid_amp as f32 / 100.0 * 0.75 + self.cfg.high_amp as f32 / 100.0 * 0.25
            } else {
                self.cfg.high_amp as f32 / 100.0
            };
            let wave_gain = self.cfg.mid_amp as f32 / 100.0;
            let target = ((b0 + b1) * 0.5 * band_gain * 1.05 + w * wave_gain * 0.95 + self.s_energy * 0.08)
                .clamp(0.0, 1.0);
            out[c] = follow(self.cols[c], target, k_atk, k_rel);
        }
        out
    }

    fn push_bar(&self, out: &mut [[u8; 3]; LIGHTS], k: &KeyPos, rgb: [f32; 3], gain: f32) {
        if k.light >= LIGHTS {
            return;
        }
        let r = (rgb[0].clamp(0.0, 1.0) * gain * 255.0).round() as u8;
        let g = (rgb[1].clamp(0.0, 1.0) * gain * 255.0).round() as u8;
        let b = (rgb[2].clamp(0.0, 1.0) * gain * 255.0).round() as u8;
        out[k.light] = [r, g, b];
    }

    /// Advances the engine by `dt` seconds and returns the new 82-light RGB frame.
    pub fn update(&mut self, a: &AudioFrame, dt: f32) -> [[u8; 3]; LIGHTS] {
        let dt = dt.clamp(0.001, 0.08);
        let smooth = self.cfg.smoothness as f32 / 100.0;
        let rel_tau = 0.055 + smooth * 0.34;
        let k_atk = 1.0 - (-dt / 0.022).exp();
        let k_rel = 1.0 - (-dt / rel_tau).exp();
        let low_gain = self.cfg.low_amp as f32 / 100.0;
        let mid_gain = self.cfg.mid_amp as f32 / 100.0;
        let high_gain = self.cfg.high_amp as f32 / 100.0;

        self.s_low = follow(self.s_low, (a.low * low_gain).min(1.5), k_atk, k_rel);
        self.s_mid = follow(self.s_mid, (a.mid * mid_gain).min(1.5), k_atk, k_rel);
        self.s_high = follow(self.s_high, (a.high * high_gain).min(1.5), k_atk, k_rel);
        self.s_energy = follow(self.s_energy, (a.energy * (low_gain + mid_gain + high_gain) / 3.0).min(1.5), k_atk, k_rel);
        self.s_beat = follow(self.s_beat, a.beat.clamp(0.0, 1.0), 1.0 - (-dt / 0.012).exp(), k_rel);
        for i in 0..BANDS {
            let g = if i < 8 { low_gain * 0.6 + mid_gain * 0.4 } else if i < 22 { mid_gain } else { high_gain };
            self.bands[i] = follow(self.bands[i], (a.bands[i] * g).clamp(0.0, 1.2), k_atk, k_rel);
        }
        for i in 0..WAVE {
            self.wave[i] = follow(self.wave[i], a.wave[i].clamp(-1.0, 1.0), k_atk, k_rel);
        }
        self.time += dt;
        let gain = self.cfg.brightness as f32 / 100.0;
        let mut out = [[0u8; 3]; LIGHTS];
        let mode = self.cfg.mode.min(MODES.len() - 1);

        // Column envelope shared by 波形 / 节拍柱.
        let levels = self.waveform_levels(dt);
        for i in 0..16 {
            // Peak-hold indicators for the equaliser mode.
            if levels[i] > self.peaks[i] {
                self.peaks[i] = levels[i];
            } else {
                self.peaks[i] = (self.peaks[i] - dt * 0.55).max(levels[i]);
            }
        }
        self.cols = levels;

        match mode {
            // ---------------------------------------------------- 中央扩散
            0 => {
                let drive = (self.s_low * 1.15 + self.s_beat * 0.55).min(1.8);
                if self.expand <= 0.001 && drive > 0.06 {
                    self.expand = 0.14;
                }
                if self.expand > 0.0 {
                    self.expand += dt * (0.65 + 2.1 * drive + self.s_energy * 0.4);
                    if self.expand > 1.32 {
                        self.expand = if drive > 0.10 { 0.14 } else { 0.0 };
                    }
                }
                let lit = 0.34 + 0.66 * (self.s_energy * 0.8 + self.s_beat * 0.6).min(1.0);
                for k in &self.keys {
                    let dx = (k.nx - 0.5) * 2.15;
                    let dy = (k.ny - 0.50) * 1.0;
                    let d = (dx * dx + dy * dy).sqrt();
                    if self.expand > 0.02 && d < self.expand {
                        let q = 1.0 - (d / self.expand).powi(2);
                        let rim = (-(d - self.expand) * (d - self.expand) * 42.0).exp();
                        let inten = (q * 0.72 + rim * 0.72) * lit;
                        if inten > 0.012 {
                            let col = theme_color(self.cfg.theme, k.nx);
                            self.push_bar(&mut out, k, col, (inten * 1.32 * (0.72 + 0.28 * drive.min(1.0))).min(1.0) * gain);
                        }
                    }
                }
            }
            // ---------------------------------------------------- 波形
            1 => {
                for k in &self.keys {
                    let lvl = self.cols[k.col];
                    let bottom = 1.0 - k.ny;
                    if lvl > 0.035 && bottom <= lvl + 0.03 {
                        let depth = (lvl - bottom).max(0.0);
                        let mut inten = (0.34 + 0.66 * (1.0 - depth * 1.2).max(0.25)) * (0.45 + 0.55 * self.s_energy.min(1.0));
                        if bottom > lvl - 0.16 {
                            inten = inten.max(0.85); // bright crest
                        }
                        let col = theme_color(self.cfg.theme, k.nx);
                        self.push_bar(&mut out, k, col, inten.clamp(0.0, 1.0) * gain);
                    }
                }
            }
            // ---------------------------------------------------- 声波
            2 => {
                let speed = 0.35 + 1.35 * (self.s_energy + 0.15).min(1.3);
                self.phase = (self.phase + dt * speed).fract();
                let r1 = 0.06 + self.phase * 1.12;
                let r2 = 0.06 + ((self.phase + 0.5).fract()) * 1.12;
                let drive = (0.16 + 1.05 * self.s_mid.min(1.2) + 0.35 * self.s_high.min(1.0)).min(1.4);
                for k in &self.keys {
                    let dx = (k.nx - 0.5) * 2.15;
                    let dy = (k.ny - 0.50) * 1.0;
                    let d = (dx * dx + dy * dy).sqrt();
                    let ring1 = (-(d - r1) * (d - r1) * 44.0).exp();
                    let ring2 = (-(d - r2) * (d - r2) * 44.0).exp() * 0.72;
                    let core = (-d * d * 14.0).exp() * (0.35 + 0.65 * self.s_beat);
                    let inten = ((ring1 + ring2) * (0.45 + 0.55 * self.s_energy.min(1.0)) + core * 0.55) * drive;
                    if inten > 0.012 {
                        let col = theme_color(self.cfg.theme, k.nx);
                        self.push_bar(&mut out, k, col, (inten * 1.25).min(1.0) * gain);
                    }
                }
            }
            // ---------------------------------------------------- 心跳
            3 => {
                self.hb_phase = (self.hb_phase + dt * (1.25 + self.s_energy * 0.55)).fract();
                let t = self.hb_phase;
                let g1 = (-((t - 0.10) / 0.055).powi(2)).exp();
                let g2 = (-((t - 0.28) / 0.075).powi(2)).exp() * 0.65;
                let env = (g1 + g2).min(1.0);
                let base = 0.26 + 0.74 * env;
                let drive = (0.52 + 0.48 * self.s_low.min(1.0)) * (0.68 + 0.32 * self.s_beat.min(1.0));
                for k in &self.keys {
                    let dx = (k.nx - 0.5) * 1.5;
                    let dy = (k.ny - 0.5) * 0.95;
                    let d = (dx * dx + dy * dy).sqrt().min(1.0);
                    let fall = 1.0 - 0.55 * d;
                    let inten = (base * fall * drive).clamp(0.0, 1.0);
                    if inten > 0.02 {
                        let col = theme_color(self.cfg.theme, k.nx);
                        self.push_bar(&mut out, k, col, inten * gain);
                    }
                }
            }
            // ---------------------------------------------------- S 形跳动
            4 => {
                self.head = (self.head + dt * (0.25 + 0.45 * self.s_mid.min(1.2))).fract();
                let amp_scale = 0.45 + 0.55 * self.s_mid.min(1.2);
                let drive = (0.24 + 0.95 * self.s_mid.min(1.25) + 0.35 * self.s_high.min(1.0)).min(1.5);
                for k in &self.keys {
                    let y0 = 0.5
                        + (k.nx * 12.56 - self.time * 2.35).sin() * 0.23 * amp_scale
                        + (k.nx * 6.283 + self.time * 1.3).sin() * 0.11 * amp_scale;
                    let wi = ((k.nx * (WAVE - 1) as f32).round() as usize).min(WAVE - 1);
                    let ly = y0 + self.wave[wi] * 0.13;
                    let dist = (k.ny - ly).abs();
                    let glow = (-(dist * dist) * 150.0).exp();
                    let head_d = (k.nx - self.head).powi(2);
                    let head_boost = (-head_d * 36.0).exp() * 0.55;
                    let inten = glow * drive * (0.72 + head_boost);
                    if inten > 0.015 {
                        let col = theme_color(self.cfg.theme, k.nx);
                        self.push_bar(&mut out, k, col, inten.min(1.0) * gain);
                    }
                }
            }
            // ---------------------------------------------------- 节拍柱
            _ => {
                for k in &self.keys {
                    let lvl = self.cols[k.col];
                    let peak = self.peaks[k.col];
                    let bottom = 1.0 - k.ny;
                    if lvl > 0.03 && bottom <= lvl + 0.025 {
                        let depth = (lvl - bottom).max(0.0);
                        let mut inten = 0.40 + 0.60 * (1.0 - depth * 1.05).max(0.25);
                        // falling peak cap
                        if (bottom - peak).abs() < 0.11 && peak > 0.06 {
                            inten = 1.0;
                            let white = 0.55;
                            let col = theme_color(self.cfg.theme, k.nx);
                            let tip = [
                                col[0] + (1.0 - col[0]) * white,
                                col[1] + (1.0 - col[1]) * white,
                                col[2] + (1.0 - col[2]) * white,
                            ];
                            self.push_bar(&mut out, k, tip, inten * gain);
                            continue;
                        }
                        let col = theme_color(self.cfg.theme, k.nx);
                        self.push_bar(&mut out, k, col, inten.clamp(0.0, 1.0) * gain);
                    }
                }
            }
        }

        let _ = smoothstep;
        self.frame = out;
        out
    }
}

/// 82 lights → 164-byte RGB565 little-endian frame (official realtime layout).
pub fn encode_rgb565(frame: &[[u8; 3]; LIGHTS]) -> [u8; 164] {
    let mut out = [0u8; 164];
    for (i, c) in frame.iter().enumerate() {
        let r = (c[0] as u16) >> 3;
        let g = (c[1] as u16) >> 2;
        let b = (c[2] as u16) >> 3;
        let v = (r << 11) | (g << 5) | b;
        let b = v.to_le_bytes();
        out[i * 2] = b[0];
        out[i * 2 + 1] = b[1];
    }
    out
}
