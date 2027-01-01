//! Device worker: owns the HID handle, performs framed register I/O off the UI
//! thread and publishes immutable snapshots back to the interface.

use std::io::Write;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::hid::{self, Device, Link};
use crate::layout::{LAYERS, PHYS_KEYS};
use crate::proto::{self, reg, Adv, Binding, LightMode, Action, IpsFile, MACRO_BYTES, MACROS};

#[derive(Clone)]
pub struct Snapshot {
    pub fw: [u8; 4],
    pub cur_profile: u8,
    pub extra: [u8; 2],
    pub names: [String; 4],
    pub layers: [[u16; 84]; LAYERS],
    pub light: LightMode,
    pub rgb: [[u8; 3]; 82],
    pub stat: [u8; 82],
    pub adv: [Adv; proto::ADVANCED],
    pub adv_mode: [u8; proto::ADVANCED],
    pub binding: [Binding; proto::BINDINGS],
    pub bind_key: [u8; proto::BINDINGS],
    pub macro_en: [u8; MACROS],
    pub macro_actions: Vec<Vec<Action>>,
    pub debounce_down: u8,
    pub debounce_up: u8,
    pub sleep: [u16; 2],
    pub low_batt: u8,
    pub rate: u8,
    pub keys_total: u64,
    pub uptime: u64,
    /// ModLab module type read from 0x83: 0 none, 1 IPS colour screen, 2 dot-matrix screen.
    pub module_type: Option<u8>,
    /// IPS screen firmware version (u16, shown as vX.YY) when confirmed by the device.
    pub ips_version: Option<u16>,
    /// 7×7 dot-matrix lighting parameters (register 0x38).
    pub matrix_cfg: [u8; 8],
    /// Per-LED static override flags (register 0x37).
    pub matrix_flags: [u8; 49],
    /// Per-LED colour buffer (register 0x36).
    pub matrix_rgb: [[u8; 3]; 49],
    /// LCD screen directory (S1..S4). None = not read / failed, Some(vec![]) = empty.
    pub ips_files: Option<Vec<IpsFile>>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Snapshot {
            fw: [0; 4],
            cur_profile: 0,
            extra: [0; 2],
            names: Default::default(),
            layers: [[0u16; 84]; LAYERS],
            light: LightMode::default(),
            rgb: [[0u8; 3]; 82],
            stat: [0; 82],
            adv: [Adv::default(); proto::ADVANCED],
            adv_mode: [0; proto::ADVANCED],
            binding: [Binding::default(); proto::BINDINGS],
            bind_key: [0; proto::BINDINGS],
            macro_en: [0; MACROS],
            macro_actions: Vec::new(),
            debounce_down: 0,
            debounce_up: 0,
            sleep: [0; 2],
            low_batt: 0,
            rate: 0,
            keys_total: 0,
            uptime: 0,
            module_type: None,
            ips_version: None,
            matrix_cfg: [0; 8],
            matrix_flags: [0; 49],
            matrix_rgb: [[0; 3]; 49],
            ips_files: None,
        }
    }
}

impl Snapshot {
    pub fn fw_text(&self) -> String {
        let digits: Vec<String> = self.fw.iter().map(|b| format!("{}", b)).collect();
        format!("v{}", digits.join("."))
    }
    pub fn name(&self, idx: usize) -> String {
        let n = self.names.get(idx).cloned().unwrap_or_default();
        if n.trim().is_empty() {
            format!("配置 {}", idx + 1)
        } else {
            n
        }
    }
    pub fn macro_used(&self, slot: usize) -> bool {
        self.macro_actions.get(slot).map(|v| !v.is_empty()).unwrap_or(false)
    }
}

/// Lazy snapshot section bits.
pub const SEC_LAYERS: u8 = 1;
pub const SEC_ADV: u8 = 2;
pub const SEC_BIND: u8 = 4;
pub const SEC_MACRO: u8 = 8;
pub const SEC_WORKSHOP: u8 = 16;

pub enum Cmd {
    Rescan,
    Refresh,
    /// 系统热插拔/恢复通知：arrived=true 到达，false 移除；path 为设备接口路径。
    HidChanged { arrived: bool, path: String },
    /// 按需读取快照分区（位掩码见 SEC_*）。
    Ensure { mask: u8 },
    SetKey { layer: u8, idx: u8, code: i32 },
    ResetLayer { layer: u8 },
    SetLightMode(LightMode),
    /// 读取 0x3F 实时灯光帧（82 灯 RGB565），用于灯效页设备回读预览。
    ReadPreview,
    /// 写入 0x3F 实时整帧（164 字节 RGB565），用于音乐律动等 PC 端灯效。
    RealtimePacket(Box<[u8; 164]>),
    SetKeyColor { light: u8, rgb: [u8; 3] },
    ClearKeyColor { light: u8 },
    SetAdv { slot: u8, adv: Adv },
    SetBinding { slot: u8, binding: Binding },
    SetMacro { slot: u8, actions: Vec<Action> },
    SetSleep { light_min: u16, deep_min: u16 },
    SetDebounce { down: u8, up: u8 },
    SetRate(u8),
    SetProfile(u8),
    SetProfileName { idx: u8, name: String },
    SetLowBatt(u8),
    SetMatrixEffect([u8; 8]),
    /// Write colours (Some) or restore dynamic (None) for the given LED indices.
    SetMatrixColor { indices: Vec<u8>, rgb: Option<[u8; 3]> },
    /// Upload a prepared BIN/GIF wallpaper into slot S1..S4.
    IpsUpload { slot: u8, ext: String, data: Vec<u8>, allow_reclaim: bool },
    /// Delete all files in slot S1..S4.
    IpsDelete { slot: u8 },
}

pub enum Ev {
    Status { connected: bool, link: Option<Link>, text: String },
    Snapshot(Box<Snapshot>),
    /// 按需加载的快照分区：只覆盖 mask 指示的字段。
    Partial { mask: u8, snap: Box<Snapshot> },
    /// Battery level / charging state from `BE BB` telemetry.
    Battery(Option<proto::Battery>),
    /// 实时灯光帧（82 灯 RGB）。
    PreviewRgb(Box<[[u8; 3]; 82]>),
    /// 实时预览读取失败（寄存器不支持或超时）。
    PreviewFailed(String),
    Toast { text: String, error: bool },
    /// LCD upload progress: phase 0 uploading, 1 verifying, 2 reading slots.
    IpsProgress { percent: u8, phase: u8 },
    /// LCD operation finished; files is the refreshed directory when available.
    IpsDone { ok: bool, text: String, files: Option<Vec<IpsFile>> },
}

pub struct Worker {
    pub tx: Sender<Cmd>,
    pub rx: Receiver<Ev>,
}

const BATT_REPLY_TIMEOUT: Duration = Duration::from_millis(360);
const BATT_POLL_IDLE: Duration = Duration::from_secs(5);
const BATT_POLL_CHARGING: Duration = Duration::from_secs(2);
const BATT_POLL_RETRY: Duration = Duration::from_secs(3);
const BATT_IDLE_SLICE: Duration = Duration::from_millis(500);
const BATT_LOG_LIMIT: u64 = 2 * 1024 * 1024;

