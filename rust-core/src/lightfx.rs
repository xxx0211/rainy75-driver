//! 演示模式下的灯效近似模拟。
//! 实机预览直接回读设备 0x3F 实时帧；这里仅在无硬件演示时给 34 个固件灯效
//! 提供与所选模式、颜色、亮度、速度、方向联动的可视化近似。

use crate::layout::{KEYS, LIGHTS};
use crate::proto::{self, LightMode};

const TAU: f32 = std::f32::consts::TAU;

#[derive(Clone, Copy)]
struct P {
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    r: f32,
    theta: f32,
    light: usize,
    index: f32,
}

fn pos(k: &crate::layout::KeyDef) -> P {
    let x = (k.x + k.w * 0.5) / 16.0;
    let y = (k.y + k.h * 0.5) / 6.25;
    let dx = (x - 0.5) * 1.9;
    let dy = (y - 0.5) * 1.05;
    P {
        x,
        y,
        dx,
        dy,
        r: (dx * dx + dy * dy).sqrt() / 0.62,
        theta: dy.atan2(dx),
        light: k.light as usize,
        index: k.index as f32,
    }
}

fn hsv_f(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = h.rem_euclid(255.0) / 255.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let h6 = h * 6.0;
    let i = h6.floor() as i32;
    let f = h6 - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match i.rem_euclid(6) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

fn hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(747796405).wrapping_add(2891336453);
    x = (x ^ (x >> 15)).wrapping_mul(2246822519);
    x = (x ^ (x >> 13)).wrapping_mul(3266489917);
    (((x ^ (x >> 16)) & 0x00FF_FFFF) as f32) / 16_777_215.0
}

fn hash2(a: u32, b: u32) -> f32 {
    hash(a.wrapping_mul(374_761_393).wrapping_add(b.wrapping_mul(668_265_263)).wrapping_add(0x9E37_79B9))
}

struct Ctx<'a> {
    l: &'a LightMode,
    t: f32,
    /// 速度归一化后的相位推进（约 0.3x..2.0x）。
    ph: f32,
    dir: f32,
    sat: f32,
    multi: bool,
    bright: f32,
    base: [f32; 3],
}

impl Ctx<'_> {
    fn c(&self, k: &P, intensity: f32) -> [f32; 3] {
        let v = (intensity * self.bright).clamp(0.0, 1.0);
        let h = if self.multi && self.l.mode <= 7 {
            (k.x * 180.0 + k.y * 90.0 + self.ph * 30.0).rem_euclid(255.0)
        } else {
            self.l.h as f32
        };
        hsv_f(h, self.sat, v)
    }
    fn c_at(&self, hue: f32, k: &P, intensity: f32) -> [f32; 3] {
        hsv_f(hue, self.sat, (intensity * self.bright).clamp(0.0, 1.0))
    }
    fn along(&self, k: &P) -> f32 {
        if self.l.direction == 0 { k.x } else { 1.0 - k.x }
    }
    fn vert(&self, k: &P) -> f32 {
        if self.l.direction == 0 { k.y } else { 1.0 - k.y }
    }
}

fn add(out: &mut [[f32; 3]; LIGHTS], i: usize, rgb: [f32; 3]) {
    if i >= LIGHTS {
        return;
    }
    for c in 0..3 {
        out[i][c] = (out[i][c] + rgb[c]).min(1.0);
    }
}

fn max_into(out: &mut [[f32; 3]; LIGHTS], i: usize, rgb: [f32; 3]) {
    if i >= LIGHTS {
        return;
    }
    for c in 0..3 {
        if rgb[c] > out[i][c] {
            out[i][c] = rgb[c];
        }
    }
}

fn src_hash(k: &P, salt: u32) -> f32 {
    hash2(k_index(k), salt)
}

fn k_index(k: &P) -> u32 {
    k.index as u32 + 1
}

/// 模拟中用于“按键被按下”的点亮源：固定一批键位作为周期性敲击点。
struct Tap {
    x: f32,
    y: f32,
    light: usize,
    seed: f32,
    prog: f32,
    env: f32,
}

