//! IPS 屏幕模块（雨 75 V2 旋钮位的选配替换件）协议。
//!
//! 全部字段来自官方 WOB HUB 前端 SDK 的屏幕模块实现，帧格式与它的 `Ei` 构造逐字节一致：
//!
//! ```text
//! BE 1A <整帧长度> <op> <a> <b> <c> 00 <payload…> <sum_lo> <sum_hi> ED
//! ```
//!
//! - 帧长度 = 11 + payload 长度，payload 最多 244 字节（上传分片用 232）。
//! - `sum` 是 `[3..len-3]` 的 16 位累加（不是 CRC），小端。
//! - 屏幕命令走键盘的厂商接口，但**只有 USB 有线可用**；2.4G 下官方直接拒绝。
//! - 命令本身不回包，结果靠读参数 132（4 字节 `[op, status, value_lo, value_hi]`）轮询。
//! - 屏幕版本读参数 134（3 字节），素材目录读参数 133（纯文本，每行 `S<槽>.<BIN|GIF> <字节数>`）。

/// 屏幕逻辑分辨率
pub const LCD_W: usize = 320;
pub const LCD_H: usize = 172;
/// BIN 素材固定长度：320×172×RGB565 = 110080
pub const BIN_BYTES: usize = LCD_W * LCD_H * 2;
/// 上传分片大小
pub const CHUNK: usize = 232;
/// 单帧 payload 上限
pub const MAX_PAYLOAD: usize = 244;
/// 素材槽位数量（删除命令只允许 1..=4）
pub const SLOTS: u8 = 4;
/// 单个素材文件上限（官方应用侧限制 5 MiB）
pub const MAX_FILE: usize = 5 * 1024 * 1024;

pub const MAGIC: u8 = 0xBE;
/// 屏幕命令的第二个字节
pub const CMD_IPS: u8 = 0x1A;
pub const TAIL: u8 = 0xED;

/// 屏幕应答参数
pub const P_ACK: u8 = 132;
/// 素材目录（文本）
pub const P_LIST: u8 = 133;
/// 屏幕模块固件版本
pub const P_VERSION: u8 = 134;

/// 屏幕命令字
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Op {
    Query = 0,
    Begin = 1,
    Data = 2,
    End = 3,
    Abort = 4,
    Info = 10,
    List = 11,
    Remove = 12,
}

/// 应答状态码（官方 `status` 表）
pub mod status {
    pub const OK: u8 = 0;
    pub const SUM: u8 = 1;
    pub const WRITE: u8 = 2;
    pub const BUSY: u8 = 3;
    pub const SPACE: u8 = 4;
    pub const PARAM: u8 = 5;
    pub const REPLACED: u8 = 6;
    pub const NO_FILE: u8 = 7;
    pub const NO_FS: u8 = 8;
    pub const NO_IPS: u8 = 253;
    pub const WAIT: u8 = 255;
}

pub fn status_text(s: u8) -> &'static str {
    match s {
        status::OK => "成功",
        status::SUM => "校验或长度不符",
        status::WRITE => "屏幕存储写入失败",
        status::BUSY => "屏幕忙，或上传还没开始",
        status::SPACE => "屏幕空间不足",
        status::PARAM => "屏幕参数无效",
        status::REPLACED => "槽位内容已被替换",
        status::NO_FILE => "槽位为空",
        status::NO_FS => "屏幕文件系统未就绪",
        status::NO_IPS => "没检测到 IPS 屏幕，检查模块是否插好",
        status::WAIT => "等待中",
        _ => "屏幕返回未知状态",
    }
}

/// 素材类型
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ext {
    Bin,
    Gif,
}

impl Ext {
    pub fn as_str(&self) -> &'static str {
        match self {
            Ext::Bin => "BIN",
            Ext::Gif => "GIF",
        }
    }

    pub fn parse(s: &str) -> Option<Ext> {
        match s {
            "BIN" => Some(Ext::Bin),
            "GIF" => Some(Ext::Gif),
            _ => None,
        }
    }

    /// GIF 尺寸/帧数受限；BIN 必须正好 110080 字节
    pub fn check_len(&self, len: usize) -> Result<(), String> {
        if len == 0 {
            return Err("文件是空的".into());
        }
        if len > MAX_FILE {
            return Err(format!("文件 {} 字节，超过 5 MiB 上限", len));
        }
        if *self == Ext::Bin && len != BIN_BYTES {
            return Err(format!("BIN 必须正好 {BIN_BYTES} 字节（320×172 RGB565），当前 {len}"));
        }
        Ok(())
    }
}