struct Session {
    dev: Device,
    link: Link,
    ips_files: Option<Vec<IpsFile>>,
    loaded: u8,
    module_type: Option<u8>,
    /// True while the 14-byte extended battery query is still being tried;
    /// falls back to the standard 6/10-byte query for the rest of the session.
    battery_extended: bool,
    /// True once a 14-byte extended reply has been accepted this session, so a
    /// transient timeout never permanently downgrades a supported keyboard.
    battery_ext_confirmed: bool,
}

impl Session {
    fn read_block(&self, id: u8, off: u16, len: u16, elem: u16) -> Result<Vec<u8>, String> {
        let mut out = Vec::with_capacity(len as usize);
        let mut cur = off;
        let mut left = len;
        while left > 0 {
            let mut chunk = left.min(proto::MAX_CHUNK as u16);
            if elem > 1 {
                chunk -= chunk % elem;
                if chunk == 0 {
                    chunk = elem;
                }
            }
            let frame = proto::build_read(id, cur, chunk);
            let mut data = None;
            for _ in 0..3 {
                self.dev.write_report(&frame, 500)?;
                let deadline = std::time::Instant::now() + std::time::Duration::from_millis(700);
                loop {
                    if std::time::Instant::now() > deadline {
                        break;
                    }
                    match self.dev.read_report(200) {
                        Ok(Some(buf)) => {
                            if let Some(d) = proto::parse_read(&buf, id, cur) {
                                data = Some(d);
                                break;
                            }
                        }
                        Ok(None) => {}
                        Err(e) => return Err(e),
                    }
                }
                if data.is_some() {
                    break;
                }
            }
            let d = data.ok_or_else(|| format!("读取寄存器 0x{:02X} 超时", id))?;
            if d.len() as u16 != chunk {
                return Err(format!("寄存器 0x{:02X} 返回长度异常", id));
            }
            out.extend_from_slice(&d);
            cur = cur.wrapping_add(chunk);
            left -= chunk;
        }
        Ok(out)
    }

    /// 单次读取 0x3F 实时灯光帧，失败时不重试，避免轮询阻塞界面。
    fn read_preview_frame(&self) -> Result<[[u8; 3]; 82], String> {
        let frame = proto::build_read(reg::LIGHT_PREVIEW, 0, 164);
        self.dev.write_report(&frame, 300)?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(260);
        loop {
            if std::time::Instant::now() > deadline {
                break;
            }
            match self.dev.read_report(90) {
                Ok(Some(buf)) => {
                    if let Some(d) = proto::parse_read(&buf, reg::LIGHT_PREVIEW, 0) {
                        if d.len() != 164 {
                            return Err("实时预览返回长度异常".into());
                        }
                        return Ok(crate::lightfx::decode_preview(&d));
                    }
                }
                Ok(None) => {}
                Err(e) => return Err(e),
            }
        }
        Err("实时预览读取超时".into())
    }

