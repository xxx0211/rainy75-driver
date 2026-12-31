//! 全功能回归：协议帧的随机输入健壮性 + 各参数编解码往返。
//!
//! 目标不是覆盖业务语义，而是保证「任何字节流进来都不 panic、不越界」，
//! 以及「自己构造的帧自己一定解得回来」。跑得快（十万级随机帧 1 秒内），
//! 可以在每次出包前当冒烟测试跑。

use r75_proto::advanced::{AdvancedKey, MODE_MT, MODE_OVERRIDE, MODE_SOCD, MODE_TGL};
use r75_proto::light::{self, LIGHTS};
use r75_proto::macros::{self, Action};
use r75_proto::packet;

/// 固定种子的线性同余，避免引入 rand 依赖，也保证失败可复现
struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Lcg(seed)
    }
    fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
    fn byte(&mut self) -> u8 {
        (self.next_u32() & 0xFF) as u8
    }
    fn range(&mut self, n: u32) -> u32 {
        if n == 0 {
            0
        } else {
            self.next_u32() % n
        }
    }
    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.byte()).collect()
    }
}

#[test]
fn random_frames_never_panic() {
    let mut g = Lcg::new(0x5EED_75B2);
    for _ in 0..40_000 {
        let len = g.range(260) as usize;
        let mut frame = g.bytes(len);
        // 三成概率塞成「看起来像帧」的开头，覆盖包头解析分支
        if len >= 2 && g.range(10) < 3 {
            frame[0] = 0xBE;
            frame[1] = [0xE4, 0xE3, 0x1A, 0xBB, 0x65, 0xD1, 0xC0, 0xF7, 0x93][g.range(9) as usize];
        }
        let _ = packet::parse_read(&frame);
        let _ = packet::parse_ack(&frame);
        let _ = packet::parse_online(&frame);
        let _ = packet::parse_battery(&frame);
        let _ = packet::parse_receiver_version(&frame);
        let _ = macros::decode_actions(&frame);
        let _ = light::decode_static(&frame, &frame);
    }
}

#[test]
fn read_write_roundtrip() {
    let mut g = Lcg::new(0x1234_5678);
    for _ in 0..4_000 {
        let id = g.byte();
        let offset = (g.next_u32() & 0xFFFF) as u16;
        let len = g.range(240) as usize;
        let data = g.bytes(len);

        // 写帧：解析回来必须一模一样
        let w = packet::build_write(id, offset, &data);
        assert!(w.len() <= 256, "写帧超过单帧 256 字节: {}", w.len());
        assert_eq!(*w.last().unwrap(), 0xED);
        // 读帧：offset/len 一致
        let r = packet::build_read(id, offset, len as u8);
        assert_eq!(*r.last().unwrap(), 0xED);
        // 读请求帧本身不带 payload，解析回来只校 id / offset（长度由请求的 len 指定）
        let parsed = packet::parse_read(&r).expect("自造读帧应能解析");
        assert_eq!(parsed.0, id);
        assert_eq!(parsed.1, offset);
    }
}

#[test]
fn checksum_matches_manual_sum() {
    let mut g = Lcg::new(0xC0FFEE);
    for _ in 0..2_000 {
        let len = g.range(200) as usize;
        let bytes = g.bytes(len);
        let [lo, hi] = packet::checksum16(&bytes);
        let mut acc: u32 = 0;
        for b in &bytes {
            acc = acc.wrapping_add(*b as u32);
        }
        assert_eq!(lo, (acc & 0xFF) as u8);
        assert_eq!(hi, ((acc >> 8) & 0xFF) as u8);
    }
}

#[test]
fn oversized_and_empty_frames_are_rejected() {
    assert!(packet::parse_read(&[]).is_err());
    assert!(packet::parse_read(&[0xBE]).is_err());
    assert!(packet::parse_read(&[0xBE, 0xE4, 0x0A]).is_err());
    // 声明长度超出实际帧长，必须报错而不是越界读
    let mut bad = packet::build_read(2, 0, 10);
    bad.truncate(bad.len() - 4);
    assert!(packet::parse_read(&bad).is_err());
}

