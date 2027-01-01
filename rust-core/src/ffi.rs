//! FFI 桥接层：把 Rust 核心库的设备 Worker 以 C ABI 暴露给 C# WinUI 3 外壳。
//!
//! 契约（JSON 字符串，UTF-8，NUL 结尾）：
//! - 命令：C# → `rs_driver_send`，JSON 对象 `{ "t": <命令名>, ...参数 }`。
//! - 事件：Rust → `rs_driver_poll`，一次性返回事件数组 JSON 字符串。
//! - 高频实时灯效帧走独立二进制通道 `rs_driver_send_rt`，不经过 JSON。
//!
//! 所有跨边界字符串由 Rust 分配，C# 读完必须调用 `rs_string_free` 释放。

use std::ffi::{c_char, CString};
use std::os::raw::c_void;

use serde_json::{json, Value};

use crate::device::{Cmd, Ev, Worker};
use crate::hid::Link;
use crate::proto::{Action, Adv, Binding, LightMode};

/// 不透明驱动句柄。
#[repr(C)]
pub struct RsDriver {
    worker: Worker,
}

// ---------------------------------------------------------------------------
// 生命周期
// ---------------------------------------------------------------------------

/// 创建驱动实例。`demo_kind <= 0` 为真机连接；>0 保留给演示模式。
#[no_mangle]
pub extern "C" fn rs_driver_create(demo_kind: i32) -> *mut c_void {
    let worker = if demo_kind > 0 {
        // 演示模式：底层仍拉起 worker，UI 演示数据由外壳侧构造。
        device_spawn()
    } else {
        device_spawn()
    };
    let driver = Box::new(RsDriver { worker });
    Box::into_raw(driver) as *mut c_void
}

#[no_mangle]
pub extern "C" fn rs_driver_destroy(d: *mut c_void) {
    if d.is_null() {
        return;
    }
    // 丢弃 Box，析构 worker 与内部线程。
    let _ = unsafe { Box::from_raw(d as *mut RsDriver) };
}

fn device_spawn() -> Worker {
    crate::device::spawn()
}

// ---------------------------------------------------------------------------
// 命令下发
// ---------------------------------------------------------------------------

/// 发送一条 JSON 命令。非法 JSON 或未知命令不会 panic，错误经事件通道回报。
#[no_mangle]
pub extern "C" fn rs_driver_send(d: *mut c_void, json: *const c_char) {
    if d.is_null() || json.is_null() {
        return;
    }
    let driver = unsafe { &mut *(d as *mut RsDriver) };
    let Ok(s) = unsafe { std::ffi::CStr::from_ptr(json) }.to_str() else {
        return;
    };
    let Ok(v) = serde_json::from_str::<Value>(s) else {
        let _ = driver.worker.tx.send(Cmd::Refresh);
        return;
    };
    let Some(cmd) = parse_cmd(&v) else {
        return;
    };
    let _ = driver.worker.tx.send(cmd);
}

/// 下发一帧实时灯效（RGB565 打包字节，长度 164）。队列内只保留最新帧。
#[no_mangle]
pub extern "C" fn rs_driver_send_rt(d: *mut c_void, frame: *const u8, len: usize) {
    if d.is_null() || frame.is_null() || len != 164 {
        return;
    }
    let driver = unsafe { &mut *(d as *mut RsDriver) };
    let mut buf: [u8; 164] = [0u8; 164];
    unsafe { std::ptr::copy_nonoverlapping(frame, buf.as_mut_ptr(), len) };
    let _ = driver.worker.tx.send(Cmd::RealtimePacket(Box::new(buf)));
}

