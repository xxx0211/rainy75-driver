//! Rainy75 V2 驱动核心库（设备 / HID / 协议 / 灯效 / 律动 / 音频 / IPS）。
//!
//! 本 crate 只包含与 UI 无关的底层能力，通过 `ffi` 模块以 C ABI 暴露给
//! C# WinUI 3 外壳（P/Invoke）。UI 表现层全部位于 C# 侧。

mod audio;
mod device;
mod hid;
mod ips;
mod layout;
mod lightfx;
mod proto;
mod rhythm;
mod swcfg;

mod ffi;

pub use device::{Cmd, Ev, Snapshot, Worker};
pub use proto::{Action, Adv, Battery, Binding, IpsFile, LightMode, MatrixCfg};