    /// Send one battery query and wait for an accepted `BE BB` frame.
    /// With `want_ext`, only a 14-byte frame counts as the reply; shorter
    /// unsolicited push frames seen meanwhile are logged and skipped so they
    /// cannot falsely mark extended queries as unsupported.
    fn query_battery(&self, frame: &[u8], want_ext: bool) -> Result<Option<proto::Battery>, String> {
        self.dev.write_report(frame, 300)?;
        let deadline = Instant::now() + BATT_REPLY_TIMEOUT;
        loop {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let wait = (deadline - now).as_millis().clamp(1, 90) as u32;
            match self.dev.read_report(wait) {
                Ok(Some(buf)) => {
                    if let Some(b) = proto::parse_battery(&buf) {
                        if want_ext && b.raw.is_none() {
                            log_battery("push-during-ext", self.link, &b);
                            continue;
                        }
                        return Ok(Some(b));
                    }
                }
                Ok(None) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(None)
    }

    /// Query battery telemetry. Prefer the extended 14-byte reply (raw
    /// measurements for calibration); if the device only answers the standard
    /// query, fall back once and stay on standard frames for this session.
    /// `Ok(None)` means no accepted reply within the short timeout (busy
    /// keyboard); transport errors are returned as Err so the worker drops
    /// the session and reconnects.
    fn read_battery(&mut self) -> Result<Option<proto::Battery>, String> {
        if self.battery_extended {
            let q = proto::build_battery_query_ext();
            if let Some(b) = self.query_battery(&q, true)? {
                self.battery_ext_confirmed = true;
                log_battery("query-ext", self.link, &b);
                return Ok(Some(b));
            }
            if !self.battery_ext_confirmed {
                // Never received a 14B frame in this session: treat extended
                // queries as unsupported and stop paying two timeouts per poll.
                self.battery_extended = false;
            }
        }
        let q = proto::build_battery_query();
        if let Some(b) = self.query_battery(&q, false)? {
            let src = match b.frame_len {
                14 => "query-std-14",
                10 => "query-std-10",
                _ => "query-std-6",
            };
            log_battery(src, self.link, &b);
            return Ok(Some(b));
        }
        Ok(None)
    }

    /// Drain pending HID input reports while idle and return any unsolicited
    /// `BB` battery pushes. No query is sent, so this adds zero traffic.
    fn poll_battery_pushes(&self) -> Result<Vec<proto::Battery>, String> {
        let mut out = Vec::new();
        for _ in 0..8 {
            match self.dev.read_report(0) {
                Ok(Some(buf)) => {
                    if let Some(b) = proto::parse_battery(&buf) {
                        let src = match b.frame_len {
                            14 => "push-14",
                            10 => "push-10",
                            _ => "push-6",
                        };
                        log_battery(src, self.link, &b);
                        out.push(b);
                    }
                }
                Ok(None) => break,
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }

    fn write_block(&self, id: u8, off: u16, data: &[u8], elem: u16) -> Result<(), String> {
        let mut cur = off;
        let mut pos = 0usize;
        while pos < data.len() {
            let mut n = (data.len() - pos).min(proto::MAX_CHUNK);
            if elem > 1 {
                n -= n % elem as usize;
                if n == 0 {
                    n = elem as usize;
                }
            }
            let frame = proto::build_write(id, cur, &data[pos..pos + n]);
            let mut ok = false;
            let mut last = String::new();
            for _ in 0..3 {
                self.dev.write_report(&frame, 500)?;
                let deadline = std::time::Instant::now() + std::time::Duration::from_millis(600);
                loop {
                    if std::time::Instant::now() > deadline {
                        break;
                    }
                    match self.dev.read_report(150) {
                        Ok(Some(buf)) => {
                            if let Some((cmd, status)) = proto::parse_ack(&buf) {
                                if cmd == proto::CMD_WRITE {
                                    if status == 0 {
                                        ok = true;
                                    } else {
                                        last = format!("设备拒绝写入（状态 {}）", status);
                                    }
                                    break;
                                }
                            }
                        }
                        Ok(None) => {}
                        Err(e) => return Err(e),
                    }
                }
                if ok || !last.is_empty() {
                    break;
                }
            }
            if !ok {
                return Err(if last.is_empty() { "写入无应答".into() } else { last });
            }
            pos += n;
            cur = cur.wrapping_add(n as u16);
        }
        Ok(())
    }


    // ------------------------------------------------------------ LCD colour screen

    fn ips_ack_until(&self, deadline: std::time::Instant) -> Result<(u8, u8, u16), String> {
        loop {
            let now = std::time::Instant::now();
            if now >= deadline {
                return Err("等待屏幕响应超时".into());
            }
            let wait = (deadline - now).min(std::time::Duration::from_millis(6));
            match self.dev.read_report(wait.as_millis().max(1) as u32) {
                Ok(Some(buf)) => {
                    if let Some(a) = proto::parse_ips_ack(&buf) {
                        return Ok(a);
                    }
                }
                Ok(None) => {}
                Err(e) => return Err(e),
            }
        }
    }

    fn ips_wait(&self, sub: u8, seq: Option<u16>, timeout_ms: u64) -> Result<(u8, u16), String> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms);
        loop {
            let (asub, status, value) = self.ips_ack_until(deadline)?;
            if asub != sub {
                continue;
            }
            if status == proto::IPS_WAIT {
                continue;
            }
            if let Some(expected) = seq {
                if sub == proto::IPS_DATA
                    && status != proto::IPS_NO_IPS
                    && status != proto::IPS_NO_FS
                    && value != expected
                {
                    // stale ACK from an earlier packet
                    continue;
                }
            }
            return Ok((status, value));
        }
    }

    fn ips_command(
        &self,
        sub: u8,
        a: u8,
        b: u8,
        c: u8,
        data: &[u8],
        timeout_ms: u64,
        seq: Option<u16>,
    ) -> Result<(u8, u16), String> {
        let frame = proto::build_ips(sub, a, b, c, data);
        self.dev.write_report(&frame, 800)?;
        self.ips_wait(sub, seq, timeout_ms)
    }

    fn ips_abort(&self) {
        let frame = proto::build_ips(proto::IPS_ABORT, 0, 0, 0, &[]);
        let _ = self.dev.write_report(&frame, 500);
        let _ = self.ips_ack_until(
            std::time::Instant::now() + std::time::Duration::from_millis(200),
        );
    }

    fn ips_list(&self) -> Result<Vec<IpsFile>, String> {
        let (st, val) = self.ips_command(proto::IPS_INFO, 0, 0, 0, &[], 3000, None)?;
        if st == proto::IPS_NO_FILE {
            return Ok(Vec::new());
        }
        if st != proto::IPS_OK {
            return Err(format!("读取屏幕槽位失败：{}", proto::ips_status_text(st)));
        }
        let total = (val & 0xFF) as usize;
        let lines = (val >> 8) as usize;
        if total == 0 {
            if lines != 0 {
                return Err("屏幕文件列表长度无效".into());
            }
            return Ok(Vec::new());
        }
        let mut raw = vec![0u8; total];
        let mut off = 0usize;
        while off < total {
            let (st, val) = self.ips_command(proto::IPS_LIST, off as u8, 0, 0, &[], 3000, None)?;
            if st != proto::IPS_OK {
                return Err(format!("读取屏幕列表失败：{}", proto::ips_status_text(st)));
            }
            raw[off] = (val & 0xFF) as u8;
            if off + 1 < total {
                raw[off + 1] = (val >> 8) as u8;
            }
            off += 2;
        }
        proto::parse_ips_list(&raw, lines)
    }

    fn ips_upload<F: FnMut(u8, u8)>(
        &self,
        slot: u8,
        ext: &str,
        data: &[u8],
        allow_reclaim: bool,
        progress: &mut F,
    ) -> Result<(Option<Vec<IpsFile>>, bool), String> {
        if !(1..=4).contains(&slot) {
            return Err("屏幕槽位无效".into());
        }
        if ext != "BIN" && ext != "GIF" {
            return Err("屏幕文件格式无效".into());
        }
        if data.is_empty() || (ext == "BIN" && data.len() != proto::IPS_BIN_BYTES) {
            return Err("屏幕文件长度无效".into());
        }
        if data.len() > 65536 * proto::IPS_CHUNK {
            return Err("屏幕文件过大".into());
        }

        // Preflight query is diagnostic only, like the official driver: a
        // timeout is tolerated, a definite "no screen" aborts early.
        match self.ips_command(proto::IPS_QUERY, 0, 0, 0, &[], 2000, None) {
            Ok((proto::IPS_NO_IPS, _)) => return Err("未检测到液晶彩屏模块".into()),
            _ => {}
        }

        let dir = self.ips_list()?;
        let occupied = dir.iter().any(|f| f.slot == Some(slot));
        if occupied && !allow_reclaim {
            return Err("目标槽位已有素材，请确认替换".into());
        }

        let payload = proto::ips_begin_payload(slot, ext, data);
        let (st, val) = self.ips_command(proto::IPS_BEGIN, 0, 0, allow_reclaim as u8, &payload, 6000, None)?;
        if st != proto::IPS_OK && st != proto::IPS_REPLACED {
            if st == proto::IPS_SPACE {
                return Err(format!("屏幕空间不足（剩余 {} KB）", val));
            }
            return Err(format!("屏幕准备写入失败：{}", proto::ips_status_text(st)));
        }

        let total = data.len();
        let packets = (total + proto::IPS_CHUNK - 1) / proto::IPS_CHUNK;
        let mut last_pct = 255u8;
        for seq in 0..packets {
            let start = seq * proto::IPS_CHUNK;
            let end = (start + proto::IPS_CHUNK).min(total);
            let chunk = &data[start..end];
            let mut ok = false;
            let mut last_msg = String::new();
            let mut attempt = 0;
            while attempt < 4 {
                attempt += 1;
                match self.ips_command(
                    proto::IPS_DATA,
                    (seq & 0xFF) as u8,
                    (seq >> 8) as u8,
                    0,
                    chunk,
                    2000,
                    Some(seq as u16),
                ) {
                    Ok((proto::IPS_OK, _)) => {
                        ok = true;
                        break;
                    }
                    Ok((s, _)) if s == proto::IPS_SUM || s == proto::IPS_BUSY => {
                        last_msg = format!("屏幕数据包重试失败：{}", proto::ips_status_text(s));
                    }
                    Ok((s, _)) => {
                        last_msg = format!("屏幕数据包写入失败：{}", proto::ips_status_text(s));
                        break;
                    }
                    Err(e) => {
                        last_msg = e;
                    }
                }
            }
            if !ok {
                self.ips_abort();
                return Err(if last_msg.is_empty() {
                    "屏幕数据包重试失败".into()
                } else {
                    last_msg
                });
            }
            let pct = (((end as f64) / (total as f64)) * 99.0).floor() as u8;
            if pct != last_pct {
                last_pct = pct;
                progress(pct, 0);
            }
        }

        let crc = proto::ips_crc16(data).to_le_bytes();
        let (st, _) = self.ips_command(proto::IPS_END, 0, 0, 0, &crc, 4000, None)?;
        if st != proto::IPS_OK {
            self.ips_abort();
            return Err(format!("屏幕校验失败：{}", proto::ips_status_text(st)));
        }
        progress(100, 1);
        progress(100, 2);
        match self.ips_list() {
            Ok(files) => {
                let verified = files.iter().any(|f| {
                    f.slot == Some(slot) && f.ext.as_deref() == Some(ext) && f.size == total as u32
                });
                Ok((Some(files), verified))
            }
            Err(_) => Ok((None, false)),
        }
    }

    fn ips_delete(&mut self, slot: u8) -> Result<Vec<IpsFile>, String> {
        if !(1..=4).contains(&slot) {
            return Err("屏幕槽位无效".into());
        }
        let dir = self.ips_list()?;
        if !dir.iter().any(|f| f.slot == Some(slot)) {
            return Err(format!("壁纸 S{} 当前为空", slot));
        }
        let (st, _) = self.ips_command(proto::IPS_REMOVE, slot, 0, 0, &[], 4000, None)?;
        if st != proto::IPS_OK && st != proto::IPS_NO_FILE {
            return Err(format!("删除壁纸失败：{}", proto::ips_status_text(st)));
        }
        let after = self.ips_list()?;
        if after.iter().any(|f| f.slot == Some(slot)) {
            return Err("删除后的槽位仍有文件，请刷新核对".into());
        }
        Ok(after)
    }

    fn read_core_snapshot(&mut self) -> Result<Snapshot, String> {
        let mut s = Snapshot::default();
        let fw = self.read_block(reg::FIRMWARE, 0, 4, 1)?;
        s.fw.copy_from_slice(&fw);
        s.cur_profile = self.read_block(reg::CUR_PROFILE, 0, 1, 1)?[0].min(3);
        let extra = self.read_block(reg::EXTRA_PROFILE, 0, 2, 1)?;
        s.extra.copy_from_slice(&extra);

        let names = self.read_block(reg::PROFILE_NAME, 0, 64 * 4, 64)?;
        for i in 0..4 {
            let raw = &names[i * 64..(i + 1) * 64];
            let end = raw.iter().position(|b| *b == 0).unwrap_or(64);
            let text = if end >= 2 && raw[1] == 0 {
                let units: Vec<u16> = raw[..end - end % 2]
                    .chunks(2)
                    .map(|c| u16::from_le_bytes([c[0], c.get(1).copied().unwrap_or(0)]))
                    .collect();
                String::from_utf16_lossy(&units)
            } else {
                String::from_utf8_lossy(&raw[..end]).to_string()
            };
            s.names[i] = text.trim().to_string();
        }

        let eff = self.read_block(reg::LIGHT_EFFECT, 0, 8, 1)?;
        s.light = LightMode::parse(&eff);
        let rgb = self.read_block(reg::LIGHT_RGB, 0, 246, 3)?;
        for i in 0..82 {
            s.rgb[i] = [rgb[3 * i], rgb[3 * i + 1], rgb[3 * i + 2]];
        }
        let stat = self.read_block(reg::LIGHT_STATIC, 0, 82, 1)?;
        s.stat.copy_from_slice(&stat);

        s.debounce_down = self.read_block(reg::DEBOUNCE_DOWN, 0, 81, 1)?[0];
        s.debounce_up = self.read_block(reg::DEBOUNCE_UP, 0, 81, 1)?[0];
        let sl = self.read_block(reg::SLEEP, 0, 4, 2)?;
        s.sleep = [
            u16::from_le_bytes([sl[0], sl[1]]),
            u16::from_le_bytes([sl[2], sl[3]]),
        ];
        s.low_batt = self.read_block(reg::LOW_BATT, 0, 1, 1)?[0];
        s.rate = self.read_block(reg::REPORT_RATE, 0, 1, 1)?[0].min(3);
        let kt = self.read_block(reg::KEYS_TOTAL, 0, 8, 1)?;
        s.keys_total = u64::from_le_bytes(kt[..8].try_into().unwrap());
        let up = self.read_block(reg::UPTIME, 0, 8, 1)?;
        s.uptime = u64::from_le_bytes(up[..8].try_into().unwrap());

        // Module type is needed by every page (工坊 entry, layout decisions);
        // the heavier matrix data and IPS directory load lazily on demand.
        s.module_type = self.read_block(proto::MODULE_TYPE, 0, 1, 1).ok().map(|v| v[0]);
        if s.module_type == Some(1) {
            if let Ok(v) = self.read_block(proto::IPS_VERSION, 0, 3, 1) {
                if v.len() == 3 {
                    let ver = u16::from_le_bytes([v[1], v[2]]);
                    match v[0] {
                        0 if ver == 0 => {}
                        1 if ver != 0 => s.ips_version = Some(ver),
                        2 => s.module_type = None,
                        _ => {}
                    }
                }
            }
        }
        Ok(s)
    }

    fn read_section(&mut self, mask: u8) -> Result<(u8, Snapshot), String> {
        let mut s = Snapshot::default();
        let mut done = 0u8;
        if mask & SEC_LAYERS != 0 {
            for l in 0..LAYERS {
                let raw = self.read_block(reg::KEY_FIRST + l as u8, 0, 168, 2)?;
                for i in 0..84 {
                    s.layers[l][i] = u16::from_le_bytes([raw[2 * i], raw[2 * i + 1]]);
                }
            }
            done |= SEC_LAYERS;
        }
        if mask & SEC_ADV != 0 {
            let adv_mode = self.read_block(reg::ADV_MODE, 0, 40, 1)?;
            s.adv_mode.copy_from_slice(&adv_mode);
            let adv = self.read_block(reg::ADV_DATA, 0, 480, 12)?;
            for i in 0..40 {
                s.adv[i] = Adv::parse(&adv[i * 12..i * 12 + 12]);
            }
            done |= SEC_ADV;
        }
        if mask & SEC_BIND != 0 {
            let bk = self.read_block(reg::BIND_KEY, 0, 40, 1)?;
            s.bind_key.copy_from_slice(&bk);
            let bd = self.read_block(reg::BIND_DATA, 0, 320, 8)?;
            for i in 0..40 {
                s.binding[i] = Binding::parse(&bd[i * 8..i * 8 + 8]);
            }
            done |= SEC_BIND;
        }
        if mask & SEC_MACRO != 0 {
            let en = self.read_block(reg::MACRO_ENABLE, 0, 20, 1)?;
            s.macro_en.copy_from_slice(&en);
            let cnt = self.read_block(reg::MACRO_COUNT, 0, 40, 2)?;
            let off = self.read_block(reg::MACRO_OFFSET, 0, 40, 2)?;
            let area = self.read_block(reg::MACRO_DATA, 0, MACRO_BYTES as u16, 1)?;
            s.macro_actions = Vec::with_capacity(MACROS);
            for m in 0..MACROS {
                let n = u16::from_le_bytes([cnt[2 * m], cnt[2 * m + 1]]) as usize;
                let o = u16::from_le_bytes([off[2 * m], off[2 * m + 1]]) as usize;
                let mut list = Vec::new();
                for a in 0..n.min(1024) {
                    let p = o + a * 5;
                    if p + 5 <= area.len() {
                        list.push(Action::parse(&area[p..p + 5]));
                    }
                }
                s.macro_actions.push(list);
            }
            done |= SEC_MACRO;
        }
        if mask & SEC_WORKSHOP != 0 {
            match self.module_type {
                Some(1) => {
                    self.ips_files = self.ips_list().ok();
                    s.ips_files = self.ips_files.clone();
                }
                Some(2) => {
                    if let Ok(rgb) = self.read_block(reg::MATRIX_RGB, 0, 147, 3) {
                        for i in 0..49 {
                            s.matrix_rgb[i] = [rgb[3 * i], rgb[3 * i + 1], rgb[3 * i + 2]];
                        }
                    }
                    if let Ok(flags) = self.read_block(reg::MATRIX_STATIC, 0, 49, 1) {
                        s.matrix_flags.copy_from_slice(&flags);
                    }
                    if let Ok(cfg) = self.read_block(reg::MATRIX_EFFECT, 0, 8, 1) {
                        s.matrix_cfg.copy_from_slice(&cfg);
                    }
                }
                _ => {}
            }
            done |= SEC_WORKSHOP;
        }
        Ok((done & mask, s))
    }
}
fn connect(preferred: &mut Option<hid::Info>) -> Option<Session> {
    if let Some(info) = preferred.as_ref() {
        if let Some(dev) = Device::open(info) {
            return Some(Session {
                dev,
                link: info.link,
                ips_files: None,
                loaded: 0,
                module_type: None,
                battery_extended: true,
                battery_ext_confirmed: false,
            });
        }
    }
    *preferred = None;
    let list = hid::enumerate();
    let pick = list
        .iter()
        .find(|i| i.link == Link::Usb)
        .or_else(|| list.iter().find(|i| i.link == Link::Wireless))?;
    let dev = Device::open(pick)?;
    *preferred = Some(hid::Info {
        path: pick.path.clone(),
        product: pick.product.clone(),
        link: pick.link,
        input_len: pick.input_len,
        output_len: pick.output_len,
    });
    Some(Session {
        dev,
        link: pick.link,
        ips_files: None,
        loaded: 0,
        module_type: None,
        battery_extended: true,
        battery_ext_confirmed: false,
    })
}

fn collect_pending(
    rx: &Receiver<Cmd>,
    queue: &mut std::collections::VecDeque<Cmd>,
    rt: &mut Option<Box<[u8; 164]>>,
) {
    while let Ok(c) = rx.try_recv() {
        match c {
            Cmd::RealtimePacket(f) => *rt = Some(f),
            _ => queue.push_back(c),
        }
    }
}

pub fn spawn() -> Worker {
    let (cmd_tx, cmd_rx) = channel::<Cmd>();
    let (ev_tx, ev_rx) = channel::<Ev>();
    std::thread::spawn(move || loop {
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&cmd_rx, &ev_tx)));
        match res {
            Ok(()) => break,
            Err(_) => {
                let _ = ev_tx.send(Ev::Status {
                    connected: false,
                    link: None,
                    text: "设备通道异常，正在重启…".into(),
                });
                let _ = ev_tx.send(Ev::Toast {
                    text: "设备通道异常，已自动重启".into(),
                    error: true,
                });
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
        }
    });
    Worker { tx: cmd_tx, rx: ev_rx }
}