/// 屏幕应答
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ack {
    pub sub: u8,
    pub status: u8,
    pub value: u16,
}

impl Ack {
    pub fn is_ok(&self) -> bool {
        self.status == status::OK
    }

    pub fn text(&self) -> String {
        if self.status == status::OK {
            "成功".to_string()
        } else {
            format!("{}（{}）", status_text(self.status), self.status)
        }
    }
}

/// 解析参数 132 的 4 字节应答
pub fn ack_from_bytes(data: &[u8]) -> Result<Ack, String> {
    if data.len() < 4 {
        return Err(format!("屏幕应答长度不足：{}", data.len()));
    }
    Ok(Ack { sub: data[0], status: data[1], value: u16::from_le_bytes([data[2], data[3]]) })
}

/// 构造一条屏幕帧
pub fn frame(op: Op, a: u8, b: u8, c: u8, payload: &[u8]) -> Result<Vec<u8>, String> {
    if payload.len() > MAX_PAYLOAD {
        return Err(format!("单帧数据 {} 字节，超过 {MAX_PAYLOAD}", payload.len()));
    }
    let len = 11 + payload.len();
    if len > 255 {
        return Err("帧长度超限".into());
    }
    let mut v = vec![0u8; len];
    v[0] = MAGIC;
    v[1] = CMD_IPS;
    v[2] = len as u8;
    v[3] = op as u8;
    v[4] = a;
    v[5] = b;
    v[6] = c;
    v[7] = 0;
    v[8..8 + payload.len()].copy_from_slice(payload);
    let sum: u32 = v[3..len - 3].iter().map(|x| *x as u32).sum();
    v[len - 3] = sum as u8;
    v[len - 2] = (sum >> 8) as u8;
    v[len - 1] = TAIL;
    Ok(v)
}

/// 校验一条屏幕帧（发送前自检）
pub fn validate(frame: &[u8]) -> Result<(), String> {
    let n = frame.len();
    if n < 11 || n > 255 || frame[0] != MAGIC || frame[1] != CMD_IPS || frame[2] as usize != n || frame[n - 1] != TAIL || frame[7] != 0 {
        return Err("屏幕帧结构不对".into());
    }
    let sum: u32 = frame[3..n - 3].iter().map(|x| *x as u32).sum();
    let got = u16::from_le_bytes([frame[n - 3], frame[n - 2]]) as u32;
    if got != (sum & 0xFFFF) {
        return Err("屏幕帧校验和不符".into());
    }
    Ok(())
}

/// QUERY / ABORT / INFO
pub fn control(op: Op) -> Vec<u8> {
    frame(op, 0, 0, 0, &[]).unwrap_or_default()
}

/// LIST：offset 为目录文本的行偏移
pub fn list_req(offset: u8) -> Vec<u8> {
    frame(Op::List, offset, 0, 0, &[]).unwrap_or_default()
}

/// REMOVE：slot 1..=4
pub fn remove_req(slot: u8) -> Result<Vec<u8>, String> {
    if slot < 1 || slot > SLOTS {
        return Err(format!("槽位只能是 1..{SLOTS}"));
    }
    frame(Op::Remove, slot, 0, 0, &[])
}

/// 素材记录头：`S<槽>      <类型>` 11 字节 + 长度 u32 + CRC16 u16 = 17 字节
pub fn header(slot: u8, ext: Ext, len: usize, crc: u16) -> Result<[u8; 17], String> {
    if slot < 1 || slot > SLOTS {
        return Err(format!("槽位只能是 1..{SLOTS}"));
    }
    if len == 0 || len > 65536 * CHUNK {
        return Err("素材长度超出协议范围".into());
    }
    let mut h = [0u8; 17];
    let name = format!("S{slot}      {}", ext.as_str());
    h[..11].copy_from_slice(name.as_bytes());
    h[11..15].copy_from_slice(&(len as u32).to_le_bytes());
    h[15..17].copy_from_slice(&crc.to_le_bytes());
    Ok(h)
}

