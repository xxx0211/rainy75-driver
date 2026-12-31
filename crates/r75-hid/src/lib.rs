//! Rainy75 V2 的 HID 传输层。
//!
//! 官方驱动只认厂商接口：`VID 0x36B0`，有线 `PID 0x3075`、2.4G 接收器 `PID 0x3071`，
//! HID 集合为 `usage page 0xFF60 / usage 0x61`，报文 256 字节、report id 0。

use std::ffi::CString;
use std::time::{Duration, Instant};

use r75_proto::ips;
use r75_proto::module::{self as mmod, ModuleKind, ModuleReport};
use r75_proto::params::{self, spec};
use r75_proto::packet::{self, cmd, parse_ack, parse_battery, parse_online, parse_read, parse_receiver_version, ProtoError, Transport};
use r75_proto::{PID_RECEIVER, PID_USB, REPORT_LEN, USAGE, USAGE_PAGE, VID};

/// 一条 HID 接口
#[derive(Clone, Debug)]
pub struct IfaceInfo {
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub interface: i32,
    pub product: String,
    pub manufacturer: String,
    pub serial: String,
    pub path: CString,
}

impl IfaceInfo {
    pub fn path_text(&self) -> String {
        self.path.to_string_lossy().to_string()
    }

    pub fn is_usb(&self) -> bool {
        self.pid == PID_USB
    }

    pub fn is_receiver(&self) -> bool {
        self.pid == PID_RECEIVER
    }
}

fn supported_pid(pid: u16) -> bool {
    pid == PID_USB || pid == PID_RECEIVER
}

/// 列出所有雨 75 V2 相关接口（含键盘自身集合）
pub fn list_devices() -> Result<Vec<IfaceInfo>, String> {
    let api = hidapi::HidApi::new().map_err(|e| format!("初始化 HID 失败：{e}"))?;
    let mut out = Vec::new();
    for d in api.device_list() {
        if d.vendor_id() != VID || !supported_pid(d.product_id()) {
            continue;
        }
        out.push(IfaceInfo {
            vid: d.vendor_id(),
            pid: d.product_id(),
            usage_page: d.usage_page(),
            usage: d.usage(),
            interface: d.interface_number(),
            product: d.product_string().unwrap_or("").to_string(),
            manufacturer: d.manufacturer_string().unwrap_or("").to_string(),
            serial: d.serial_number().unwrap_or("").to_string(),
            path: d.path().to_owned(),
        });
    }
    Ok(out)
}

/// 判定某接口是不是官方驱动会选中的厂商接口
pub fn is_vendor_iface(i: &IfaceInfo) -> bool {
    i.usage_page == USAGE_PAGE && i.usage == USAGE
}

struct HidTransport {
    dev: hidapi::HidDevice,
}

impl Transport for HidTransport {
    fn write_frame(&mut self, frame: &[u8]) -> Result<(), ProtoError> {
        let mut buf = Vec::with_capacity(frame.len() + 1);
        buf.push(0u8); // report id 0
        buf.extend_from_slice(frame);
        self.dev.write(&buf).map(|_| ()).map_err(|_| ProtoError::ShortFrame(0))
    }

    fn read_frame(&mut self, timeout_ms: u64) -> Result<Vec<u8>, ProtoError> {
        let mut buf = [0u8; REPORT_LEN];
        match self.dev.read_timeout(&mut buf, timeout_ms.min(i32::MAX as u64) as i32) {
            Ok(n) if n > 0 => Ok(buf[..n].to_vec()),
            _ => Err(ProtoError::ShortFrame(0)),
        }
    }
}

/// 打开后的会话
pub struct Session {
    dev: HidTransport,
    pub pid: u16,
    pub product: String,
    pub path: String,
    pub wireless: bool,
    /// 设备主动推送的电量（2.4G 会定时上报）
    pub pushed_battery: Option<(u8, u8)>,
    last_battery: Option<(u8, u8)>,
}

