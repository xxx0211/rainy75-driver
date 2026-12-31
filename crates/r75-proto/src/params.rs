//! 参数表：Rainy75 V2 厂商协议的参数 ID、长度、元素大小与读写分片规则。

use crate::packet::MAX_PACKET_DATA;

/// 参数描述
#[derive(Clone, Copy, Debug)]
pub struct ParamSpec {
    pub id: u8,
    pub name: &'static str,
    pub len: usize,
    pub element: usize,
}

impl ParamSpec {
    /// 单帧能携带多少个元素
    pub fn elems_per_frame(&self) -> usize {
        (MAX_PACKET_DATA / self.element).max(1)
    }
}

pub const P_LAYER0: u8 = 2;
pub const P_ADV_MODE: u8 = 8;
pub const P_ADV_DATA: u8 = 9;
pub const P_BIND_KEY: u8 = 10;
pub const P_BIND_DATA: u8 = 11;
pub const P_KEY_RGB: u8 = 48;
pub const P_KEY_STATIC: u8 = 49;
pub const P_LIGHT_MODE: u8 = 50;
pub const P_MATRIX_RGB: u8 = 54;
pub const P_MATRIX_STATIC: u8 = 55;
pub const P_MATRIX_MODE: u8 = 56;
pub const P_REALTIME: u8 = 63;
pub const P_DEBOUNCE_DOWN: u8 = 65;
pub const P_DEBOUNCE_UP: u8 = 66;
pub const P_CONFIG_NAME: u8 = 67;
pub const P_FW_VERSION: u8 = 68;
pub const P_CURRENT_CONFIG: u8 = 69;
pub const P_ENABLED_CONFIGS: u8 = 70;
pub const P_SLEEP: u8 = 71;
pub const P_LOW_BATTERY: u8 = 72;
pub const P_REPORT_RATE: u8 = 78;
pub const P_MACRO_ENABLED: u8 = 80;
pub const P_MACRO_COUNT: u8 = 81;
pub const P_MACRO_OFFSET: u8 = 82;
pub const P_MACRO_DATA: u8 = 83;
pub const P_INPUT_MODE: u8 = 135;

/// 全部参数
pub static PARAMS: &[ParamSpec] = &[
    ParamSpec { id: P_LAYER0, name: "按键层 1", len: 168, element: 2 },
    ParamSpec { id: P_LAYER0 + 1, name: "按键层 2", len: 168, element: 2 },
    ParamSpec { id: P_LAYER0 + 2, name: "按键层 3", len: 168, element: 2 },
    ParamSpec { id: P_LAYER0 + 3, name: "按键层 4", len: 168, element: 2 },
    ParamSpec { id: P_LAYER0 + 4, name: "按键层 5", len: 168, element: 2 },
    ParamSpec { id: P_LAYER0 + 5, name: "按键层 6", len: 168, element: 2 },
    ParamSpec { id: P_ADV_MODE, name: "高级键模式", len: 40, element: 1 },
    ParamSpec { id: P_ADV_DATA, name: "高级键数据", len: 480, element: 12 },
    ParamSpec { id: P_BIND_KEY, name: "宏绑定键", len: 40, element: 1 },
    ParamSpec { id: P_BIND_DATA, name: "宏绑定数据", len: 320, element: 8 },
    ParamSpec { id: P_KEY_RGB, name: "按键静态颜色", len: 246, element: 3 },
    ParamSpec { id: P_KEY_STATIC, name: "按键静态标记", len: 82, element: 1 },
    ParamSpec { id: P_LIGHT_MODE, name: "按键灯效", len: 8, element: 1 },
    ParamSpec { id: P_MATRIX_RGB, name: "矩阵灯颜色", len: 147, element: 3 },
    ParamSpec { id: P_MATRIX_STATIC, name: "矩阵灯静态标记", len: 49, element: 1 },
    ParamSpec { id: P_MATRIX_MODE, name: "矩阵灯效", len: 8, element: 1 },
    ParamSpec { id: P_DEBOUNCE_DOWN, name: "按下消抖", len: 81, element: 1 },
    ParamSpec { id: P_DEBOUNCE_UP, name: "抬起消抖", len: 81, element: 1 },
    ParamSpec { id: P_CONFIG_NAME, name: "配置名称", len: 256, element: 4 },
    ParamSpec { id: P_FW_VERSION, name: "主固件版本", len: 4, element: 1 },
    ParamSpec { id: P_CURRENT_CONFIG, name: "当前配置", len: 1, element: 1 },
    ParamSpec { id: P_ENABLED_CONFIGS, name: "启用配置", len: 4, element: 1 },
    ParamSpec { id: P_SLEEP, name: "休眠时间", len: 4, element: 2 },
    ParamSpec { id: P_REPORT_RATE, name: "回报率", len: 1, element: 1 },
    ParamSpec { id: P_MACRO_ENABLED, name: "宏使能", len: 20, element: 1 },
    ParamSpec { id: P_MACRO_COUNT, name: "宏动作数", len: 40, element: 2 },
    ParamSpec { id: P_MACRO_OFFSET, name: "宏偏移", len: 40, element: 2 },
    ParamSpec { id: P_MACRO_DATA, name: "宏动作区", len: 6556, element: 1 },
    ParamSpec { id: P_INPUT_MODE, name: "系统模式", len: 2, element: 1 },
];

pub fn spec(id: u8) -> Option<&'static ParamSpec> {
    PARAMS.iter().find(|p| p.id == id)
}

/// 读参数分片：(偏移, 长度)，偏移以字节计，长度按元素对齐且不超过单帧上限
pub fn read_chunks(total: usize, element: usize) -> Vec<(u16, u8)> {
    let mut out = Vec::new();
    let mut off = 0usize;
    while off < total {
        let remain = total - off;
        let max_bytes = MAX_PACKET_DATA.min(255);
        let n = if element == 0 { max_bytes } else { (max_bytes / element).max(1) * element };
        let take = remain.min(n);
        out.push((off as u16, take as u8));
        off += take;
    }
    out
}

/// 写参数分片：(偏移, 数据切片长度)
pub fn write_chunks(total: usize, element: usize) -> Vec<(usize, usize)> {
    read_chunks(total, element).into_iter().map(|(o, l)| (o as usize, l as usize)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunking_respects_element_and_limit() {
        let chunks = read_chunks(6555, 5);
        assert!(chunks.len() > 1);
        for (_, l) in &chunks {
            assert!(*l as usize <= MAX_PACKET_DATA);
            assert_eq!(*l as usize % 5, 0);
        }
        // 宏动作区 6556 字节，但动作是 5 字节元素，实际只用 1311 个动作 = 6555 字节
        let sum: usize = chunks.iter().map(|(_, l)| *l as usize).sum();
        assert_eq!(sum, 6555);
    }

    #[test]
    fn single_element_param() {
        assert_eq!(read_chunks(1, 1), vec![(0, 1)]);
        assert_eq!(read_chunks(256, 4).len(), 2);
    }
}