/// BEGIN
pub fn begin_req(slot: u8, ext: Ext, len: usize, crc: u16, reclaim: bool) -> Result<Vec<u8>, String> {
    ext.check_len(len)?;
    let h = header(slot, ext, len, crc)?;
    frame(Op::Begin, 0, 0, if reclaim { 1 } else { 0 }, &h)
}

/// DATA：seq 为分片序号
pub fn data_req(seq: u16, chunk: &[u8]) -> Result<Vec<u8>, String> {
    if chunk.is_empty() || chunk.len() > CHUNK {
        return Err(format!("分片长度必须是 1..{CHUNK}"));
    }
    frame(Op::Data, seq as u8, (seq >> 8) as u8, 0, chunk)
}

/// END：携带整份素材的 CRC16
pub fn end_req(crc: u16) -> Vec<u8> {
    frame(Op::End, 0, 0, 0, &crc.to_le_bytes()).unwrap_or_default()
}

/// CRC-16/CCITT-FALSE（poly 0x1021，初值 0xFFFF），官方用来给素材和文件头做校验
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for b in data {
        crc ^= (*b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

/// 一个槽位里的素材
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotFile {
    pub slot: Option<u8>,
    pub ext: Option<Ext>,
    pub size: u32,
    pub name: String,
}

/// 解析参数 133 的目录文本
pub fn parse_list(text: &[u8], count: usize) -> Result<Vec<SlotFile>, String> {
    let s = String::from_utf8_lossy(text);
    let s = s.trim_end_matches('\0');
    let mut out = Vec::new();
    for line in s.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut it = line.split_whitespace();
        let name = it.next().ok_or_else(|| format!("目录行格式不对：{line}"))?;
        let size = it.next().ok_or_else(|| format!("目录行缺少字节数：{line}"))?;
        let size: u32 = size.parse().map_err(|_| format!("目录行字节数不是数字：{line}"))?;
        let mut slot = None;
        let mut ext = None;
        if let Some(rest) = name.strip_prefix('S') {
            let mut parts = rest.split('.');
            if let (Some(a), Some(b)) = (parts.next(), parts.next()) {
                if let Ok(v) = a.parse::<u8>() {
                    if (1..=SLOTS).contains(&v) {
                        slot = Some(v);
                        ext = Ext::parse(b);
                    }
                }
            }
        }
        out.push(SlotFile { slot, ext, size, name: name.to_string() });
    }
    if out.len() != count {
        return Err(format!("目录行数 {} 与屏幕报告的数量 {count} 不一致", out.len()));
    }
    let mut names: Vec<&str> = out.iter().map(|f| f.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    if names.len() != out.len() {
        return Err("目录里有重名素材".into());
    }
    Ok(out)
}

/// RGBA（320×172×4）转 RGB565 小端 BIN，与官方 `LCD像素长度必须为320×172 RGBA` 那条一致
pub fn encode_bin(rgba: &[u8]) -> Result<Vec<u8>, String> {
    if rgba.len() != LCD_W * LCD_H * 4 {
        return Err(format!("像素数据应为 {} 字节，收到 {}", LCD_W * LCD_H * 4, rgba.len()));
    }
    let mut out = vec![0u8; BIN_BYTES];
    for i in 0..LCD_W * LCD_H {
        let p = i * 4;
        let a = rgba[p + 3] as u32;
        // 官方是「按 alpha 预乘后取高位」，这里保持同样取舍
        let r = (rgba[p] as u32 * a / 255) & 0xF8;
        let g = (rgba[p + 1] as u32 * a / 255) & 0xFC;
        let b = (rgba[p + 2] as u32 * a / 255) & 0xF8;
        let v: u16 = ((r << 8) | (g << 3) | (b >> 3)) as u16;
        out[i * 2] = v as u8;
        out[i * 2 + 1] = (v >> 8) as u8;
    }
    Ok(out)
}

/// BIN 转回 RGBA（做缩略图用）
pub fn decode_bin(bin: &[u8]) -> Result<Vec<u8>, String> {
    if bin.len() != BIN_BYTES {
        return Err(format!("BIN 长度应为 {BIN_BYTES}，收到 {}", bin.len()));
    }
    let mut out = vec![0u8; LCD_W * LCD_H * 4];
    for i in 0..LCD_W * LCD_H {
        let v = u16::from_le_bytes([bin[i * 2], bin[i * 2 + 1]]);
        let r = (v >> 11) & 0x1F;
        let g = (v >> 5) & 0x3F;
        let b = v & 0x1F;
        out[i * 4] = (r as u32 * 255 / 31) as u8;
        out[i * 4 + 1] = (g as u32 * 255 / 63) as u8;
        out[i * 4 + 2] = (b as u32 * 255 / 31) as u8;
        out[i * 4 + 3] = 255;
    }
    Ok(out)
}

/// 把一份素材切成 DATA 帧序列的序号上限
pub fn packet_count(len: usize) -> usize {
    (len + CHUNK - 1) / CHUNK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc16_known_vector() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }

    #[test]
    fn control_frame_shape() {
        let f = control(Op::Info);
        assert_eq!(f.len(), 11);
        assert_eq!(&f[..8], &[0xBE, 0x1A, 11, 10, 0, 0, 0, 0]);
        assert_eq!(f[10], 0xED);
        validate(&f).unwrap();
    }

    #[test]
    fn begin_frame_is_28_bytes() {
        let data = vec![0u8; BIN_BYTES];
        let crc = crc16(&data);
        let f = begin_req(2, Ext::Bin, data.len(), crc, false).unwrap();
        assert_eq!(f.len(), 28);
        assert_eq!(&f[3..8], &[1, 0, 0, 0, 0]);
        assert_eq!(&f[8..19], b"S2      BIN");
        assert_eq!(u32::from_le_bytes([f[19], f[20], f[21], f[22]]), BIN_BYTES as u32);
        validate(&f).unwrap();
    }

    #[test]
    fn data_frame_carries_seq() {
        let chunk = vec![7u8; CHUNK];
        let f = data_req(0x0102, &chunk).unwrap();
        assert_eq!(f[3], 2);
        assert_eq!(f[4], 0x02);
        assert_eq!(f[5], 0x01);
        assert_eq!(f.len(), 11 + CHUNK);
        validate(&f).unwrap();
    }

    #[test]
    fn end_frame_is_13_bytes() {
        let f = end_req(0x1234);
        assert_eq!(f.len(), 13);
        assert_eq!(&f[8..10], &[0x34, 0x12]);
        validate(&f).unwrap();
    }

    #[test]
    fn remove_needs_valid_slot() {
        assert!(remove_req(0).is_err());
        assert!(remove_req(5).is_err());
        let f = remove_req(3).unwrap();
        assert_eq!(f[4], 3);
    }

    #[test]
    fn bin_roundtrip_and_length() {
        let mut rgba = vec![0u8; LCD_W * LCD_H * 4];
        for i in 0..LCD_W * LCD_H {
            rgba[i * 4] = 255;
            rgba[i * 4 + 3] = 255;
        }
        let bin = encode_bin(&rgba).unwrap();
        assert_eq!(bin.len(), BIN_BYTES);
        // 纯红 = 0xF800 小端 0x00, 0xF8
        assert_eq!(bin[0], 0x00);
        assert_eq!(bin[1], 0xF8);
        let back = decode_bin(&bin).unwrap();
        assert_eq!(back[0], 255);
        assert_eq!(back[1], 0);
    }

    #[test]
    fn encode_bin_rejects_wrong_size() {
        assert!(encode_bin(&vec![0u8; 100]).is_err());
    }

    #[test]
    fn parse_list_reads_slots() {
        let text = b"S1.GIF 1234\nS3.BIN 110080\n";
        let v = parse_list(text, 2).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].slot, Some(1));
        assert_eq!(v[0].ext, Some(Ext::Gif));
        assert_eq!(v[0].size, 1234);
        assert_eq!(v[1].slot, Some(3));
        assert_eq!(v[1].ext, Some(Ext::Bin));
    }

    #[test]
    fn parse_list_rejects_count_mismatch() {
        assert!(parse_list(b"S1.GIF 10\n", 2).is_err());
    }

    #[test]
    fn ack_parse() {
        let a = ack_from_bytes(&[2, 4, 0x10, 0x00]).unwrap();
        assert_eq!(a.sub, 2);
        assert_eq!(a.status, status::SPACE);
        assert_eq!(a.value, 16);
        assert!(!a.is_ok());
    }

    #[test]
    fn packet_count_math() {
        assert_eq!(packet_count(BIN_BYTES), 475);
        assert_eq!(packet_count(1), 1);
    }
}