fn next_battery_at(b: Option<proto::Battery>) -> Instant {
    let wait = match b {
        Some(b) if b.charge == 2 => BATT_POLL_CHARGING,
        Some(_) => BATT_POLL_IDLE,
        None => BATT_POLL_RETRY,
    };
    Instant::now() + wait
}

/// Append one battery frame to `%LOCALAPPDATA%\Rainy75Driver\battery.log`
/// for later calibration. The file rotates to `battery.log.1` at 2 MiB.
fn log_battery(src: &str, link: Link, b: &proto::Battery) {
    let Some(dir) = crate::swcfg::config_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("battery.log");
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > BATT_LOG_LIMIT {
            let old = dir.join("battery.log.1");
            let _ = std::fs::remove_file(&old);
            let _ = std::fs::rename(&path, &old);
        }
    }
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let t_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let link_s = match link {
        Link::Usb => "usb",
        Link::Wireless => "2.4g",
    };
    let n = (b.frame_len as usize).min(b.frame.len());
    let hex = b.frame[..n]
        .iter()
        .map(|x| format!("{:02X}", x))
        .collect::<Vec<_>>()
        .join(" ");
    let raw = match b.raw {
        Some(r) => format!(
            " cur={} volt={} meas={} ir={}",
            r.current, r.voltage, r.measured, r.internal_resistance
        ),
        None => String::new(),
    };
    let _ = writeln!(
        f,
        "t_ms={} link={} src={} len={} pct={} charge={}{} hex={}",
        t_ms, link_s, src, b.frame_len, b.percent, b.charge, raw, hex
    );
}