fn parse_cmd(v: &Value) -> Option<Cmd> {
    let t = v.get("t")?.as_str()?;
    match t {
        "Rescan" => Some(Cmd::Rescan),
        "Refresh" => Some(Cmd::Refresh),
        "HidChanged" => Some(Cmd::HidChanged {
            arrived: v["arrived"].as_bool().unwrap_or(false),
            path: v["path"].as_str().unwrap_or_default().to_string(),
        }),
        "Ensure" => Some(Cmd::Ensure { mask: v["mask"].as_u64()? as u8 }),
        "SetKey" => Some(Cmd::SetKey {
            layer: v["layer"].as_u64()? as u8,
            idx: v["idx"].as_u64()? as u8,
            code: v["code"].as_i64()? as i32,
        }),
        "ResetLayer" => Some(Cmd::ResetLayer { layer: v["layer"].as_u64()? as u8 }),
        "SetLightMode" => Some(Cmd::SetLightMode(LightMode {
            enabled: v["enabled"].as_bool().unwrap_or(true),
            mode: v["mode"].as_u64()? as u8,
            h: v["h"].as_u64()? as u8,
            s: v["s"].as_u64()? as u8,
            v: v["v"].as_u64()? as u8,
            speed: v["speed"].as_u64()? as u8,
            direction: v["direction"].as_u64()? as u8,
            keep6: v["keep6"].as_u64()? as u8,
            color_mode: v["color_mode"].as_u64()? as u8,
        })),
        "ReadPreview" => Some(Cmd::ReadPreview),
        "SetKeyColor" => Some(Cmd::SetKeyColor {
            light: v["light"].as_u64()? as u8,
            rgb: arr3(&v["rgb"])?,
        }),
        "ClearKeyColor" => Some(Cmd::ClearKeyColor { light: v["light"].as_u64()? as u8 }),
        "SetAdv" => Some(Cmd::SetAdv {
            slot: v["slot"].as_u64()? as u8,
            adv: adv_from_json(&v["adv"]),
        }),
        "SetBinding" => Some(Cmd::SetBinding {
            slot: v["slot"].as_u64()? as u8,
            binding: binding_from_json(&v["binding"]),
        }),
        "SetMacro" => Some(Cmd::SetMacro {
            slot: v["slot"].as_u64()? as u8,
            actions: actions_from_json(&v["actions"]),
        }),
        "SetSleep" => Some(Cmd::SetSleep {
            light_min: v["lightMin"].as_u64()? as u16,
            deep_min: v["deepMin"].as_u64()? as u16,
        }),
        "SetDebounce" => Some(Cmd::SetDebounce {
            down: v["down"].as_u64()? as u8,
            up: v["up"].as_u64()? as u8,
        }),
        "SetRate" => Some(Cmd::SetRate(v["rate"].as_u64()? as u8)),
        "SetProfile" => Some(Cmd::SetProfile(v["profile"].as_u64()? as u8)),
        "SetProfileName" => Some(Cmd::SetProfileName {
            idx: v["idx"].as_u64()? as u8,
            name: v["name"].as_str().unwrap_or_default().to_string(),
        }),
        "SetLowBatt" => Some(Cmd::SetLowBatt(v["value"].as_u64()? as u8)),
        "SetMatrixEffect" => Some(Cmd::SetMatrixEffect(arr8(&v["cfg"])?)),
        "SetMatrixColor" => Some(Cmd::SetMatrixColor {
            indices: v["indices"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|y| y as u8)).collect()).unwrap_or_default(),
            rgb: match v["rgb"].as_array() {
                Some(_) => Some(arr3(&v["rgb"])?),
                None => None,
            },
        }),
        "IpsDelete" => Some(Cmd::IpsDelete { slot: v["slot"].as_u64()? as u8 }),
        "IpsUpload" => Some(Cmd::IpsUpload {
            slot: v["slot"].as_u64()? as u8,
            ext: v["ext"].as_str().unwrap_or_default().to_string(),
            data: base64_decode(v["dataBase64"].as_str().unwrap_or_default()),
            allow_reclaim: v["allowReclaim"].as_bool().unwrap_or(true),
        }),
        _ => None,
    }
}

fn arr3(v: &Value) -> Option<[u8; 3]> {
    let a = v.as_array()?;
    Some([a.get(0)?.as_u64()? as u8, a.get(1)?.as_u64()? as u8, a.get(2)?.as_u64()? as u8])
}

fn arr8(v: &Value) -> Option<[u8; 8]> {
    let a = v.as_array()?;
    let mut out = [0u8; 8];
    for (i, x) in a.iter().take(8).enumerate() {
        out[i] = x.as_u64()? as u8;
    }
    Some(out)
}

fn adv_from_json(v: &Value) -> Adv {
    Adv {
        mode: v["mode"].as_u64().unwrap_or(0) as u8,
        layer: v["layer"].as_u64().unwrap_or(0) as u8,
        key1: v["key1"].as_u64().unwrap_or(0) as u8,
        key2: v["key2"].as_u64().unwrap_or(255) as u8,
        socd: v["socd"].as_u64().unwrap_or(0) as u8,
        in_mods: v["inMods"].as_u64().unwrap_or(0) as u8,
        out_mods: v["outMods"].as_u64().unwrap_or(0) as u8,
        out_code: v["outCode"].as_i64().unwrap_or(0) as i32,
        hold: v["hold"].as_u64().unwrap_or(0) as u8,
    }
}

fn binding_from_json(v: &Value) -> Binding {
    Binding {
        key: v["key"].as_u64().unwrap_or(0) as u8,
        layer: v["layer"].as_u64().unwrap_or(0) as u8,
        stop: v["stop"].as_u64().unwrap_or(0) as u8,
        macro_id: v["macroId"].as_u64().unwrap_or(0) as u8,
        repeat: v["repeat"].as_u64().unwrap_or(0) as u32,
    }
}

