//! 报文层：Rainy75 V2（WOB）厂商 HID 报文组包与解析。
//!
//! 逆向自 WOB HUB 官方驱动的 WebHID 实现（`rainyrt` 协议）：
//!
//! * 帧头 `BE`、帧尾 `ED`，整帧带 16 位累加和（小端，覆盖校验和之前的所有字节）；
//! * 读参数：`BE E4 0A id len off_lo off_hi sum_lo sum_hi ED`（共 10 字节）；
//! * 读回包：`BE E4 (len+10) id len off_lo off_hi data.. sum_lo sum_hi ED`；
//! * 写参数：`BE E3 (len+10) id len off_lo off_hi data.. sum_lo sum_hi ED`；
//! * 短应答：`BE <cmd> 05 value ED`，`cmd` 为 `E3/F7/C0`，`value = 0` 表示成功；
//! * 单帧数据上限 245 字节，长数据按元素大小对齐分片。

/// 帧头
pub const MAGIC: u8 = 0xBE;
/// 帧尾
pub const TAIL: u8 = 0xED;

/// 单帧读取最多携带的数据字节（官方 `maxPacketDataBytes` = 245）
pub const MAX_PACKET_DATA: usize = 245;
/// 单帧写入最多携带的数据字节（官方写入按 240 对齐，留出余量）
pub const MAX_WRITE_DATA: usize = 240;

/// 命令号
pub mod cmd {
    /// 读参数
    pub const READ: u8 = 0xE4;
    /// 写参数
    pub const WRITE: u8 = 0xE3;
    /// 配置状态
    pub const CONFIG: u8 = 0xC0;
    /// 运行状态（扫描模式）
    pub const RUN: u8 = 0xF7;
    /// 电量查询/推送
    pub const BATTERY: u8 = 0xBB;
    /// 2.4G 会话开始/结束
    pub const WIRELESS: u8 = 0x93;
    /// 在线检查
    pub const ONLINE: u8 = 0x65;
    /// 接收器固件版本
    pub const RECEIVER_FW: u8 = 0xD1;
    /// 恢复出厂
    pub const RESET: u8 = 0xDF;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtoError {
    ShortFrame(usize),
    BadMagic,
    BadChecksum,
    UnexpectedCmd { want: u8, got: u8 },
    BadLength { want: usize, got: usize },
    DeviceError(u8),
    OutOfRange(String),
}

impl std::fmt::Display for ProtoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProtoError::ShortFrame(n) => write!(f, "报文长度不足（{n} 字节）"),
            ProtoError::BadMagic => write!(f, "报文头尾不合法"),
            ProtoError::BadChecksum => write!(f, "报文校验和不匹配"),
            ProtoError::UnexpectedCmd { want, got } => {
                write!(f, "应答命令号不符：期望 0x{want:02X}，收到 0x{got:02X}")
            }
            ProtoError::BadLength { want, got } => write!(f, "数据长度不符：期望 {want}，收到 {got}"),
            ProtoError::DeviceError(v) => write!(f, "设备返回失败（0x{v:02X}）"),
            ProtoError::OutOfRange(s) => write!(f, "取值越界：{s}"),
        }
    }
}

impl std::error::Error for ProtoError {}

/// 16 位累加和（小端）
pub fn checksum16(bytes: &[u8]) -> [u8; 2] {
    let sum = bytes.iter().fold(0u16, |acc, b| acc.wrapping_add(*b as u16));
    [sum as u8, (sum >> 8) as u8]
}

/// 构造读参数帧（10 字节）
pub fn build_read(id: u8, offset: u16, len: u8) -> Vec<u8> {
    let mut head = vec![MAGIC, cmd::READ, 0x0A, id, len, (offset & 0xFF) as u8, (offset >> 8) as u8];
    let sum = checksum16(&head);
    head.extend_from_slice(&sum);
    head.push(TAIL);
    head
}

/// 构造写参数帧（数据 + 10 字节开销）
pub fn build_write(id: u8, offset: u16, data: &[u8]) -> Vec<u8> {
    debug_assert!(data.len() <= MAX_PACKET_DATA);
    let total = (data.len() + 10) as u8;
    let mut frame = Vec::with_capacity(data.len() + 10);
    frame.extend_from_slice(&[
        MAGIC,
        cmd::WRITE,
        total,
        id,
        data.len() as u8,
        (offset & 0xFF) as u8,
        (offset >> 8) as u8,
    ]);
    frame.extend_from_slice(data);
    let sum = checksum16(&frame);
    frame.extend_from_slice(&sum);
    frame.push(TAIL);
    frame
}

/// 构造只带命令（可选一字节参数）的短帧：电量、无线开关、恢复出厂等
pub fn build_short(cmd_byte: u8, value: Option<u8>) -> Vec<u8> {
    match value {
        Some(v) => vec![MAGIC, cmd_byte, 0x05, v, TAIL],
        None => vec![MAGIC, cmd_byte, 0x04, TAIL],
    }
}

/// 解析读回包：返回 (参数 id, 偏移, 数据)
pub fn parse_read(frame: &[u8]) -> Result<(u8, u16, Vec<u8>), ProtoError> {
    if frame.len() < 10 {
        return Err(ProtoError::ShortFrame(frame.len()));
    }
    if frame[0] != MAGIC || *frame.last().unwrap_or(&0) != TAIL {
        return Err(ProtoError::BadMagic);
    }
    if frame[1] != cmd::READ {
        return Err(ProtoError::UnexpectedCmd { want: cmd::READ, got: frame[1] });
    }
    let id = frame[3];
    let len = frame[2].saturating_sub(10) as usize;
    let offset = u16::from_le_bytes([frame[5], frame[6]]);
    if frame.len() < len + 10 {
        return Err(ProtoError::BadLength { want: len + 10, got: frame.len() });
    }
    let body = &frame[..7 + len];
    let sum = checksum16(body);
    if sum[0] != frame[7 + len] || sum[1] != frame[8 + len] {
        return Err(ProtoError::BadChecksum);
    }
    Ok((id, offset, frame[7..7 + len].to_vec()))
}

