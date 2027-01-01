using System;
using System.Runtime.InteropServices;
using System.Text.Json;
using Microsoft.UI.Xaml;

namespace Rainy75Driver.Core;

/// <summary>
/// 桥接 C# 外壳与 Rust 核心库：持有驱动句柄，按节拍在 UI 线程轮询事件并派发。
/// 命令由页面/ViewModel 序列化为 JSON 后经 <see cref="Send"/> 下发。
/// </summary>
public sealed class DriverBridge : IDisposable
{
    private IntPtr _handle;
    private DispatcherTimer? _pollTimer;
    private bool _disposed;

    /// <summary>收到一条核心库事件（已解析为 JSON 元素，含 "t" 字段）。</summary>
    public event Action<JsonElement>? EventReceived;

    /// <summary>启动设备 worker 与事件轮询。</summary>
    public void Start(int demoKind = 0)
    {
        if (_handle != IntPtr.Zero) return;
        _handle = NativeDriver.rs_driver_create(demoKind);

        _pollTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(33) };
        _pollTimer.Tick += (_, _) => Poll();
        _pollTimer.Start();
    }

    private void Poll()
    {
        if (_handle == IntPtr.Zero || _disposed) return;
        int count = NativeDriver.rs_driver_poll(_handle, out var ptr);
        if (count == 0 || ptr == IntPtr.Zero) return;
        try
        {
            string json = Marshal.PtrToStringUTF8(ptr)!;
            using var doc = JsonDocument.Parse(json);
            foreach (var ev in doc.RootElement.EnumerateArray())
            {
                EventReceived?.Invoke(ev);
            }
        }
        catch (JsonException)
        {
            // 单条事件解析失败不中断轮询
        }
        finally
        {
            NativeDriver.rs_string_free(ptr);
        }
    }

    /// <summary>下发一条 JSON 命令。</summary>
    public void Send(string commandJson)
    {
        if (_handle == IntPtr.Zero) return;
        NativeDriver.rs_driver_send(_handle, NativeDriver.ToCString(commandJson));
    }

    /// <summary>下发一帧实时灯效（164 字节 RGB565）。</summary>
    public void SendRt(byte[] frame)
    {
        if (_handle == IntPtr.Zero || frame.Length != 164) return;
        NativeDriver.rs_driver_send_rt(_handle, frame, frame.Length);
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _pollTimer?.Stop();
        if (_handle != IntPtr.Zero)
        {
            NativeDriver.rs_driver_destroy(_handle);
            _handle = IntPtr.Zero;
        }
    }
}