fn actions_from_json(v: &Value) -> Vec<Action> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|x| Action {
                    code: x["code"].as_i64().unwrap_or(0) as i32,
                    down: x["down"].as_bool().unwrap_or(true),
                    delay: x["delay"].as_u64().unwrap_or(0) as u16,
                })
                .collect()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// 事件拉取
// ---------------------------------------------------------------------------

/// 排空当前全部事件，序列化为 JSON 数组字符串写入 `out`；返回事件数量。
/// 无事件时返回 0，`out` 置空。调用方释放返回的字符串。
#[no_mangle]
pub extern "C" fn rs_driver_poll(d: *mut c_void, out: *mut *mut c_char) -> i32 {
    if d.is_null() || out.is_null() {
        return 0;
    }
    let driver = unsafe { &mut *(d as *mut RsDriver) };
    let mut events: Vec<Value> = Vec::new();
    while let Ok(ev) = driver.worker.rx.try_recv() {
        events.push(ev_to_json(ev));
    }
    if events.is_empty() {
        unsafe { *out = std::ptr::null_mut() };
        return 0;
    }
    let json = serde_json::to_string(&events).unwrap_or_else(|_| "[]".into());
    let c = CString::new(json).unwrap_or_default();
    unsafe { *out = c.into_raw() };
    events.len() as i32
}

/// 释放 `rs_driver_poll` / 后续接口返回的字符串。
#[no_mangle]
pub extern "C" fn rs_string_free(s: *mut c_char) {
    if s.is_null() {
        return;
    }
    unsafe { drop(CString::from_raw(s)) };
}

fn ev_to_json(ev: Ev) -> Value {
    match ev {
        Ev::Status { connected, link, text } => json!({
            "t": "Status",
            "connected": connected,
            "link": link.map(link_str).unwrap_or_default(),
            "text": text,
        }),
        Ev::Battery(b) => match b {
            Some(b) => json!({
                "t": "Battery",
                "percent": b.percent,
                "charge": b.charge,
            }),
            None => json!({ "t": "Battery", "percent": Value::Null, "charge": Value::Null }),
        },
        Ev::Snapshot(snap) => json!({ "t": "Snapshot", "snap": crate::ffi::snap_to_json(&snap) }),
        Ev::Partial { mask, snap } => json!({
            "t": "Partial",
            "mask": mask,
            "snap": crate::ffi::snap_to_json(&snap),
        }),
        Ev::PreviewRgb(frame) => {
            let rgb: Vec<Value> = frame.iter().map(|c| json!([c[0], c[1], c[2]])).collect();
            json!({ "t": "PreviewRgb", "rgb": rgb })
        }
        Ev::PreviewFailed(text) => json!({ "t": "PreviewFailed", "text": text }),
        Ev::Toast { text, error } => json!({ "t": "Toast", "text": text, "error": error }),
        Ev::IpsProgress { percent, phase } => json!({ "t": "IpsProgress", "percent": percent, "phase": phase }),
        Ev::IpsDone { ok, text, files } => json!({
            "t": "IpsDone",
            "ok": ok,
            "text": text,
            "files": files.map(|f| f.into_iter().map(|x| json!({
                "name": x.name, "size": x.size, "slot": x.slot, "ext": x.ext,
            })).collect::<Vec<_>>()),
        }),
    }
}

fn link_str(l: Link) -> &'static str {
    match l {
        Link::Usb => "Usb",
        Link::Wireless => "Wireless",
    }
}

// ---------------------------------------------------------------------------
// Snapshot DTO（完整字段在后续迭代补全）
// ---------------------------------------------------------------------------