fn run(cmd_rx: &Receiver<Cmd>, ev_tx: &Sender<Ev>) {
    let mut session: Option<Session> = None;
    let mut next_batt = std::time::Instant::now();
    let mut queue: std::collections::VecDeque<Cmd> = std::collections::VecDeque::new();
    let mut rt: Option<Box<[u8; 164]>> = None;
    let mut preferred: Option<hid::Info> = None;
    loop {
        if session.is_none() {
            match connect(&mut preferred) {
                Some(mut s) => {
                    let link = s.link;
                    let product = format!("{}", link.label());
                    let core = s.read_core_snapshot();
                    match core {
                        Ok(snap) => {
                            s.module_type = snap.module_type;
                            s.loaded = 0;
                            s.ips_files = None;
                            session = Some(s);
                            let _ = ev_tx.send(Ev::Status {
                                connected: true,
                                link: Some(link),
                                text: product,
                            });
                            let _ = ev_tx.send(Ev::Snapshot(Box::new(snap)));
                        }
                        Err(e) => {
                            preferred = None;
                            let _ = ev_tx.send(Ev::Toast { text: e, error: true });
                        }
                    }
                    let batt_res = session.as_mut().map(|s| s.read_battery());
                    if let Some(res) = batt_res {
                        match res {
                            Ok(Some(b)) => {
                                let _ = ev_tx.send(Ev::Battery(Some(b)));
                                next_batt = next_battery_at(Some(b));
                            }
                            Ok(None) => {
                                next_batt = next_battery_at(None);
                            }
                            Err(e) => {
                                let _ = ev_tx.send(Ev::Toast {
                                    text: format!("设备连接已断开：{}", e),
                                    error: true,
                                });
                                session = None;
                                preferred = None;
                            }
                        }
                    }
                }
                None => {
                    let _ = ev_tx.send(Ev::Status {
                        connected: false,
                        link: None,
                        text: "未检测到 Rainy75 V2".into(),
                    });
                }
            }
        }

        collect_pending(cmd_rx, &mut queue, &mut rt);
        let cmd = if let Some(c) = queue.pop_front() {
            // A queued realtime frame from before a configuration command must
            // not override that command after it executes.
            rt = None;
            c
        } else if let Some(f) = rt.take() {
            Cmd::RealtimePacket(f)
        } else {
            let wait = if session.is_some() {
                next_batt
                    .saturating_duration_since(Instant::now())
                    .min(BATT_IDLE_SLICE)
                    .max(Duration::from_millis(1))
            } else {
                Duration::from_millis(1800)
            };
            match cmd_rx.recv_timeout(wait) {
                Ok(c) => {
                    match c {
                        Cmd::RealtimePacket(f) => rt = Some(f),
                        _ => queue.push_back(c),
                    }
                    collect_pending(cmd_rx, &mut queue, &mut rt);
                    if let Some(c) = queue.pop_front() {
                        rt = None;
                        c
                    } else if let Some(f) = rt.take() {
                        Cmd::RealtimePacket(f)
                    } else {
                        continue;
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if session.is_none() {
                        continue;
                    }
                    // Drain unsolicited BB pushes first; they are free samples and
                    // keep the HID input queue clear while idle.
                    let pushes = session.as_ref().map(|s| s.poll_battery_pushes());
                    if let Some(res) = pushes {
                        match res {
                            Ok(list) => {
                                if let Some(b) = list.into_iter().last() {
                                    let _ = ev_tx.send(Ev::Battery(Some(b)));
                                }
                            }
                            Err(e) => {
                                let _ = ev_tx.send(Ev::Toast {
                                    text: format!("设备连接已断开：{}", e),
                                    error: true,
                                });
                                session = None;
                                preferred = None;
                                continue;
                            }
                        }
                    }
                    if Instant::now() >= next_batt {
                        let batt_res = session.as_mut().map(|s| s.read_battery());
                        match batt_res {
                            Some(Ok(Some(b))) => {
                                let _ = ev_tx.send(Ev::Battery(Some(b)));
                                next_batt = next_battery_at(Some(b));
                            }
                            Some(Ok(None)) => {
                                // Busy keyboard / no accepted reply: keep the last
                                // shown value and retry shortly instead of clearing.
                                next_batt = next_battery_at(None);
                            }
                            Some(Err(e)) => {
                                let _ = ev_tx.send(Ev::Toast {
                                    text: format!("设备连接已断开：{}", e),
                                    error: true,
                                });
                                session = None;
                                preferred = None;
                            }
                            None => {}
                        }
                    }
                    continue;
                }
                Err(_) => return,
            }
        };

        if let Cmd::Ensure { mask } = &cmd {
            let mask = *mask;
            let mut drop_session = false;
            if let Some(s) = session.as_mut() {
                let missing = mask & !s.loaded;
                if missing != 0 {
                    match s.read_section(missing) {
                        Ok((done, snap)) => {
                            s.loaded |= done;
                            let _ = ev_tx.send(Ev::Partial {
                                mask: done,
                                snap: Box::new(snap),
                            });
                        }
                        Err(e) => {
                            drop_session = is_transport_error(&e);
                            let _ = ev_tx.send(Ev::Toast { text: e, error: true });
                        }
                    }
                }
            }
            if drop_session {
                session = None;
                preferred = None;
            }
            continue;
        }
        if let Cmd::HidChanged { arrived, path } = &cmd {
            if *arrived {
                if session.is_none() {
                    // Arrival while disconnected: jump to the top and connect now.
                    continue;
                }
            } else {
                let gone = match session.as_ref() {
                    Some(s) => {
                        hid::same_path(&s.dev.path, path) || !hid::device_exists(&s.dev.path)
                    }
                    None => false,
                };
                if gone {
                    session = None;
                    preferred = None;
                    let _ = ev_tx.send(Ev::Status {
                        connected: false,
                        link: None,
                        text: "未检测到 Rainy75 V2".into(),
                    });
                    continue;
                }
            }
            continue;
        }
        let need_conn = matches!(cmd, Cmd::Rescan | Cmd::Refresh);
        if session.is_none() && !need_conn {
            let _ = ev_tx.send(Ev::Toast { text: "设备未连接".into(), error: true });
            continue;
        }
        if matches!(cmd, Cmd::Rescan) {
            session = None;
            continue;
        }
        let Some(s) = session.as_mut() else { continue };
        if let Cmd::IpsUpload { slot, ext, data, allow_reclaim } = &cmd {
            let _ = ev_tx.send(Ev::IpsProgress { percent: 0, phase: 0 });
            let mut prog = |percent: u8, phase: u8| {
                let _ = ev_tx.send(Ev::IpsProgress { percent, phase });
            };
            match s.ips_upload(*slot, ext, data, *allow_reclaim, &mut prog) {
                Ok((files, verified)) => {
                    if let Some(f) = &files {
                        s.ips_files = Some(f.clone());
                    } else {
                        s.ips_files = None;
                    }
                    let text = if verified {
                        format!("已同步到壁纸 S{}", slot)
                    } else {
                        "键盘已确认上传，请查看键盘屏幕".to_string()
                    };
                    let _ = ev_tx.send(Ev::IpsDone { ok: true, text, files });
                }
                Err(e) => {
                    if is_transport_error(&e) {
                        session = None;
                        preferred = None;
                    }
                    let _ = ev_tx.send(Ev::IpsDone { ok: false, text: e, files: None });
                }
            }
            continue;
        }
        if let Cmd::IpsDelete { slot } = &cmd {
            match s.ips_delete(*slot) {
                Ok(files) => {
                    s.ips_files = Some(files.clone());
                    let text = format!("S{} 中的素材已删除", slot);
                    let _ = ev_tx.send(Ev::IpsDone { ok: true, text, files: Some(files) });
                }
                Err(e) => {
                    if is_transport_error(&e) {
                        session = None;
                        preferred = None;
                    }
                    let _ = ev_tx.send(Ev::IpsDone { ok: false, text: e, files: None });
                }
            }
            continue;
        }
        if matches!(cmd, Cmd::ReadPreview) {
            match s.read_preview_frame() {
                Ok(rgb) => {
                    let _ = ev_tx.send(Ev::PreviewRgb(Box::new(rgb)));
                }
                Err(e) => {
                    if is_transport_error(&e) {
                        session = None;
                    }
                    let _ = ev_tx.send(Ev::PreviewFailed(e));
                }
            }
            continue;
        }
        if let Cmd::RealtimePacket(frame) = &cmd {
            // Fire-and-forget full-frame write (official "公版整帧", no ACK wait).
            // Background E3 ACKs are drained so the HID input queue never backs up.
            if let Some(s) = session.as_mut() {
                let pkt = proto::build_write(reg::LIGHT_PREVIEW, 0, &frame[..]);
                if let Err(e) = s.dev.write_report(&pkt, 120) {
                    let _ = ev_tx.send(Ev::Toast {
                        text: format!("实时灯光发送失败：{}", e),
                        error: true,
                    });
                    session = None;
                } else {
                    for _ in 0..8 {
                        match s.dev.read_report(0) {
                            Ok(Some(buf)) => {
                                if let Some(b) = proto::parse_battery(&buf) {
                                    let src = match b.frame_len {
                                        14 => "push-rt-14",
                                        10 => "push-rt-10",
                                        _ => "push-rt-6",
                                    };
                                    log_battery(src, s.link, &b);
                                    let _ = ev_tx.send(Ev::Battery(Some(b)));
                                }
                            }
                            _ => break,
                        }
                    }
                }
            }
            continue;
        }
        let result: Result<(), String> = match cmd {
            Cmd::Refresh => match s.read_core_snapshot() {
                Ok(snap) => {
                    s.loaded = 0;
                    s.module_type = snap.module_type;
                    s.ips_files = None;
                    let _ = ev_tx.send(Ev::Snapshot(Box::new(snap)));
                    // Manual refresh re-probes the extended battery query.
                    s.battery_extended = true;
                    s.battery_ext_confirmed = false;
                    match s.read_battery() {
                        Ok(Some(b)) => {
                            let _ = ev_tx.send(Ev::Battery(Some(b)));
                            next_batt = next_battery_at(Some(b));
                            Ok(())
                        }
                        Ok(None) => {
                            next_batt = next_battery_at(None);
                            Ok(())
                        }
                        Err(e) => Err(e),
                    }
                }
                Err(e) => Err(e),
            },
            Cmd::SetKey { layer, idx, code } => s
                .write_block(reg::KEY_FIRST + layer, idx as u16 * 2, &(code as i16).to_le_bytes(), 2),
            Cmd::ResetLayer { layer } => {
                let mut data = Vec::with_capacity(168);
                for i in 0..84usize {
                    let code = crate::layout::default_code(i) as i16;
                    data.extend_from_slice(&code.to_le_bytes());
                }
                s.write_block(reg::KEY_FIRST + layer, 0, &data, 2)
            }
            Cmd::SetLightMode(m) => s.write_block(reg::LIGHT_EFFECT, 0, &m.bytes(), 1),
            Cmd::SetKeyColor { light, rgb } => {
                let mut r = s.write_block(reg::LIGHT_RGB, light as u16 * 3, &rgb, 3);
                if r.is_ok() {
                    r = s.write_block(reg::LIGHT_STATIC, light as u16, &[1], 1);
                }
                r
            }
            Cmd::ClearKeyColor { light } => s.write_block(reg::LIGHT_STATIC, light as u16, &[0], 1),
            Cmd::SetAdv { slot, adv } => {
                let mut r = s.write_block(reg::ADV_DATA, slot as u16 * 12, &adv.bytes(), 12);
                if r.is_ok() {
                    r = s.write_block(reg::ADV_MODE, slot as u16, &[adv.mode], 1);
                }
                r
            }
            Cmd::SetBinding { slot, binding } => {
                let mut r = s.write_block(reg::BIND_DATA, slot as u16 * 8, &binding.bytes(), 8);
                if r.is_ok() {
                    r = s.write_block(reg::BIND_KEY, slot as u16, &[binding.key], 1);
                }
                r
            }
            Cmd::SetMacro { slot, ref actions } => write_macro(s, slot as usize, actions),
            Cmd::SetSleep { light_min, deep_min } => {
                let mut d = Vec::with_capacity(4);
                d.extend_from_slice(&(light_min.saturating_mul(60)).to_le_bytes());
                d.extend_from_slice(&(deep_min.saturating_mul(60)).to_le_bytes());
                s.write_block(reg::SLEEP, 0, &d, 2)
            }
            Cmd::SetDebounce { down, up } => {
                let mut r = s.write_block(reg::DEBOUNCE_DOWN, 0, &vec![down; 81], 1);
                if r.is_ok() {
                    r = s.write_block(reg::DEBOUNCE_UP, 0, &vec![up; 81], 1);
                }
                r
            }
            Cmd::SetRate(v) => s.write_block(reg::REPORT_RATE, 0, &[v.min(3)], 1),
            Cmd::SetProfile(v) => s.write_block(reg::CUR_PROFILE, 0, &[v.min(3)], 1),
            Cmd::SetProfileName { idx, ref name } => {
                let mut buf = vec![0u8; 64];
                let mut used = 0usize;
                for ch in name.chars().take(20) {
                    let mut tmp = [0u8; 4];
                    let bytes = ch.encode_utf8(&mut tmp).as_bytes();
                    if used + bytes.len() > 63 {
                        break;
                    }
                    buf[used..used + bytes.len()].copy_from_slice(bytes);
                    used += bytes.len();
                }
                s.write_block(reg::PROFILE_NAME, idx as u16 * 64, &buf, 64)
            }
            Cmd::SetLowBatt(v) => s.write_block(reg::LOW_BATT, 0, &[v], 1),
            Cmd::SetMatrixEffect(cfg) => s.write_block(reg::MATRIX_EFFECT, 0, &cfg, 1),
            Cmd::SetMatrixColor { ref indices, rgb } => write_matrix_color(s, indices, rgb),
            Cmd::IpsUpload { .. }
            | Cmd::IpsDelete { .. }
            | Cmd::ReadPreview
            | Cmd::RealtimePacket(_)
            | Cmd::HidChanged { .. }
            | Cmd::Ensure { .. } => Ok(()),
            Cmd::Rescan => Ok(()),
        };

        match result {
            Ok(()) => {
                let wrote = matches!(
                    cmd,
                    Cmd::SetKey { .. }
                        | Cmd::ResetLayer { .. }
                        | Cmd::SetLightMode(_)
                        | Cmd::SetKeyColor { .. }
                        | Cmd::ClearKeyColor { .. }
                        | Cmd::SetAdv { .. }
                        | Cmd::SetBinding { .. }
                        | Cmd::SetMacro { .. }
                        | Cmd::SetSleep { .. }
                        | Cmd::SetDebounce { .. }
                        | Cmd::SetRate(_)
                        | Cmd::SetProfile(_)
                        | Cmd::SetProfileName { .. }
                        | Cmd::SetLowBatt(_)
                        | Cmd::SetMatrixEffect(_)
                        | Cmd::SetMatrixColor { .. }
                );
                if wrote {
                    // The UI already applies every edit locally before sending it;
                    // the device ACK is enough. Avoid a 70-round-trip full snapshot
                    // re-read after each single change so writes stay snappy.
                    let _ = ev_tx.send(Ev::Toast { text: "已写入键盘".into(), error: false });
                }
            }
            Err(e) => {
                let _ = ev_tx.send(Ev::Toast { text: e, error: true });
                session = None;
            }
        }
    }
}

fn is_transport_error(e: &str) -> bool {
    e.starts_with("读取失败") || e.starts_with("写入失败") || e.starts_with("写入超时")
}

/// Writes colour and/or static flags for the selected matrix LEDs, merging
/// adjacent indices into contiguous register writes.
fn write_matrix_color(s: &mut Session, indices: &[u8], rgb: Option<[u8; 3]>) -> Result<(), String> {
    let mut idx: Vec<u8> = indices.iter().copied().filter(|&i| (i as usize) < 49).collect();
    idx.sort_unstable();
    idx.dedup();
    if idx.is_empty() {
        return Ok(());
    }
    let runs = |v: &[u8]| -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        for &i in v {
            let i = i as usize;
            if let Some(last) = out.last_mut() {
                if last.1 == i {
                    last.1 += 1;
                    continue;
                }
            }
            out.push((i, i + 1));
        }
        out
    };
    let rr = runs(&idx);
    if let Some(c) = rgb {
        for &(a, b) in &rr {
            let mut data = Vec::with_capacity((b - a) * 3);
            for _ in a..b {
                data.extend_from_slice(&c);
            }
            s.write_block(reg::MATRIX_RGB, (a * 3) as u16, &data, 3)?;
        }
    }
    let flag = if rgb.is_some() { 1u8 } else { 0u8 };
    for &(a, b) in &rr {
        s.write_block(reg::MATRIX_STATIC, a as u16, &vec![flag; b - a], 1)?;
    }
    Ok(())
}