/// 解析短应答，返回 (命令号, 结果值)
pub fn parse_ack(frame: &[u8]) -> Option<(u8, u8)> {
    // 官方 parseShortAck 只认可写参数 / 配置 / 运行模式三条命令的短应答，
    // 读参数（0xE4）永远回数据帧，不会是 5 字节短帧。
    let cmd = *frame.get(1)?;
    if frame.len() >= 5 && frame[0] == MAGIC && frame[2] == 0x05 && frame[4] == TAIL && is_ack_cmd(cmd) {
        Some((cmd, frame[3]))
    } else {
        None
    }
}

/// 会以短帧应答的命令
pub fn is_ack_cmd(cmd: u8) -> bool {
    matches!(cmd, cmd::WRITE | cmd::CONFIG | cmd::RUN | cmd::WIRELESS | cmd::RESET | cmd::ONLINE)
}

/// 解析在线检查应答：`BE 65 05 <online> ED`
pub fn parse_online(frame: &[u8]) -> Option<bool> {
    let (c, v) = parse_ack(frame)?;
    if c == cmd::ONLINE {
        Some(v != 0)
    } else {
        None
    }
}

/// 解析电量回包：普通 `BE BB <len> ... ED`，取第 4 字节百分比、第 5 字节充电状态。
pub fn parse_battery(frame: &[u8]) -> Option<(u8, u8)> {
    if frame.len() < 6 || frame[0] != MAGIC || frame[1] != cmd::BATTERY || *frame.last()? != TAIL {
        return None;
    }
    let pct = frame[3].min(100);
    let charge = frame.get(4).copied().unwrap_or(0);
    Some((pct, charge))
}

/// 接收器版本应答：`BE D1 07 <b0> <b1> <b2> ED`
pub fn parse_receiver_version(frame: &[u8]) -> Option<[u8; 3]> {
    if frame.len() == 7 && frame[0] == MAGIC && frame[1] == cmd::RECEIVER_FW && frame[6] == TAIL {
        Some([frame[3], frame[4], frame[5]])
    } else {
        None
    }
}

/// 传输层抽象：一次写一帧、一次读一帧
pub trait Transport {
    fn write_frame(&mut self, frame: &[u8]) -> Result<(), ProtoError>;
    fn read_frame(&mut self, timeout_ms: u64) -> Result<Vec<u8>, ProtoError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_frame_layout() {
        let f = build_read(2, 0, 168);
        assert_eq!(f.len(), 10);
        assert_eq!(&f[..7], &[0xBE, 0xE4, 0x0A, 0x02, 168, 0x00, 0x00]);
        assert_eq!(f[9], TAIL);
        let sum = checksum16(&f[..7]);
        assert_eq!(&f[7..9], &sum);
    }

    #[test]
    fn write_frame_roundtrip() {
        let data: Vec<u8> = (0..64).collect();
        let f = build_write(9, 12, &data);
        assert_eq!(f[0], MAGIC);
        assert_eq!(f[1], cmd::WRITE);
        assert_eq!(f[2] as usize, data.len() + 10);
        assert_eq!(f[3], 9);
        assert_eq!(f[4] as usize, data.len());
        assert_eq!(u16::from_le_bytes([f[5], f[6]]), 12);
        assert_eq!(&f[7..7 + data.len()], &data[..]);
        assert_eq!(f[f.len() - 1], TAIL);
    }

    #[test]
    fn parse_read_ok() {
        let data = [1u8, 2, 3, 4];
        let mut frame = vec![MAGIC, cmd::READ, (data.len() + 10) as u8, 68, data.len() as u8, 0, 0];
        frame.extend_from_slice(&data);
        let sum = checksum16(&frame);
        frame.extend_from_slice(&sum);
        frame.push(TAIL);
        let (id, off, out) = parse_read(&frame).unwrap();
        assert_eq!(id, 68);
        assert_eq!(off, 0);
        assert_eq!(out, data);
    }

    #[test]
    fn parse_read_bad_sum() {
        let mut frame = vec![MAGIC, cmd::READ, 12, 68, 2, 0, 0, 1, 2];
        frame.extend_from_slice(&[0, 0, TAIL]);
        assert_eq!(parse_read(&frame).unwrap_err(), ProtoError::BadChecksum);
    }

    #[test]
    fn short_ack() {
        assert_eq!(parse_ack(&[0xBE, 0xE3, 0x05, 0x00, 0xED]), Some((0xE3, 0)));
        assert_eq!(parse_ack(&[0xBE, 0xF7, 0x05, 0x01, 0xED]), Some((0xF7, 1)));
        assert_eq!(parse_ack(&[0xBE, 0xE4, 0x05, 0x00, 0xED]), None);
    }

    #[test]
    fn battery_and_online() {
        assert_eq!(parse_battery(&[0xBE, 0xBB, 0x06, 88, 1, 0xED]), Some((88, 1)));
        assert_eq!(parse_online(&[0xBE, 0x65, 0x05, 1, 0xED]), Some(true));
        assert_eq!(parse_receiver_version(&[0xBE, 0xD1, 0x07, 1, 2, 3, 0xED]), Some([1, 2, 3]));
    }
}