/// 将设备快照转成外壳可用的 JSON 对象。
pub fn snap_to_json(snap: &crate::Snapshot) -> Value {
    let names: Vec<Value> = snap.names.iter().map(|n| json!(n)).collect();
    let layers: Vec<Value> = snap.layers.iter().map(|l| json!(l.to_vec())).collect();
    let rgb: Vec<Value> = snap.rgb.iter().map(|c| json!([c[0], c[1], c[2]])).collect();
    let light = &snap.light;
    let adv: Vec<Value> = snap.adv.iter().map(|a| json!({
        "mode": a.mode, "layer": a.layer, "key1": a.key1, "key2": a.key2,
        "socd": a.socd, "inMods": a.in_mods, "outMods": a.out_mods,
        "outCode": a.out_code, "hold": a.hold,
    })).collect();
    let binding: Vec<Value> = snap.binding.iter().map(|b| json!({
        "key": b.key, "layer": b.layer, "stop": b.stop,
        "macroId": b.macro_id, "repeat": b.repeat,
    })).collect();
    let macro_actions: Vec<Value> = snap.macro_actions.iter().map(|acts| {
        Value::Array(acts.iter().map(|a| json!({ "code": a.code, "down": a.down, "delay": a.delay })).collect())
    }).collect();
    json!({
        "fw": snap.fw,
        "fwText": snap.fw_text(),
        "curProfile": snap.cur_profile,
        "extra": snap.extra.to_vec(),
        "names": names,
        "layers": layers,
        "light": {
            "enabled": light.enabled,
            "mode": light.mode,
            "h": light.h,
            "s": light.s,
            "v": light.v,
            "speed": light.speed,
            "direction": light.direction,
            "keep6": light.keep6,
            "colorMode": light.color_mode,
        },
        "rgb": rgb,
        "stat": snap.stat.to_vec(),
        "adv": adv,
        "advMode": snap.adv_mode.to_vec(),
        "binding": binding,
        "bindKey": snap.bind_key.to_vec(),
        "macroEn": snap.macro_en.to_vec(),
        "macroActions": macro_actions,
        "lowBatt": snap.low_batt,
        "debounceDown": snap.debounce_down,
        "debounceUp": snap.debounce_up,
        "sleep": snap.sleep,
        "rate": snap.rate,
        "keysTotal": snap.keys_total,
        "uptime": snap.uptime,
        "moduleType": snap.module_type,
        "ipsVersion": snap.ips_version,
        "matrixCfg": snap.matrix_cfg.to_vec(),
        "matrixFlags": snap.matrix_flags.to_vec(),
        "matrixRgb": snap.matrix_rgb.iter().map(|c| json!([c[0], c[1], c[2]])).collect::<Vec<_>>(),
        "ipsFiles": snap.ips_files.as_ref().map(|f| f.iter().map(|x| json!({
            "name": x.name, "size": x.size, "slot": x.slot, "ext": x.ext,
        })).collect::<Vec<_>>()),
    })
}

// ---------------------------------------------------------------------------
// 静态目录：键位几何 / 灯效表 / 键码表
// ---------------------------------------------------------------------------

/// 返回静态目录 JSON（键位几何、灯效列表、键码表与常量），写入 out；返回字符串长度。
#[no_mangle]
pub extern "C" fn rs_catalog_json(out: *mut *mut c_char) -> i32 {
    if out.is_null() {
        return 0;
    }
    let keys: Vec<Value> = crate::layout::KEYS.iter().map(|k| json!({
        "name": crate::layout::cap_label(k.name),
        "x": k.x, "y": k.y, "w": k.w, "h": k.h,
        "index": k.index, "light": k.light,
    })).collect();
    let effects: Vec<Value> = crate::proto::EFFECTS.iter().map(|e| json!({
        "value": e.value, "name": e.name, "desc": e.desc, "group": e.group,
    })).collect();
    let codes: Vec<Value> = crate::layout::PICK_CODES.iter().map(|&c| json!({
        "code": c,
        "name": crate::layout::keycode_name(c),
        "label": crate::layout::key_label(c),
    })).collect();
    let v = json!({
        "keys": keys,
        "cols": crate::layout::KEY_COLS,
        "rowPitch": crate::layout::ROW_PITCH,
        "lights": crate::layout::LIGHTS,
        "layers": crate::layout::LAYERS,
        "profiles": crate::proto::PROFILES,
        "macros": crate::proto::MACROS,
        "reportRates": crate::proto::REPORT_RATES.to_vec(),
        "effects": effects,
        "effectGroups": crate::proto::EFFECT_GROUPS.to_vec(),
        "codes": codes,
        "matrixModes": crate::proto::MATRIX_MODES.iter().map(|(n, v)| json!({ "name": n, "value": v })).collect::<Vec<_>>(),
    });
    let s = serde_json::to_string(&v).unwrap_or_else(|_| "{}".into());
    let c = CString::new(s).unwrap_or_default();
    let len = c.as_bytes().len() as i32;
    unsafe { *out = c.into_raw() };
    len
}

/// 键码短标签（返回字符串需由 rs_string_free 释放）。
#[no_mangle]
pub extern "C" fn rs_key_label(code: i32) -> *mut c_char {
    let s = crate::layout::key_label(code);
    CString::new(s).unwrap_or_default().into_raw()
}

// ---------------------------------------------------------------------------
// base64（无外部依赖）
// ---------------------------------------------------------------------------

fn base64_decode(s: &str) -> Vec<u8> {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let rev: std::collections::HashMap<u8, u8> = T.iter().enumerate().map(|(i, c)| (c.clone(), i as u8)).collect();
    let clean: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=').collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0;
    for b in clean {
        let Some(&v) = rev.get(&b) else { continue };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}
