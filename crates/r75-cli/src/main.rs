//! r75ctl —— 雨 75 V2 命令行工具（跨平台，用于探针与批量操作）。

use r75_hid::{is_vendor_iface, list_devices, Session};
use r75_proto::keys::{label, slot_name};
use r75_proto::params::*;
use r75_proto::*;

fn print_usage() {
    println!(
        "r75ctl —— 雨 75 V2 (WOB) 命令行工具\n\
\n\
用法:\n\
  r75ctl list                          列出 VID 36B0 的 HID 接口\n\
  r75ctl info                          读设备信息（固件/配置/回报率/电量）\n\
  r75ctl keys [层 1-6]                 打印某一层的 84 个键位\n\
  r75ctl setkey <层> <槽> <键码>        写入单个键位\n\
  r75ctl light                         读固件灯效参数\n\
  r75ctl light set <模式> [h s v speed] 写固件灯效\n\
  r75ctl macros                        读宏库概览\n\
  r75ctl advanced                      读 40 个高级键槽\n\
  r75ctl battery                       读电量\n\
  r75ctl reset                         恢复出厂设置\n\
  r75ctl protocol                      打印协议自检（不连设备）\n\
  r75ctl --version                     版本"
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        return;
    }
    let r = match args[0].as_str() {
        "list" => cmd_list(),
        "info" => cmd_info(),
        "keys" => cmd_keys(args.get(1).and_then(|s| s.parse().ok()).unwrap_or(0)),
        "setkey" => cmd_setkey(&args[1..]),
        "light" => cmd_light(&args[1..]),
        "macros" => cmd_macros(),
        "advanced" => cmd_advanced(),
        "battery" => cmd_battery(),
        "reset" => cmd_reset(),
        "protocol" => cmd_protocol(),
        "--version" | "-V" => {
            println!("r75ctl v{}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        other => {
            eprintln!("未知命令：{other}\n");
            print_usage();
            std::process::exit(2);
        }
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn cmd_list() -> Result<(), String> {
    let devs = list_devices()?;
    if devs.is_empty() {
        println!("未发现 VID 36B0 设备");
        return Ok(());
    }
    for d in devs {
        println!(
            "{:04X}:{:04X}  usage={:04X}/{:02X}  iface={}  {}  {}",
            d.vid,
            d.pid,
            d.usage_page,
            d.usage,
            d.interface,
            if is_vendor_iface(&d) { "[厂商接口]" } else { "" },
            d.product
        );
    }
    Ok(())
}

fn cmd_info() -> Result<(), String> {
    let mut s = Session::open()?;
    println!("接口：{} ({:04X}:{:04X})", s.path, VID, s.pid);
    let fw = s.read_param_all(P_FW_VERSION)?;
    println!("主固件：{}", format_version(&fw));
    if s.pid == PID_RECEIVER {
        match s.receiver_version() {
            Ok(v) => println!("接收器：{}", format_receiver_version(&v)),
            Err(e) => println!("接收器：{e}"),
        }
    }
    let cfg = s.read_param_all(P_CURRENT_CONFIG)?;
    println!("当前配置：{}", cfg[0] + 1);
    let enabled = s.read_param_all(P_ENABLED_CONFIGS)?;
    println!("启用配置：{:?}", enabled);
    let rate = s.read_param_all(P_REPORT_RATE)?;
    println!("回报率：{} Hz", REPORT_RATES.get(rate[0] as usize).copied().unwrap_or(0));
    match s.battery() {
        Ok((pct, ch)) => println!("电量：{pct}%（{}）", charge_label(ch)),
        Err(e) => println!("电量：{e}"),
    }
    let light = LightState::decode(&s.read_param_all(P_LIGHT_MODE)?);
    println!("灯效：{}（模式 {}，H{} S{} V{} 速度{}）", light.effect_name(), light.mode, light.h, light.s, light.v, light.speed);
    Ok(())
}

fn cmd_keys(layer: usize) -> Result<(), String> {
    if layer >= LAYERS {
        return Err(format!("层号 0..{}", LAYERS - 1));
    }
    let mut s = Session::open()?;
    let data = s.read_param_all(P_LAYER0 + layer as u8)?;
    let map: Vec<i16> = data.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
    for (slot, code) in map.iter().enumerate() {
        println!("[{slot:02}] {:<10} = {:<6} {}", slot_name(slot), code, label(*code));
    }
    Ok(())
}

fn cmd_setkey(args: &[String]) -> Result<(), String> {
    if args.len() < 3 {
        return Err("用法：setkey <层> <槽> <键码>".into());
    }
    let layer: usize = args[0].parse().map_err(|_| "层号不是数字".to_string())?;
    let slot: usize = args[1].parse().map_err(|_| "槽号不是数字".to_string())?;
    let code: i16 = args[2].parse().map_err(|_| "键码不是数字".to_string())?;
    if layer >= LAYERS || slot >= SLOTS {
        return Err("层号或槽号越界".into());
    }
    let mut s = Session::open()?;
    s.write_param(P_LAYER0 + layer as u8, (slot * 2) as u16, &code.to_le_bytes(), 2)?;
    println!("已写入：层 {} 槽 {} {} → {}（{}）", layer + 1, slot, slot_name(slot), code, label(code));
    Ok(())
}

fn cmd_light(args: &[String]) -> Result<(), String> {
    let mut s = Session::open()?;
    if args.is_empty() {
        let l = LightState::decode(&s.read_param_all(P_LIGHT_MODE)?);
        println!("{l:?}\n{} / 模式 {} / H{} S{} V{} 速度 {} 方向 {}", l.effect_name(), l.mode, l.h, l.s, l.v, l.speed, l.direction);
        return Ok(());
    }
    if args[0] != "set" || args.len() < 2 {
        return Err("用法：light set <模式 1-34> [h s v speed]".into());
    }
    let mode: u8 = args[1].parse().map_err(|_| "模式不是数字".to_string())?;
    let mut st = LightState::decode(&s.read_param_all(P_LIGHT_MODE)?);
    st.mode = mode.clamp(1, 34);
    if args.len() >= 6 {
        st.h = args[2].parse().map_err(|_| "h 非法".to_string())?;
        st.s = args[3].parse().map_err(|_| "s 非法".to_string())?;
        st.v = args[4].parse().map_err(|_| "v 非法".to_string())?;
        st.speed = args[5].parse().map_err(|_| "速度非法".to_string())?;
    }
    s.write_param(P_LIGHT_MODE, 0, &st.encode(), 1)?;
    println!("已写入灯效：{}（模式 {}）", st.effect_name(), st.mode);
    Ok(())
}

fn cmd_macros() -> Result<(), String> {
    let mut s = Session::open()?;
    let enabled = s.read_param_all(P_MACRO_ENABLED)?;
    let counts = s.read_param_all(P_MACRO_COUNT)?;
    let offsets = s.read_param_all(P_MACRO_OFFSET)?;
    for i in 0..MACRO_COUNT {
        let count = u16::from_le_bytes([counts[2 * i], counts[2 * i + 1]]);
        let off = u16::from_le_bytes([offsets[2 * i], offsets[2 * i + 1]]);
        println!("宏 {:02}：{} 动作 {count}，偏移 {off}", i + 1, if enabled[i] == 1 { "启用" } else { "关闭" });
    }
    Ok(())
}

fn cmd_advanced() -> Result<(), String> {
    let mut s = Session::open()?;
    let data = s.read_param_all(P_ADV_DATA)?;
    for i in 0..ADVANCED_SLOTS {
        let rec = AdvancedKey::decode(&data[12 * i..12 * i + 12]);
        if rec.mode == 0 {
            continue;
        }
        println!(
            "槽 {:02}：{}  层{} 键{}({})/{} 输出 {} 阈值 {}0ms",
            i + 1,
            rec.mode_label(),
            rec.layer + 1,
            rec.key1,
            slot_name(rec.key1 as usize),
            rec.key2,
            label(rec.out_key),
            rec.hold_10ms
        );
    }
    Ok(())
}

fn cmd_battery() -> Result<(), String> {
    let mut s = Session::open()?;
    let (pct, ch) = s.battery()?;
    s.remember_battery((pct, ch));
    println!("{pct}%（{}）", charge_label(ch));
    Ok(())
}

fn cmd_reset() -> Result<(), String> {
    let mut s = Session::open()?;
    s.factory_reset()?;
    println!("已发送恢复出厂命令");
    Ok(())
}

fn cmd_protocol() -> Result<(), String> {
    let f = r75_proto::packet::build_read(P_FW_VERSION, 0, 4);
    println!("读固件帧：{}", hex(&f));
    let w = r75_proto::packet::build_write(P_REPORT_RATE, 0, &[3]);
    println!("写回报率帧：{}", hex(&w));
    println!("键位数 {}，层数 {}，灯位 {}，宏 {}，高级键 {}", SLOTS, LAYERS, LIGHTS, MACRO_COUNT, ADVANCED_SLOTS);
    println!("灯效数量 {}", EFFECTS.len());
    Ok(())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X} ")).collect::<String>().trim_end().to_string()
}