fn write_macro(s: &mut Session, slot: usize, actions: &[Action]) -> Result<(), String> {
    let mut lists: Vec<Vec<Action>> = Vec::with_capacity(MACROS);
    for m in 0..MACROS {
        if m == slot {
            lists.push(actions.to_vec());
        } else {
            lists.push(Vec::new());
        }
    }
    if slot >= MACROS {
        return Err("宏槽位越界".into());
    }

    let mut area = vec![0u8; MACRO_BYTES];
    let mut counts = [0u16; MACROS];
    let mut offsets = [0u16; MACROS];
    let mut pos = 0usize;
    for (m, list) in lists.iter().enumerate() {
        offsets[m] = pos as u16;
        counts[m] = list.len().min(1024) as u16;
        for a in list.iter().take(1024) {
            if pos + 5 > MACRO_BYTES {
                return Err("宏数据区已满".into());
            }
            area[pos..pos + 5].copy_from_slice(&a.bytes());
            pos += 5;
        }
    }
    let mut cnt = Vec::with_capacity(40);
    let mut off = Vec::with_capacity(40);
    for m in 0..MACROS {
        cnt.extend_from_slice(&counts[m].to_le_bytes());
        off.extend_from_slice(&offsets[m].to_le_bytes());
    }
    let mut en = [0u8; MACROS];
    for m in 0..MACROS {
        en[m] = if lists[m].is_empty() { 0 } else { 1 };
    }
    s.write_block(reg::MACRO_DATA, 0, &area, 1)?;
    s.write_block(reg::MACRO_COUNT, 0, &cnt, 2)?;
    s.write_block(reg::MACRO_OFFSET, 0, &off, 2)?;
    s.write_block(reg::MACRO_ENABLE, 0, &en, 1)?;
    Ok(())
}