fn taps(ph: f32, density: f32, period: f32, salt: u32) -> Vec<Tap> {
    let mut out = Vec::new();
    for (n, kd) in KEYS.iter().enumerate() {
        let h = hash2(n as u32 + 1, salt);
        if h >= density {
            continue;
        }
        let k = pos(kd);
        let phase = hash2(n as u32 + 3, salt + 11);
        let cyc = (ph / period + phase).fract();
        if cyc < 0.62 {
            let prog = cyc / 0.62;
            let env = (1.0 - prog).powf(1.35) * (0.35 + 0.65 * (prog * 12.0).min(1.0));
            out.push(Tap { x: k.x, y: k.y, light: k.light, seed: hash2(n as u32 + 7, salt + 23), prog, env });
        }
    }
    out
}

fn dist(a: &P, t: &Tap) -> f32 {
    let dx = (a.x - t.x) * 1.9;
    let dy = (a.y - t.y) * 1.05;
    (dx * dx + dy * dy).sqrt()
}

pub fn simulate(l: &LightMode, t: f32) -> [[u8; 3]; LIGHTS] {
    let mut acc = [[0.0f32; 3]; LIGHTS];
    if !l.enabled {
        return [[0u8; 3]; LIGHTS];
    }
    let sp = 0.35 + (l.speed as f32 / 255.0) * 1.65;
    let ph = t * sp;
    let sat = l.s as f32 / 255.0;
    let bright = l.v as f32 / 240.0;
    let dir = if l.direction == 0 { 1.0 } else { -1.0 };
    let base = hsv_f(l.h as f32, sat, 1.0);
    let cx = Ctx { l, t, ph, dir, sat, multi: l.color_mode != 0, bright, base };
    let mode = l.mode;

    match mode {
        // ---------- 单色系 ----------
        1 => {
            let pulse = 0.18 + 0.82 * (0.5 + 0.5 * (TAU * ph * 0.5).sin()).powf(1.4);
            for kd in KEYS.iter() {
                let k = pos(kd);
                let col = if cx.multi { cx.c(&k, pulse) } else { [base[0] * pulse, base[1] * pulse, base[2] * pulse] };
                max_into(&mut acc, k.light, [col[0]*bright, col[1]*bright, col[2]*bright]);
            }
        }
        2 | 3 => {
            let dark = mode == 3;
            for kd in KEYS.iter() {
                let k = pos(kd);
                let w = 0.5 + 0.5 * (TAU * (cx.along(&k) * 1.25 - ph * 0.9)).sin();
                let inten = if dark { w.powf(4.0) } else { 0.42 + 0.58 * w * w };
                let col = cx.c(&k, 1.0);
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        4 | 5 => {
            let dark = mode == 5;
            for kd in KEYS.iter() {
                let k = pos(kd);
                let blades = 0.5 + 0.5 * (3.0 * k.theta - ph * 2.6).cos();
                let inten = if dark { blades.powf(3.0) } else { 0.34 + 0.66 * blades };
                let col = cx.c(&k, 1.0);
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        6 | 7 => {
            let dark = mode == 7;
            for kd in KEYS.iter() {
                let k = pos(kd);
                let arm = 0.5 + 0.5 * (TAU * (k.r * 1.7 - ph * 0.55) + k.theta * 2.0).cos();
                let inten = if dark { arm.powf(3.0) } else { 0.3 + 0.7 * arm };
                let col = cx.c(&k, 1.0);
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        // ---------- 彩虹系 ----------
        8 => {
            let hue = (l.h as f32 + ph * 65.0).rem_euclid(255.0);
            for kd in KEYS.iter() {
                let k = pos(kd);
                let col = if cx.multi { hsv_f(k.x * 210.0 + ph * 45.0, cx.sat, 1.0) } else { hsv_f(hue, sat, 1.0) };
                max_into(&mut acc, k.light, [col[0]*bright, col[1]*bright, col[2]*bright]);
            }
        }
        9 => {
            for kd in KEYS.iter() {
                let k = pos(kd);
                let hue = cx.along(&k) * 235.0 - dir * ph * 55.0;
                let col = hsv_f(hue, cx.sat, 1.0);
                max_into(&mut acc, k.light, [col[0]*bright, col[1]*bright, col[2]*bright]);
            }
        }
        10 => {
            for kd in KEYS.iter() {
                let k = pos(kd);
                let hue = cx.vert(&k) * 245.0 + dir * ph * 45.0;
                let col = hsv_f(hue, cx.sat, 1.0);
                max_into(&mut acc, k.light, [col[0]*bright, col[1]*bright, col[2]*bright]);
            }
        }
        11 => {
            for kd in KEYS.iter() {
                let k = pos(kd);
                let u = cx.along(&k) * 2.4 + (k.y - 0.5).abs() * 1.1 - dir * ph * 0.75;
                let band = (1.0 - u.rem_euclid(1.0)).powf(7.0);
                let inten = (0.06 + 0.94 * band).min(1.0);
                let col = if cx.multi { hsv_f(u * 150.0 + ph * 30.0, cx.sat, 1.0) } else { cx.c(&k, 1.0) };
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        12 => {
            let cyc = (ph * 0.35).fract();
            let target = 1.0 - cyc;
            for kd in KEYS.iter() {
                let k = pos(kd);
                let d = (k.r - target).abs();
                let inten = (0.12 + 0.95 * (-(d * 7.5).powi(2)).exp()).min(1.0);
                let col = hsv_f(k.r * 230.0 + ph * 25.0, cx.sat, 1.0);
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        13 => {
            let p = (ph * 0.42).fract();
            let x1 = p * 0.96;
            let x2 = 1.0 - p * 0.96;
            for kd in KEYS.iter() {
                let k = pos(kd);
                let w = (-( (k.x - x1) * 8.0).powi(2)).exp() + (-((k.x - x2) * 8.0).powi(2)).exp() + 0.08;
                let inten = (w * (1.0 - p * 0.45)).min(1.0);
                let col = hsv_f(k.x * 235.0 + p * 40.0, cx.sat, 1.0);
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        14 => {
            for kd in KEYS.iter() {
                let k = pos(kd);
                let blades = 0.5 + 0.5 * (3.0 * k.theta - ph * 3.0).cos();
                let inten = 0.22 + 0.78 * blades;
                let col = hsv_f(k.theta / TAU * 255.0 + ph * 45.0 + blades * 40.0, cx.sat, 1.0);
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        15 => {
            for kd in KEYS.iter() {
                let k = pos(kd);
                let arm = 0.5 + 0.5 * (TAU * (k.r * 2.0 - ph * 0.7) + k.theta * 1.5).cos();
                let inten = 0.2 + 0.8 * arm;
                let col = hsv_f(k.r * 190.0 - k.theta / TAU * 90.0 + ph * 50.0, cx.sat, 1.0);
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        16 => {
            for kd in KEYS.iter() {
                let k = pos(kd);
                let right = k.x >= 0.5;
                let (lx, ly) = if right { (k.x - 0.72, k.y - 0.5) } else { (k.x - 0.28, k.y - 0.5) };
                let th = (ly * 1.05).atan2(lx * 1.9);
                let spin = if right { 1.0 } else { -1.0 };
                let blades = 0.5 + 0.5 * (3.0 * th - spin * ph * 2.8).cos();
                let inten = 0.25 + 0.75 * blades;
                let col = hsv_f(th / TAU * 255.0 + (if right { 110.0 } else { 0.0 }) + ph * 25.0, cx.sat, 1.0);
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        17 => {
            let p1 = (ph * 0.42).fract();
            let p2 = 1.0 - p1;
            for kd in KEYS.iter() {
                let k = pos(kd);
                let w = (-((k.r - p1) * 7.0).powi(2)).exp() + 0.85 * (-((k.r - p2) * 7.0).powi(2)).exp() + 0.04;
                let inten = w.min(1.0);
                let col = hsv_f(k.r * 200.0 + ph * 30.0 + (k.theta * 30.0), cx.sat, 1.0);
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        // ---------- 灵动系 ----------
        18 | 19 => {
            let dens = if mode == 18 { 0.34 } else { 0.58 };
            let rate = if mode == 18 { 0.42 } else { 0.75 };
            for (n, kd) in KEYS.iter().enumerate() {
                let n = n as u32;
                if hash2(n, 31) > dens {
                    continue;
                }
                let k = pos(kd);
                let off = hash2(n, 47);
                let cyc = (ph * rate + off).fract();
                let env = (1.0 - cyc).powf(if mode == 18 { 1.8 } else { 1.2 });
                let bucket = ((ph * rate + off).floor() as u32).wrapping_mul(2654435761) ^ n;
                let hue = hash(bucket.wrapping_add(17)) * 255.0;
                let s = sat;
                let col = hsv_f(hue, s, 1.0);
                let inten = env * if mode == 18 { 0.9 } else { 0.55 + 0.45 * hash2(bucket, 3) } * if mode == 18 { 0.45 + 0.55 * (cyc / 0.35).min(1.0) } else { 1.0 };
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        20 => {
            let swing = (ph * 1.3).sin();
            for kd in KEYS.iter() {
                let k = pos(kd);
                let hue = l.h as f32 + swing * 68.0 + (k.x - 0.5) * 140.0;
                let col = hsv_f(hue, cx.sat, 1.0);
                max_into(&mut acc, k.light, [col[0]*bright, col[1]*bright, col[2]*bright]);
            }
        }
        21 => {
            for kd in KEYS.iter() {
                let k = pos(kd);
                let w = 0.5 + 0.5 * (TAU * (cx.along(&k) * 1.35 - dir * ph * 0.55)).sin();
                let hue = l.h as f32 + cx.along(&k) * 120.0 + w * 90.0 * dir.signum();
                let col = hsv_f(hue, cx.sat, 1.0);
                let inten = 0.28 + 0.72 * w;
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        22 => {
            let fast = ph * 2.6;
            for (n, kd) in KEYS.iter().enumerate() {
                let n = n as u32;
                let off = hash2(n, 71);
                let tick = (fast + off * 3.0) as u32;
                let pick = hash2(n.wrapping_add(tick.wrapping_mul(97)), 13);
                if pick > 0.22 {
                    continue;
                }
                let k = pos(kd);
                let hue = hash2(tick.wrapping_add(n.wrapping_mul(13)), 91) * 255.0;
                let col = hsv_f(hue, cx.sat, 1.0);
                let inten = 0.65 + 0.35 * hash2(n, tick);
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        23 => {
            let phase = (ph * 0.55).fract();
            for kd in KEYS.iter() {
                let k = pos(kd);
                let seq = if l.direction == 0 { k.index / 80.0 } else { 1.0 - k.index / 80.0 };
                let mut d = (seq - phase).abs();
                if d > 0.5 { d = 1.0 - d; }
                let inten = (0.05 + 0.95 * (-(d * 17.0).powi(2)).exp()).min(1.0);
                let col = if cx.multi { hsv_f(seq * 240.0 + ph * 25.0, cx.sat, 1.0) } else { cx.c(&k, 1.0) };
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        24 => {
            let cyc = (ph * 0.42).fract();
            let th = cyc;
            for kd in KEYS.iter() {
                let k = pos(kd);
                if k.r <= th {
                    let edge = (th - k.r).max(0.0);
                    let inten = (0.14 + 0.86 * (-(edge * 9.0).powi(2)).exp()) * (1.0 - cyc * 0.35);
                    let col = if cx.multi { hsv_f(k.r * 230.0 + ph * 30.0, cx.sat, 1.0) } else { cx.c(&k, 1.0) };
                    max_into(&mut acc, k.light, [col[0]*inten.min(1.0)*bright, col[1]*inten.min(1.0)*bright, col[2]*inten.min(1.0)*bright]);
                }
            }
        }
        // ---------- 游戏系 ----------
        25 => {
            for tp in taps(ph, 0.12, 2.1, 101) {
                let radius = 0.06 + 0.3 * tp.prog;
                for kd in KEYS.iter() {
                    let k = pos(kd);
                    let d = dist(&k, &tp);
                    if d > radius * 2.2 { continue; }
                    let w = (-(d / radius).powi(2) * 1.6).exp() * tp.env;
                    if w < 0.015 { continue; }
                    let hot = hsv_f(l.h as f32, sat * 0.75, (w * 1.15).min(1.0));
                    let white = w * 0.45;
                    let rgb = [
                        (hot[0] + white).min(1.0) * bright,
                        (hot[1] + white * 0.9).min(1.0) * bright,
                        (hot[2] + white * 0.65).min(1.0) * bright,
                    ];
                    add(&mut acc, k.light, rgb);
                }
            }
        }
        26 => {
            let bucket_f = ph * 1.15;
            let bucket = bucket_f.floor() as u32;
            let frac = bucket_f.fract();
            let env = (1.0 - frac).powf(1.4) * (frac * 10.0).min(1.0);
            for (n, kd) in KEYS.iter().enumerate() {
                let n = n as u32;
                let pick = hash2(n.wrapping_add(bucket.wrapping_mul(131)), 211);
                if pick > 0.085 { continue; }
                let k = pos(kd);
                let hue = [0.0, 38.0, 95.0, 150.0, 205.0][(hash2(n, bucket) * 5.0) as usize % 5];
                let col = hsv_f(hue + frac * 25.0, cx.sat * 0.95, 1.0);
                let inten = (0.55 + 0.45 * hash2(n, bucket + 7)) * env;
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        // ---------- 响应系 ----------
        27 | 28 => {
            for tp in taps(ph, 0.11, 2.25, 307) {
                let radius = 0.26;
                for kd in KEYS.iter() {
                    let k = pos(kd);
                    let d = dist(&k, &tp);
                    if d > radius * 2.5 { continue; }
                    let core = (-(d / radius).powi(2) * 1.8).exp();
                    let inten = core * tp.env;
                    if inten < 0.012 { continue; }
                    let (hue, col) = if mode == 27 {
                        (l.h as f32, cx.c(&k, 1.0))
                    } else {
                        (l.h as f32 + tp.prog * 145.0 + tp.seed * 35.0, [0.0, 0.0, 0.0])
                    };
                    let rgb = if mode == 27 { col } else { hsv_f(hue, cx.sat, 1.0) };
                    add(&mut acc, k.light, [rgb[0]*inten*bright, rgb[1]*inten*bright, rgb[2]*inten*bright]);
                }
            }
        }
        29 => {
            for tp in taps(ph, 0.10, 2.3, 401) {
                for kd in KEYS.iter() {
                    let k = pos(kd);
                    let dy = (k.y - tp.y).abs();
                    let dx = (k.x - tp.x).abs();
                    let row = if dy < 0.075 { (-(dx * 2.4).powi(2) * 0.9).exp() } else { 0.0 };
                    let col = if dx < 0.075 { (-(dy * 3.0).powi(2) * 0.9).exp() } else { 0.0 };
                    let w = row.max(col) * tp.env;
                    if w < 0.015 { continue; }
                    let hue = l.h as f32 + (dx + dy) * 220.0 + tp.prog * 60.0;
                    let rgb = hsv_f(hue, cx.sat, 1.0);
                    max_into(&mut acc, k.light, [rgb[0]*w.min(1.0)*bright, rgb[1]*w.min(1.0)*bright, rgb[2]*w.min(1.0)*bright]);
                }
                if tp.light < LIGHTS {
                    let rgb = hsv_f(l.h as f32 + tp.prog * 60.0, cx.sat, 1.0);
                    add(&mut acc, tp.light, [rgb[0]*tp.env*bright, rgb[1]*tp.env*bright, rgb[2]*tp.env*bright]);
                }
            }
        }
        30 => {
            for tp in taps(ph, 0.10, 2.0, 503) {
                let ring = tp.prog * 0.8;
                for kd in KEYS.iter() {
                    let k = pos(kd);
                    let d = dist(&k, &tp);
                    let band = (-((d - ring) * 9.0).powi(2)).exp() * tp.env * 0.95;
                    let core = (-(d / 0.07).powi(2) * 1.5).exp() * (1.0 - tp.prog).powf(0.7);
                    let w = band.max(core);
                    if w < 0.015 { continue; }
                    let hue = tp.seed * 255.0 + tp.prog * 120.0 + (k.x - tp.x) * 160.0 + (k.y - tp.y) * 80.0;
                    let rgb = hsv_f(hue, cx.sat, 1.0);
                    add(&mut acc, k.light, [rgb[0]*w.min(1.0)*bright, rgb[1]*w.min(1.0)*bright, rgb[2]*w.min(1.0)*bright]);
                }
            }
        }
        // ---------- 星光系 ----------
        31 | 32 | 33 => {
            for (n, kd) in KEYS.iter().enumerate() {
                let n = n as u32;
                let k = pos(kd);
                let is_star = hash2(n, 601) < 0.34;
                let pulse = if is_star {
                    let off = hash2(n, 607);
                    let cyc = (ph * 0.9 + off).fract();
                    (cyc * std::f32::consts::PI).sin().max(0.0).powf(10.0)
                } else {
                    0.0
                };
                if mode == 33 {
                    let bg = 0.58;
                    let col = if cx.multi { hsv_f(k.x * 200.0 + ph * 20.0, cx.sat, 1.0) } else { base };
                    let rgb = [
                        (col[0] * (bg + 0.42 * pulse)).min(1.0),
                        (col[1] * (bg + 0.42 * pulse)).min(1.0),
                        (col[2] * (bg + 0.42 * pulse)).min(1.0),
                    ];
                    max_into(&mut acc, k.light, [rgb[0]*bright, rgb[1]*bright, rgb[2]*bright]);
                } else if pulse > 0.02 {
                    let hue = if mode == 32 {
                        if hash2(n, 613) < 0.5 { l.h as f32 } else { l.h as f32 + 127.0 }
                    } else if cx.multi {
                        l.h as f32 + hash2(n, 617) * 80.0
                    } else {
                        l.h as f32
                    };
                    let rgb = hsv_f(hue, cx.sat, 1.0);
                    max_into(&mut acc, k.light, [rgb[0]*pulse*bright, rgb[1]*pulse*bright, rgb[2]*pulse*bright]);
                }
            }
        }
        // ---------- 潺潺溪流 ----------
        34 => {
            for kd in KEYS.iter() {
                let k = pos(kd);
                let u = (cx.along(&k) * 1.0 + k.y * 0.6) * 2.2 - dir * ph * 0.75;
                let w = 0.5 + 0.5 * (TAU * u).sin();
                let ripple = 0.5 + 0.5 * (TAU * (u * 2.3 + 0.31)).sin();
                let inten = (0.22 + 0.58 * w + 0.28 * ripple).clamp(0.0, 1.0);
                let col = if cx.multi { hsv_f(u * 60.0 + ph * 25.0, cx.sat, 1.0) } else { cx.c(&k, 1.0) };
                max_into(&mut acc, k.light, [col[0]*inten*bright, col[1]*inten*bright, col[2]*inten*bright]);
            }
        }
        _ => {
            for kd in KEYS.iter() {
                let k = pos(kd);
                let col = [base[0]*bright, base[1]*bright, base[2]*bright];
                max_into(&mut acc, k.light, col);
            }
        }
    }

    let mut out = [[0u8; 3]; LIGHTS];
    for i in 0..LIGHTS {
        for c in 0..3 {
            out[i][c] = (acc[i][c].clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    out
}

/// 演示帧：模拟效果叠加逐键静态涂色覆盖（0x31 静态标志）。
pub fn demo_frame(l: &LightMode, stat: &[u8; LIGHTS], rgb: &[[u8; 3]; LIGHTS], t: f32) -> [[u8; 3]; LIGHTS] {
    if !l.enabled {
        return [[0u8; 3]; LIGHTS];
    }
    let mut f = simulate(l, t);
    for i in 0..LIGHTS {
        if stat[i] != 0 {
            f[i] = rgb[i];
        }
    }
    f
}

/// 0x3F 实时帧解码：82 灯 × RGB565 小端（164 字节）。
pub fn decode_preview(raw: &[u8]) -> [[u8; 3]; LIGHTS] {
    let mut out = [[0u8; 3]; LIGHTS];
    for i in 0..LIGHTS {
        let p = i * 2;
        if p + 2 > raw.len() {
            break;
        }
        let v = u16::from_le_bytes([raw[p], raw[p + 1]]);
        let r = ((v >> 11) & 0x1F) as u32;
        let g = ((v >> 5) & 0x3F) as u32;
        let b = (v & 0x1F) as u32;
        // Official expansion: 5-bit -> (v << 3) | (v >> 2), 6-bit -> (v << 2) | (v >> 4).
        out[i] = [
            ((r << 3) | (r >> 2)) as u8,
            ((g << 2) | (g >> 4)) as u8,
            ((b << 3) | (b >> 2)) as u8,
        ];
    }
    out
}

#[allow(dead_code)]
pub fn _keep_proto_ref() {
    let _ = proto::EFFECTS[0].value;
}
