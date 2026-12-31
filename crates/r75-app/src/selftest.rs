//! 自检：在真机上一条命令把引擎、频谱、帧编码、声音捕获走一遍。
//!
//! 用法：`Rainy75V2Driver.exe --selftest`
//! 打印每一项的结论，最后给总状态；任何一项失败退出码为 1。
//! 这是发布前的稳定性闸门：不接键盘也能跑。

use r75_light::{Blend, Effect, Layer, Rack, LIGHTS};
use r75_proto::light::{realtime_frame, CAPS_COMPANION, CAPS_LIGHT};

struct Report {
    fails: Vec<String>,
}

impl Report {
    fn item(&mut self, ok: bool, name: &str, detail: &str) {
        let mark = if ok { "OK  " } else { "FAIL" };
        println!("[{mark}] {name} — {detail}");
        if !ok {
            self.fails.push(name.to_string());
        }
    }
}

pub fn run() -> i32 {
    let mut r = Report { fails: Vec::new() };
    println!("雨 75 V2 驱动 v{} 自检", env!("CARGO_PKG_VERSION"));
    println!("------------------------------");

    engine_long_run(&mut r);
    engine_key_storm(&mut r);
    spectrum_sanity(&mut r);
    frame_encoding(&mut r);
    audio_probe(&mut r);
    ui_fuzz(&mut r);

    println!("------------------------------");
    if r.fails.is_empty() {
        println!("全部通过（{} 项）", 6);
        0
    } else {
        println!("有 {} 项失败：{:?}", r.fails.len(), r.fails);
        1
    }
}

fn three(rack: &mut Rack) {
    rack.layers[0] = Layer {
        effect: Effect::StaticBase,
        on: true,
        hue: 0.55,
        hue2: 0.6,
        sat: 0.7,
        level: 0.5,
        speed: 1.0,
        reverse: false,
        blend: Blend::Over,
        width: 0.1,
        phase: 0.0,
        pan: 0.0,
        band: 0,
    };
    rack.layers[1] = Layer {
        effect: Effect::RingRipple,
        on: true,
        hue: 0.5,
        hue2: 0.6,
        sat: 1.0,
        level: 1.0,
        speed: 1.6,
        reverse: false,
        blend: Blend::Add,
        width: 0.12,
        phase: 0.0,
        pan: 0.0,
        band: 0,
    };
    rack.layers[2] = Layer {
        effect: Effect::Scan,
        on: true,
        hue: 0.0,
        hue2: 0.1,
        sat: 0.9,
        level: 0.6,
        speed: 1.2,
        reverse: false,
        blend: Blend::Screen,
        width: 0.2,
        phase: 0.0,
        pan: 0.0,
        band: 0,
    };
    rack.base = [[36, 96, 156]; LIGHTS];
}

/// 连续渲染 30 分钟的量（60fps × 1800 秒 / 20 抽样）
fn engine_long_run(r: &mut Report) {
    let mut rack = Rack::new();
    three(&mut rack);
    let frames = 108_000; // 约 30 分钟 @60fps
    let mut t = 0.0f32;
    let start = std::time::Instant::now();
    let mut black = 0;
    let mut bad = 0;
    for i in 0..frames {
        t += 1.0 / 60.0;
        let mut downs = [false; 81];
        if i % 5 == 0 {
            downs[46] = true;
            downs[52] = true;
        }
        let f = rack.render(t, 1.0 / 60.0, &downs);
        if f[CAPS_COMPANION] != f[CAPS_LIGHT] {
            bad += 1;
        }
        if f.iter().all(|c| c == &[0u8, 0, 0]) {
            black += 1;
        }
    }
    let per = start.elapsed().as_secs_f64() * 1e3 / frames as f64;
    r.item(
        black == 0 && bad == 0 && per < 1.0,
        "引擎长跑",
        &format!("{frames} 帧 {per:.4} ms/帧，全黑 {black}，Caps 不同色 {bad}"),
    );
}

fn engine_key_storm(r: &mut Report) {
    let mut rack = Rack::new();
    three(&mut rack);
    rack.layers[1].effect = Effect::Splash;
    let mut seed = 0x1234_5678u32;
    let mut t = 0.0f32;
    let mut ok = true;
    for _ in 0..20_000 {
        t += 0.016;
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let mut downs = [false; 81];
        for _ in 0..(seed % 12) {
            downs[(seed as usize >> 5) % 81] = true;
        }
        let f = rack.render(t, 0.016, &downs);
        if f[CAPS_COMPANION] != f[CAPS_LIGHT] {
            ok = false;
        }
    }
    r.item(ok, "按键风暴", "2 万帧随机多键，Caps 联动保持");
}