impl Session {
    /// 打开第一个可用的厂商接口（优先有线）
    pub fn open() -> Result<Self, String> {
        let ifaces = list_devices()?;
        if ifaces.is_empty() {
            return Err("没有找到雨 75 V2（VID 36B0）".into());
        }
        let api = hidapi::HidApi::new().map_err(|e| format!("初始化 HID 失败：{e}"))?;
        let mut ordered: Vec<&IfaceInfo> = ifaces.iter().filter(|i| is_vendor_iface(i)).collect();
        ordered.sort_by_key(|i| if i.pid == PID_USB { 0 } else { 1 });
        if ordered.is_empty() {
            return Err("找到设备，但没有可用的厂商接口（FF60/61）".into());
        }
        let target = ordered[0];
        let dev = api.open_path(&target.path).map_err(|e| format!("打开接口失败：{e}"))?;
        let _ = dev.set_blocking_mode(false);
        let wire = target.pid == PID_RECEIVER;
        Ok(Session {
            dev: HidTransport { dev },
            pid: target.pid,
            product: if target.product.is_empty() { "Rainy75 V2".to_string() } else { target.product.clone() },
            path: target.path_text(),
            wireless: wire,
            pushed_battery: None,
            last_battery: None,
        })
    }

    fn exchange(&mut self, frame: &[u8], want_cmd: u8, timeout_ms: u64) -> Result<Vec<u8>, String> {
        self.dev.write_frame(frame).map_err(|e| format!("发送失败：{e}"))?;
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err("等待设备应答超时".into());
            }
            let resp = match self.dev.read_frame(left.as_millis() as u64) {
                Ok(r) => r,
                Err(_) => continue,
            };
            if let Some(b) = parse_battery(&resp) {
                self.pushed_battery = Some(b);
                if want_cmd == cmd::BATTERY {
                    return Ok(resp);
                }
            }
            if resp.len() > 1 && resp[1] == want_cmd {
                return Ok(resp);
            }
            // 其它推送帧忽略，继续等
        }
    }

    /// 读一个参数区间（单帧，长度 ≤255）
    pub fn read_param(&mut self, id: u8, offset: u16, len: u8) -> Result<Vec<u8>, String> {
        let frame = packet::build_read(id, offset, len);
        let resp = self.exchange(&frame, cmd::READ, 1500)?;
        let (got_id, got_off, data) = parse_read(&resp).map_err(|e| e.to_string())?;
        if got_id != id {
            return Err(format!("应答参数号不符：期望 {id}，收到 {got_id}"));
        }
        if got_off != offset || data.len() != len as usize {
            return Err(format!("应答区间不符：偏移 {got_off}、长度 {}", data.len()));
        }
        Ok(data)
    }

    /// 读整段参数（按元素对齐自动分片）
    pub fn read_param_all(&mut self, id: u8) -> Result<Vec<u8>, String> {
        let s = spec(id).ok_or_else(|| format!("未知参数 {id}"))?;
        let mut out = Vec::with_capacity(s.len);
        for (off, len) in params::read_chunks(s.len, s.element) {
            out.extend_from_slice(&self.read_param(id, off, len)?);
        }
        Ok(out)
    }

    /// 写一段数据（按元素对齐自动分片），每片等 ACK
    pub fn write_param(&mut self, id: u8, offset: u16, data: &[u8], element: usize) -> Result<(), String> {
        let element = element.max(1);
        let mut done = 0usize;
        while done < data.len() {
            let remain = data.len() - done;
            let per = (packet::MAX_WRITE_DATA / element).max(1) * element;
            let take = remain.min(per);
            let chunk = &data[done..done + take];
            let frame = packet::build_write(id, offset + done as u16, chunk);
            let resp = self.exchange(&frame, cmd::WRITE, 1200)?;
            match parse_ack(&resp) {
                Some((c, v)) if c == cmd::WRITE => {
                    if v != 0 {
                        return Err(format!("设备拒绝写入（错误码 {v}）"));
                    }
                }
                _ => return Err("写入应答无法识别".into()),
            }
            done += take;
        }
        Ok(())
    }

    /// 简易写（单帧整段）
    pub fn write_simple(&mut self, id: u8, offset: u16, data: &[u8]) -> Result<(), String> {
        self.write_param(id, offset, data, 1)
    }

    /// 读电量
    pub fn battery(&mut self) -> Result<(u8, u8), String> {
        let resp = self.exchange(&packet::build_short(cmd::BATTERY, None), cmd::BATTERY, 1500)?;
        parse_battery(&resp).ok_or_else(|| "电量应答解析失败".to_string())
    }

    /// 在线检查（2.4G 下确认键盘是否连上接收器）
    pub fn online(&mut self) -> Result<bool, String> {
        let resp = self.exchange(&packet::build_short(cmd::ONLINE, None), cmd::ONLINE, 1500)?;
        parse_online(&resp).ok_or_else(|| "在线状态应答解析失败".to_string())
    }

    /// 开始 2.4G 实时会话
    pub fn wireless_begin(&mut self) -> Result<(), String> {
        self.dev
            .write_frame(&packet::build_short(cmd::WIRELESS, Some(1)))
            .map_err(|e| format!("开启无线会话失败：{e}"))
    }

    /// 结束 2.4G 实时会话
    pub fn wireless_end(&mut self) -> Result<(), String> {
        self.dev
            .write_frame(&packet::build_short(cmd::WIRELESS, Some(0)))
            .map_err(|e| format!("结束无线会话失败：{e}"))
    }

    /// 恢复出厂设置
    pub fn factory_reset(&mut self) -> Result<(), String> {
        self.dev
            .write_frame(&packet::build_short(cmd::RESET, None))
            .map_err(|e| format!("恢复出厂失败：{e}"))
    }

    /// 接收器固件版本（仅 2.4G 接收器）
    pub fn receiver_version(&mut self) -> Result<[u8; 3], String> {
        if self.pid != PID_RECEIVER {
            return Err("当前接口不是接收器".into());
        }
        let resp = self.exchange(&packet::build_short(cmd::RECEIVER_FW, None), cmd::RECEIVER_FW, 1500)?;
        parse_receiver_version(&resp).ok_or_else(|| "接收器版本解析失败".to_string())
    }

    /// 设置扫描模式（0=普通，1=高速）
    pub fn set_run_mode(&mut self, mode: u8) -> Result<(), String> {
        let resp = self.exchange(&packet::build_short(cmd::RUN, Some(mode)), cmd::RUN, 1200)?;
        match parse_ack(&resp) {
            Some((c, v)) if c == cmd::RUN => {
                if v != mode {
                    return Err(format!("扫描模式回读不符：{v}"));
                }
                Ok(())
            }
            _ => Err("扫描模式应答无法识别".into()),
        }
    }

    /// 实时灯效帧（164 字节，RGB565），发完不等应答
    pub fn write_realtime(&mut self, frame: &[u8; 164]) -> Result<(), String> {
        let f = packet::build_write(r75_proto::params::P_REALTIME, 0, frame);
        self.dev.write_frame(&f).map_err(|e| format!("实时帧发送失败：{e}"))
    }

    /// 非阻塞读一帧（用于拿到设备推送）
    pub fn poll_frame(&mut self, timeout_ms: u64) -> Option<Vec<u8>> {
        let f = self.dev.read_frame(timeout_ms).ok()?;
        if let Some(b) = parse_battery(&f) {
            self.pushed_battery = Some(b);
        }
        Some(f)
    }

    // ———————————— IPS 屏幕模块（旋钮位的选配替换件） ————————————

    /// 读屏幕应答（参数 132：`[op, status, value_lo, value_hi]`）
    pub fn ips_ack(&mut self) -> Result<ips::Ack, String> {
        let d = self.read_param(ips::P_ACK, 0, 4)?;
        ips::ack_from_bytes(&d)
    }

    /// 发一条屏幕命令。屏幕命令不回包，结果靠 `ips_wait*` 读参数 132 轮询。
    pub fn ips_send(&mut self, frame: &[u8]) -> Result<(), String> {
        if self.wireless {
            return Err("屏幕素材只能走 USB 有线，2.4G 下传不了".into());
        }
        ips::validate(frame)?;
        self.dev.write_frame(frame).map_err(|e| format!("屏幕命令发送失败：{e}"))
    }

    /// 轮询某个命令的结果，直到状态不再是「等待」
    pub fn ips_wait(&mut self, sub: u8, timeout_ms: u64) -> Result<ips::Ack, String> {
        self.ips_wait_value(sub, None, timeout_ms)
    }

    pub fn ips_wait_value(&mut self, sub: u8, value: Option<u16>, timeout_ms: u64) -> Result<ips::Ack, String> {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        let mut last: Option<ips::Ack> = None;
        loop {
            if Instant::now() >= deadline {
                return Err(format!(
                    "等待屏幕应答超时（最后一次：{}）",
                    match last {
                        Some(a) => a.text(),
                        None => "没有应答".to_string(),
                    }
                ));
            }
            if let Ok(a) = self.ips_ack() {
                let hit = a.sub == sub && a.status != ips::status::WAIT && value.map(|v| a.value == v).unwrap_or(true);
                if hit {
                    return Ok(a);
                }
                last = Some(a);
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    /// 屏幕模块固件版本（读参数 134；`None` 表示没插屏幕）
    pub fn ips_version(&mut self) -> Result<Option<[u8; 2]>, String> {
        let d = self.read_param(ips::P_VERSION, 0, 3)?;
        if d[0] == 0 {
            return Ok(None);
        }
        Ok(Some([d[1], d[2]]))
    }

    /// 屏幕上已有的素材数量
    pub fn ips_info(&mut self) -> Result<u16, String> {
        self.ips_send(&ips::control(ips::Op::Info))?;
        let a = self.ips_wait(ips::Op::Info as u8, 3000)?;
        if !a.is_ok() {
            return Err(format!("读取屏幕目录失败：{}", a.text()));
        }
        Ok(a.value)
    }

    /// 屏幕素材目录（4 个槽位）
    pub fn ips_list(&mut self) -> Result<Vec<ips::SlotFile>, String> {
        let count = self.ips_info()? as usize;
        if count == 0 {
            return Ok(Vec::new());
        }
        if count > ips::SLOTS as usize {
            return Err(format!("屏幕报告 {count} 个素材，超出 {} 个槽位", ips::SLOTS));
        }
        let rows = self.read_param(ips::P_LIST, 0, 256u16.min(64 * ips::SLOTS as u16) as u8)?;
        ips::parse_list(&rows, count)
    }

    /// 删除某个槽位的素材
    pub fn ips_remove(&mut self, slot: u8) -> Result<(), String> {
        self.ips_send(&ips::remove_req(slot)?)?;
        let a = self.ips_wait(ips::Op::Remove as u8, 5000)?;
        if a.is_ok() || a.status == ips::status::NO_FILE {
            return Ok(());
        }
        Err(format!("删除槽位 {slot} 失败：{}", a.text()))
    }

    /// 上传一份素材（BEGIN → DATA… → END），`progress` 回调传已发字节与总字节
    pub fn ips_upload(&mut self, slot: u8, ext: ips::Ext, data: &[u8], progress: &mut dyn FnMut(usize, usize)) -> Result<(), String> {
        ext.check_len(data.len())?;
        if self.wireless {
            return Err("屏幕素材只能走 USB 有线，2.4G 下传不了".into());
        }
        let crc = ips::crc16(data);
        self.ips_send(&ips::begin_req(slot, ext, data.len(), crc, true)?)?;
        let a = self.ips_wait(ips::Op::Begin as u8, 6000)?;
        if !(a.is_ok() || a.status == ips::status::REPLACED) {
            return Err(format!("屏幕拒绝开始写入：{}", a.text()));
        }
        let mut seq: u16 = 0;
        let mut done = 0usize;
        while done < data.len() {
            let take = (data.len() - done).min(ips::CHUNK);
            let f = ips::data_req(seq, &data[done..done + take])?;
            self.ips_send(&f)?;
            match self.ips_wait_value(ips::Op::Data as u8, Some(seq), 4000) {
                Ok(a) if a.is_ok() => {}
                Ok(a) => {
                    let _ = self.ips_send(&ips::control(ips::Op::Abort));
                    return Err(format!("第 {seq} 片写入失败：{}", a.text()));
                }
                Err(e) => {
                    let _ = self.ips_send(&ips::control(ips::Op::Abort));
                    return Err(format!("第 {seq} 片没有确认：{e}"));
                }
            }
            done += take;
            seq = seq.wrapping_add(1);
            progress(done, data.len());
        }
        self.ips_send(&ips::end_req(crc))?;
        let a = self.ips_wait(ips::Op::End as u8, 6000)?;
        if !a.is_ok() {
            return Err(format!("屏幕收尾校验失败：{}", a.text()));
        }
        Ok(())
    }

    // ———————————— 模块位识别（旋钮 / IPS 屏幕 / 矩阵屏） ————————————

    /// 读模块类型（参数 131，1 字节）。这一步 2.4G 也能读，不影响。
    pub fn module_type(&mut self) -> Result<ModuleKind, String> {
        let d = self.read_param(mmod::P_MODULE_TYPE, 0, 1)?;
        let byte = *d.first().ok_or("模块类型参数返回空")?;
        Ok(mmod::parse_type(byte))
    }

    /// 一次完整探测：131 → （屏幕再读 134 / 矩阵屏再读 56 并做长度自证）
    pub fn detect_module(&mut self) -> ModuleReport {
        let kind = match self.module_type() {
            Ok(k) => k,
            Err(e) => return ModuleReport::broken(format!("读模块类型失败：{e}")),
        };
        match kind {
            ModuleKind::Absent => ModuleReport::absent(),
            ModuleKind::Unknown(v) => ModuleReport::unknown(v),
            ModuleKind::Ips => {
                // 官方会用参数 134 二次确认；absent 就当没装
                match self.ips_version() {
                    Ok(Some(v)) => ModuleReport::ips(Some(v)),
                    Ok(None) => ModuleReport::broken("模块类型报屏幕，但 134 说没有屏幕".into()),
                    Err(e) => ModuleReport {
                        kind: ModuleKind::Ips,
                        ips_version: None,
                        matrix_mode: None,
                        note: format!("识别到 IPS 屏幕，但读模块版本失败：{e}"),
                        warn: true,
                    },
                }
            }
            ModuleKind::Matrix => {
                // 官方 assertMatrixBaseline 的三组长度
                match self.matrix_baseline() {
                    Ok(mode) => ModuleReport::matrix(Some(mode)),
                    Err(e) => ModuleReport {
                        kind: ModuleKind::Matrix,
                        ips_version: None,
                        matrix_mode: None,
                        note: format!("识别到矩阵屏，但灯位数据不对：{e}"),
                        warn: true,
                    },
                }
            }
        }
    }

    /// 矩阵屏自证：读 54/55/56 三组参数并核对长度，成功返回灯效
    pub fn matrix_baseline(&mut self) -> Result<mmod::MatrixMode, String> {
        let rgb = self.read_param_all(r75_proto::params::P_MATRIX_RGB)?;
        let statics = self.read_param_all(r75_proto::params::P_MATRIX_STATIC)?;
        let mode = self.read_param_all(r75_proto::params::P_MATRIX_MODE)?;
        mmod::check_matrix_sizes(rgb.len(), statics.len(), mode.len())?;
        mmod::parse_matrix_mode(&mode)
    }

    /// 当前电量快照（先取推送值，再退回首读值）
    pub fn battery_hint(&self) -> Option<(u8, u8)> {
        self.pushed_battery.or(self.last_battery)
    }

    pub fn remember_battery(&mut self, b: (u8, u8)) {
        self.last_battery = Some(b);
    }
}