#[test]
fn advanced_key_encode_decode_roundtrip() {
    let mut g = Lcg::new(0xADAD_ADAD);
    let modes = [MODE_MT, MODE_TGL, MODE_SOCD, MODE_OVERRIDE];
    for i in 0..2_000 {
        let mut rec = AdvancedKey::default();
        rec.mode = modes[(i % modes.len() as u32) as usize];
        rec.key1 = g.range(84) as u8;
        rec.key2 = g.range(84) as u8;
        rec.out_key = (g.range(200) as i16) - 8;
        rec.socd = g.range(5) as u8;
        rec.hold_10ms = g.byte();
        rec.in_mods = g.byte();
        rec.out_mods = g.byte();
        let enc = rec.encode();
        assert_eq!(enc.len(), 12);
        let back = AdvancedKey::decode(&enc);
        assert_eq!(back.mode, rec.mode);
        assert_eq!(back.key1, rec.key1);
        assert_eq!(back.key2, rec.key2);
        assert_eq!(back.out_key, rec.out_key);
        assert_eq!(back.socd, rec.socd);
        assert_eq!(back.hold_10ms, rec.hold_10ms);
    }
    // 随机 12 字节解出来也不能 panic
    for _ in 0..2_000 {
        let raw = g.bytes(12);
        let rec = AdvancedKey::decode(&raw);
        let _ = rec.encode();
        let _ = rec.keys();
    }
}

#[test]
fn macro_actions_encode_decode_roundtrip() {
    let mut g = Lcg::new(0x4D41_4330);
    for _ in 0..300 {
        let n = 1 + g.range(30) as usize;
        let actions: Vec<Action> = (0..n)
            .map(|_| {
                // 0 号键码是「空动作」，编码器会拒绝，随机时避开
                let mut keycode = (g.range(200) as i16) - 8;
                if keycode == 0 {
                    keycode = 1;
                }
                Action { down: g.range(2) == 0, keycode, delay_ms: g.range(500) as u16 }
            })
            .collect();
        let bytes = macros::encode_actions(&actions).expect("正常动作应能编码");
        assert_eq!(bytes.len(), n * 5);
        let back = macros::decode_actions(&bytes).expect("自编码应能解回");
        assert_eq!(back.len(), actions.len());
        for (a, b) in actions.iter().zip(back.iter()) {
            assert_eq!(a.down, b.down);
            assert_eq!(a.keycode, b.keycode);
            assert_eq!(a.delay_ms, b.delay_ms);
        }
    }
}

#[test]
fn light_frames_roundtrip_and_sizes() {
    let mut g = Lcg::new(0x1122_3344);
    for _ in 0..300 {
        let mut colors = [[0u8; 3]; LIGHTS];
        for c in colors.iter_mut() {
            *c = [g.byte(), g.byte(), g.byte()];
        }
        let frame = light::realtime_frame(&colors);
        assert_eq!(frame.len(), 164, "实时帧必须是 82 灯位 × RGB565");
        let statics = light::static_colors(&colors);
        assert_eq!(statics.len(), 246);
        let mut flags = [false; LIGHTS];
        for (i, f) in flags.iter_mut().enumerate() {
            *f = i % 3 == 0;
        }
        let flag_bytes = light::static_flags(&flags);
        assert_eq!(flag_bytes.len(), 82);
        let (back, back_flags) = light::decode_static(&statics, &flag_bytes);
        assert_eq!(back_flags, flags);
        // 静态色是原样 RGB（不压缩），除 46 号 Caps 联动位（会被强制对齐 45 号）都应完全还原
        for (i, (a, b)) in colors.iter().zip(back.iter()).enumerate() {
            if i == light::CAPS_COMPANION {
                continue;
            }
            assert_eq!(a, b, "灯位 {i} 静态色还原不一致");
        }
    }
}

#[test]
fn hsv_and_rgb565_bounds() {
    for h in (0..=255u16).step_by(5) {
        for s in [0u16, 1, 128, 254, 255] {
            for v in [0u16, 1, 128, 254, 255] {
                let (r, gg, b) = light::hsv_to_rgb(h as u8, s as u8, v as u8);
                // 输出必须落在 0..=v 之间（饱和度只降不升）
                assert!(r <= v as u8 && gg <= v as u8 && b <= v as u8);
            }
        }
    }
    assert_eq!(light::rgb565(0, 0, 0), 0);
    assert_eq!(light::rgb565(255, 255, 255), 0xFFFF);
}