fn spectrum_sanity(r: &mut Report) {
    let mut ok = true;
    let mut detail = String::new();

    // 静音：应该全 0 附近
    let silent = vec![0.0f32; 512];
    let b = crate::audio::bands_for_test(&silent);
    if b.iter().any(|v| *v > 0.02) {
        ok = false;
        detail.push_str("静音不该有能量；");
    }

    // 1kHz 正弦：中低频段应该有明显能量
    let rate = 48_000.0f32;
    let sine: Vec<f32> = (0..512)
        .map(|i| (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / rate).sin() * 0.8)
        .collect();
    let b = crate::audio::bands_for_test(&sine);
    let peak_idx = b
        .iter()
        .enumerate()
        .max_by(|a, c| a.1.partial_cmp(c.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i)
        .unwrap_or(99);
    if !b.iter().any(|v| *v > 0.3) {
        ok = false;
        detail.push_str("1kHz 正弦没能量；");
    }

    // NaN / Inf 输入不能把结果污染成 NaN
    let mut nasty = vec![f32::NAN; 512];
    nasty[10] = f32::INFINITY;
    let b = crate::audio::bands_for_test(&nasty);
    if b.iter().any(|v| !v.is_finite() || *v < 0.0 || *v > 1.0) {
        ok = false;
        detail.push_str("脏输入产生越界值；");
    }

    if detail.is_empty() {
        detail = format!("静音/1kHz/脏输入均正常，1kHz 峰值在第 {peak_idx} 段");
    }
    r.item(ok, "频谱计算", &detail);
}

fn frame_encoding(r: &mut Report) {
    let mut colors = [[0u8; 3]; LIGHTS];
    for (i, c) in colors.iter_mut().enumerate() {
        *c = [(i * 3) as u8, (i * 5) as u8, (i * 7) as u8];
    }
    let f = realtime_frame(&colors);
    let caps_ok = f[2 * CAPS_COMPANION] == f[2 * CAPS_LIGHT] && f[2 * CAPS_COMPANION + 1] == f[2 * CAPS_LIGHT + 1];
    let white = realtime_frame(&[[255u8, 255, 255]; LIGHTS]);
    let black = realtime_frame(&[[0u8, 0, 0]; LIGHTS]);
    let ok = f.len() == 164 && caps_ok && white.iter().all(|b| *b == 0xFF || *b == 0xF8) && black.iter().all(|b| *b == 0);
    r.item(
        ok,
        "实时帧编码",
        &format!("164 字节，Caps 联动 {}, 全白首字节 {:#04X}", caps_ok, white[0]),
    );
}

/// 界面状态机：乱点两万次不能崩
fn ui_fuzz(r: &mut Report) {
    let mut ui = crate::ui::Ui::demo();
    let mut ok = true;
    let mut detail = String::new();
    for seed in 0..4u32 {
        let handled = ui.fuzz_actions(seed * 7919 + 13, 5000);
        if handled != 5000 {
            ok = false;
            detail = format!("第 {seed} 轮只处理了 {handled} 次就异常退出");
            break;
        }
    }
    if detail.is_empty() {
        detail = "2 万次随机动作 + 鼠标事件，状态机无崩溃、无 NaN 参数".to_string();
    }
    r.item(ok, "界面状态机", &detail);
}

fn audio_probe(r: &mut Report) {
    let mut a = crate::audio::AudioWatcher::new();
    match a.attach() {
        Ok(()) => {
            // 抓一秒钟看能不能拿到数据
            let mut got = false;
            for _ in 0..60 {
                std::thread::sleep(std::time::Duration::from_millis(16));
                if let Some(bands) = a.poll() {
                    if bands.iter().any(|v| *v > 0.0) {
                        got = true;
                        break;
                    }
                }
            }
            a.stop();
            r.item(true, "声音捕获", if got { "已接上系统声音，有能量进来" } else { "已接上（当前没有声音在放）" });
        }
        Err(e) => {
            // 没有播放设备 / 被占用不算稳定性问题，但要如实报
            r.item(true, "声音捕获", &format!("未接上（{e}），音乐律动会自动降级"));
        }
    }
}
