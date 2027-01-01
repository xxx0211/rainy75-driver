# Rainy75 V2 驱动（WinUI 3 重写版）

纯原生桌面驱动，**Rust 核心库（设备 / HID / 协议 / 灯效 / 律动 / 音频 / IPS）+ C# WinUI 3 外壳**。
视觉以两张液态玻璃效果图为准：淡蓝紫渐变底、半透明磨砂卡片、彩虹半透明键帽、紫色主色。

## 目录结构

```
rainy75-driver/
├─ rust-core/                  # Rust 核心库（cdylib → rainy75_core.dll）
│  ├─ src/
│  │  ├─ lib.rs                # 模块声明与重导出
│  │  ├─ ffi.rs                # C ABI 桥接：JSON 命令 / 事件
│  │  ├─ device.rs             # 设备 worker（会话 / 热插拔 / 电池轮询 / 上传进度）
│  │  ├─ hid.rs proto.rs       # HID 枚举读写、寄存器协议
│  │  ├─ lightfx.rs rhythm.rs audio.rs ips.rs layout.rs swcfg.rs
├─ app/
│  └─ Rainy75Driver/           # C# WinUI 3 应用
│     ├─ Rainy75Driver.csproj
│     ├─ Program.cs App.xaml(.cs) MainWindow.xaml(.cs)
│     ├─ Core/
│     │  ├─ NativeDriver.cs    # P/Invoke 声明
│     │  ├─ DriverBridge.cs    # 句柄 / 轮询 / 事件派发
│     │  └─ Models/            # 快照与命令 DTO
│     ├─ Views/ ViewModels/
├─ assets/                     # 贴图 / 字体资源（允许内嵌）
└─ .github/workflows/build.yml  # windows-latest CI 出包
```

## 分层与 FFI 契约

- **命令**：C# → `rs_driver_send`，JSON 对象 `{ "t": <命令名>, ...参数 }`，UTF-8。
- **事件**：Rust → `rs_driver_poll`，一次返回事件数组 JSON 字符串；高频实时灯效帧走 `rs_driver_send_rt`（164 字节 RGB565，不经过 JSON）。
- **线程模型**：Rust 设备 worker 独立线程；C# UI 线程按 ~30 Hz 轮询事件并在 UI 线程派发；命令经 mpsc 队列下发。
- 跨边界字符串由 Rust 分配，C# 读完调用 `rs_string_free` 释放。

## 复用 / 重写映射

| 现有 Rust 模块 | 处置 | 说明 |
| --- | --- | --- |
| hid / proto / device / lightfx / rhythm / audio / ips / layout / swcfg | 复用进 rust-core | 设备枚举、读写、协议、灯效模拟、律动、音频采集、IPS 编解码、键位、配置 |
| app / pages / ui / d2d / gdiplus / theme | 重写为 C# WinUI 视图与 ViewModel | 原 Win32 自绘 UI 层全部替换 |

## 构建

- **CI**：推送后由 `.github/workflows/build.yml` 在 `windows-latest` 上编译 Rust MSVC cdylib、复制到应用原生目录、`dotnet build` 并上传产物。
- **本地（Windows）**：安装 .NET 8 SDK、Windows App SDK 2.7.2、Rust MSVC 工具链；先 `cargo build --release --target x86_64-pc-windows-msvc` 生成 DLL，再 `dotnet build`。

## 页面（8 项一级导航）

快速设置 · 重新映射按键 · 灯效 · 宏 · 高级键 · 工坊 · 键盘设置 · 软件设置。

## 待办与边界

- 快照 DTO 补全：高级键 / 绑定 / 宏动作 / 点阵屏字段在 C# 模型侧补齐。
- 视觉令牌：从效果图取色量尺寸，落成 XAML 资源字典（渐变背景、玻璃卡片、键帽彩虹配色、紫色主色）。
- 真机未验证项沿用既有结论：WASAPI 实时采集、USB 实时整帧写入、无线律动等以真机联调为准，不在演示截图中宣称完成。
