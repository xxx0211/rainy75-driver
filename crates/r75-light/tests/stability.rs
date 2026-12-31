//! 稳定性 / 压力测试（跑在纯计算的引擎层，不依赖硬件）
//!
//! 覆盖真实使用中最容易翻车的几类：
//! 1. 长时间连续渲染（几小时 @30–60fps）——精度、越界、性能
//! 2. 打字风暴（每帧多个键同时按下抬起）——命中记忆、多源涟漪
//! 3. 音频模糊输入（NaN / Inf / 负值 / 超界）——电平表与环境
//! 4. 参数被拖到极限或非法值——不能 panic
//! 5. 程序跑了几天之后的时间精度

use r75_light::{Effect, Layer, Rack, Blend, EFFECT_ORDER, LIGHTS, LAYERS};

/// 简单的可复现伪随机（xorshift），避免引入依赖
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    fn f(&mut self) -> f32 {
        (self.next() % 10_000) as f32 / 10_000.0
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() as usize) % n
        }
    }
}

fn three_layers(rack: &mut Rack) {
    rack.layers[0] = Layer {
        effect: Effect::StaticBase,
        on: true,
        hue: 0.55,
        hue2: 0.62,
        sat: 0.7,
        level: 0.5,
        speed: 1.0,
        reverse: false,
        blend: Blend::Over,
        phase: 0.0,
        pan: 0.0,
        band: 0,
        width: 0.1,
    };
    rack.layers[1] = Layer {
        effect: Effect::RingRipple,
        on: true,
        hue: 0.52,
        hue2: 0.58,
        sat: 1.0,
        level: 1.0,
        speed: 1.6,
        reverse: false,
        blend: Blend::Add,
        phase: 0.0,
        pan: 0.0,
        band: 0,
        width: 0.12,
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
        phase: 0.0,
        pan: 0.0,
        band: 0,
        width: 0.2,
    };
    rack.base = [[30, 90, 150]; LIGHTS];
}

/// 连续性检查：输出的灯位数、Caps 联动、通道数值
fn check_frame(f: &[[u8; 3]; LIGHTS]) -> usize {
    let mut lit = 0;
    for (i, c) in f.iter().enumerate() {
        assert!(i < LIGHTS);
        for ch in c {
            assert!(*ch as u32 <= 255);
        }
        if c[0] as u32 + c[1] as u32 + c[2] as u32 > 24 {
            lit += 1;
        }
    }
    // Caps 联动位必须与 45 号一致
    assert_eq!(f[46], f[45], "Caps 联动位与 45 号不同色");
    lit
}

#[test]
fn long_run_one_hour_of_frames() {
    // 60fps × 1 小时 = 216000 帧
    let mut rack = Rack::new();
    three_layers(&mut rack);
    let mut rng = Rng(0x1234_5678);
    let mut downs = [false; 81];
    let mut t = 0.0f32;
    let frames = 216_000;

    let start = std::time::Instant::now();
    let mut empty = 0;
    for i in 0..frames {
        t += 1.0 / 60.0;
        // 每 4 帧换一批按键（模拟高速打字）
        if i % 4 == 0 {
            downs = [false; 81];
            for _ in 0..rng.below(6) {
                let k = rng.below(81);
                downs[k] = true;
            }
        }
        let f = rack.render(t, 1.0 / 60.0, &downs);
        let lit = check_frame(&f);
        if lit == 0 {
            empty += 1;
        }
    }
    let per = start.elapsed().as_secs_f64() * 1e3 / frames as f64;
    // 三层全开、灯位全亮的情况下不该出现整屏黑
    assert_eq!(empty, 0, "有 {empty} 帧全黑");
    // 单帧预算：30fps 是 33ms，60fps 是 16ms；这里要求至少 10 倍余量
    let budget = if cfg!(debug_assertions) { 2.0 } else { 0.4 };
    assert!(per < budget, "单帧平均 {per:.3}ms，超过预算 {budget}ms");
    println!("216000 帧耗时 {per:.4} ms/帧");
}