pub fn demo(kind: u8) -> Snapshot {
    let mut s = Snapshot {
        fw: [1, 2, 6, 0],
        cur_profile: 0,
        extra: [1, 0],
        names: [
            "默认配置".into(),
            "游戏模式".into(),
            "办公".into(),
            "宏测试".into(),
        ],
        debounce_down: 3,
        debounce_up: 5,
        sleep: [600, 1800],
        low_batt: 15,
        rate: 0,
        keys_total: 128_443,
        uptime: 941_202,
        ..Default::default()
    };
    s.light = LightMode {
        enabled: true,
        mode: 9,
        h: 0,
        s: 255,
        v: 200,
        speed: 120,
        direction: 0,
        keep6: 0,
        color_mode: 0,
    };
    for l in 0..LAYERS {
        for i in 0..84 {
            s.layers[l][i] = crate::layout::default_code(i) as u16;
        }
    }
    // a couple of remaps so the sample looks alive
    s.layers[0][31] = 41; // Q -> Esc
    for i in 0..PHYS_KEYS {
        let key = &crate::layout::KEYS[i];
        let (r, g, b) = proto::hsv_to_rgb(
            ((key.x / crate::layout::KEY_COLS) * 255.0) as u8,
            255,
            200,
        );
        let light = key.light as usize;
        if light < 82 {
            s.rgb[light] = [r, g, b];
            s.stat[light] = 0;
        }
    }
    s.macro_actions = vec![Vec::new(); MACROS];
    s.macro_actions[0] = vec![
        Action { code: 4, down: true, delay: 20 },
        Action { code: 4, down: false, delay: 40 },
        Action { code: 5, down: true, delay: 20 },
        Action { code: 5, down: false, delay: 120 },
    ];
    s.bind_key[0] = 1;
    s.binding[0] = Binding { key: 1, layer: 0, stop: 2, macro_id: 0, repeat: 1 };
    s.adv[0] = Adv { mode: 3, layer: 0, key1: 46, key2: 48, socd: 1, ..Default::default() };
    s.adv_mode[0] = 3;
    // ModLab preview data: kind 1 = dot-matrix, 2 = IPS colour screen, 3 = single knob.
    match kind {
        2 => {
            s.module_type = Some(1);
            s.ips_version = Some(102);
            s.ips_files = Some(vec![
                IpsFile { name: "S1.BIN".into(), size: 110080, slot: Some(1), ext: Some("BIN".into()) },
                IpsFile { name: "S3.GIF".into(), size: 184320, slot: Some(3), ext: Some("GIF".into()) },
            ]);
        }
        3 => {
            s.module_type = Some(0);
            s.layers[0][81] = 78; // 左旋 -> PgDn
            s.layers[0][82] = 40; // 按下 -> Enter
            s.layers[0][83] = 75; // 右旋 -> PgUp
        }
        _ => {
            s.module_type = Some(2);
            let cfg = proto::MatrixCfg { enabled: 1, mode: 3, h: 237, s: 220, v: 200, speed: 120, direction: 0, color_mode: 0 };
            s.matrix_cfg = cfg.bytes();
            for (gx, gy) in [(1, 1), (2, 1), (4, 1), (5, 1), (0, 2), (1, 2), (2, 2), (3, 2), (4, 2), (5, 2), (6, 2), (1, 3), (2, 3), (3, 3), (4, 3), (5, 3), (2, 4), (3, 4), (4, 4), (3, 5)] {
                let i = gy * 7 + gx;
                s.matrix_flags[i] = 1;
                s.matrix_rgb[i] = [255, 86, 140];
            }
        }
    }
    s
}