#[test]
fn key_storm_does_not_break_hits() {
    let mut rack = Rack::new();
    three_layers(&mut rack);
    rack.layers[1].effect = Effect::Splash;
    let mut rng = Rng(0xDEAD_BEEF);
    let mut t = 0.0f32;
    for _ in 0..80_000 {
        t += 0.016;
        // 极端：一次最多 20 个键同时按下
        let mut downs = [false; 81];
        for _ in 0..rng.below(21) {
            downs[rng.below(81)] = true;
        }
        let f = rack.render(t, 0.016, &downs);
        check_frame(&f);
    }
}

#[test]
fn audio_fuzz_never_produces_garbage() {
    let mut rack = Rack::new();
    three_layers(&mut rack);
    rack.layers[1].effect = Effect::AudioBars;
    let mut rng = Rng(0x0BAD_F00D);
    let mut t = 0.0f32;

    let nasty: [[f32; 16]; 6] = [
        [0.0; 16],
        [1.0; 16],
        [f32::NAN; 16],
        [f32::INFINITY; 16],
        [-5.0; 16],
        [1e9; 16],
    ];
    for set in nasty.iter() {
        rack.feed_audio(set);
        for _ in 0..200 {
            t += 0.016;
            let f = rack.render(t, 0.016, &[false; 81]);
            check_frame(&f);
        }
    }
    // 随机噪声
    for _ in 0..20_000 {
        t += 0.016;
        let mut bands = [0.0f32; 16];
        for b in bands.iter_mut() {
            *b = rng.f() * 1.4 - 0.2;
        }
        rack.feed_audio(&bands);
        let f = rack.render(t, 0.016, &[false; 81]);
        check_frame(&f);
    }
    // 之后正常输入仍要能亮
    rack.feed_audio(&[0.9; 16]);
    let f = rack.render(t + 0.1, 0.016, &[false; 81]);
    assert!(check_frame(&f) > 0, "脏数据之后引擎不亮了");
}

#[test]
fn extreme_parameters_do_not_panic() {
    // 每个效果 × 各种极端参数，扫一遍
    for fx in EFFECT_ORDER {
        for (width, level, speed) in [
            (0.0f32, 0.0f32, 0.0f32),
            (0.0, 1.0, 1e6),
            (1e6, 1.0, 1e-6),
            (0.36, 0.0, 3.0),
            (0.1, 1.0, -3.0),
        ] {
            let mut rack = Rack::new();
            rack.layers[0] = Layer {
                effect: fx,
                on: true,
                hue: 0.3,
                hue2: 0.7,
                sat: 1.0,
                level,
                speed,
                reverse: false,
                blend: Blend::Add,
                phase: 0.0,
                pan: 0.0,
                band: 0,
                width,
            };
            rack.brightness = 1.0;
            rack.base = [[200, 200, 200]; LIGHTS];
            let mut t = 0.0;
            for _ in 0..40 {
                t += 0.016;
                let f = rack.render(t, 0.016, &[true; 81]);
                check_frame(&f);
            }
        }
    }
}

#[test]
fn brightness_zero_is_black_and_full_is_not() {
    let mut rack = Rack::new();
    three_layers(&mut rack);
    rack.brightness = 0.0;
    let dark = rack.render(1.0, 0.016, &[false; 81]);
    assert!(dark.iter().all(|c| c == &[0, 0, 0]), "亮度 0 时仍有颜色");

    rack.brightness = 1.0;
    let bright = rack.render(2.0, 0.016, &[false; 81]);
    assert!(check_frame(&bright) > 0);
}

#[test]
fn clock_wrap_keeps_animation_alive_for_days() {
    // 真实程序用单调时钟，跑到第 41 天时 f32 的秒精度只剩 0.25 秒，
    // 直接累加会卡死。UI 的做法是时钟到 3000 秒就折回，并让引擎同步基准。
    let mut rack = Rack::new();
    three_layers(&mut rack);
    let mut clock = 2990.0f32;
    let mut wraps = 0;
    let mut changed = 0;
    let mut prev = rack.render(clock, 0.016, &[false; 81]);
    for _ in 0..600 {
        clock += 0.033;
        if clock > 3000.0 {
            clock -= 3000.0;
            rack.rebase(3000.0);
            wraps += 1;
        }
        let f = rack.render(clock, 0.033, &[false; 81]);
        if f != prev {
            changed += 1;
        }
        prev = f;
        assert!(check_frame(&f) > 0, "折回点附近出现全黑帧");
    }
    assert!(wraps >= 1, "这轮没跨过折回点，测试无效");
    assert!(changed > 500, "跨过折回点后画面停住了（{changed}/600 帧有变化）");

    // 引擎内部也要能承受「t 直接跳到很大」的情况
    let mut rack2 = Rack::new();
    three_layers(&mut rack2);
    let a = rack2.render(3_600_000.0, 0.016, &[false; 81]);
    let b = rack2.render(3_600_000.0 + 0.5, 0.016, &[false; 81]);
    assert!(check_frame(&a) > 0 && check_frame(&b) > 0);
}

#[test]
fn all_layers_off_renders_black_not_panic() {
    let mut rack = Rack::new();
    three_layers(&mut rack);
    for l in rack.layers.iter_mut() {
        l.on = false;
    }
    let f = rack.render(1.0, 0.016, &[false; 81]);
    assert!(f.iter().all(|c| c == &[0, 0, 0]));
    // 再打开一层要立刻亮
    rack.layers[2].on = true;
    let g = rack.render(1.2, 0.016, &[false; 81]);
    assert!(check_frame(&g) > 0);
}

#[test]
fn switching_effects_every_frame_is_safe() {
    // 用户快速点效果网格：每帧换一个效果 + 每帧换混合
    let mut rack = Rack::new();
    three_layers(&mut rack);
    let mut t = 0.0f32;
    for i in 0..4000 {
        t += 0.016;
        rack.layers[1].effect = EFFECT_ORDER[i % EFFECT_ORDER.len()];
        rack.layers[1].blend = [Blend::Over, Blend::Add, Blend::Max, Blend::Screen][i % 4];
        let f = rack.render(t, 0.016, &[i % 3 == 0; 81]);
        check_frame(&f);
    }
}

/// 长跑后堆内存不该增长（引擎用的是定长数组，只有一条固定长度的路径表）
#[test]
fn no_memory_growth_after_long_run() {
    fn rss_kb() -> u64 {
        // Linux：/proc/self/statm 第二项是常驻页数
        match std::fs::read_to_string("/proc/self/statm") {
            Ok(txt) => txt.split_whitespace().nth(1).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) * 4,
            Err(_) => 0,
        }
    }
    let mut rack = Rack::new();
    three_layers(&mut rack);
    let mut t = 0.0f32;
    let mut downs = [false; 81];
    for _ in 0..2000 {
        t += 0.016;
        rack.render(t, 0.016, &downs);
    }
    let before = rss_kb();
    for _ in 0..200_000 {
        t += 0.016;
        // 每 10 帧变一批按键，让命中记忆反复读写
        if (t * 100.0) as u32 % 10 == 0 {
            downs[(t * 37.0) as usize % 81] = !downs[(t * 37.0) as usize % 81];
        }
        rack.render(t, 0.016, &downs);
    }
    let after = rss_kb();
    if before > 0 {
        let grow = after.saturating_sub(before);
        assert!(grow < 2048, "长跑后常驻内存涨了 {grow} KB");
        println!("200000 帧后 RSS 增长 {grow} KB（{before} → {after}）");
    }
}

#[test]
fn layer_count_matches_constant() {
    let rack = Rack::new();
    assert_eq!(rack.layers.len(), LAYERS);
    assert_eq!(rack.base.len(), LIGHTS);
}
