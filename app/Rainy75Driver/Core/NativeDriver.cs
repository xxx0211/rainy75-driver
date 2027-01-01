using System;
using System.Runtime.InteropServices;
using System.Text;

namespace Rainy75Driver.Core;

/// <summary>
/// Rust 核心库（rainy75_core.dll）的原生 P/Invoke 声明。
/// 对应 rust-core/src/ffi.rs 导出的 C ABI。
/// </summary>
internal static class NativeDriver
{
    private const string Dll = "rainy75_core.dll";

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr rs_driver_create(int demo_kind);

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern void rs_driver_destroy(IntPtr driver);

    /// <summary>发送 JSON 命令（UTF-8，NUL 结尾由调用方补齐）。</summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern void rs_driver_send(IntPtr driver, byte[] json);

    /// <summary>下发 164 字节实时灯效帧（RGB565 打包）。</summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern void rs_driver_send_rt(IntPtr driver, byte[] frame, int len);

    /// <summary>
    /// 拉取全部事件，输出 JSON 数组字符串指针；返回事件数。
    /// 调用方必须用 <see cref="rs_string_free"/> 释放 out 指向的字符串。
    /// </summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern int rs_driver_poll(IntPtr driver, out IntPtr outPtr);

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern void rs_string_free(IntPtr s);

    /// <summary>读取静态目录 JSON（键位几何 / 灯效表 / 键码表 / 矩阵灯效），返回长度。</summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern int rs_catalog_json(out IntPtr outPtr);

    /// <summary>键码短标签（返回字符串需由 rs_string_free 释放）。</summary>
    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr rs_key_label(int code);

    /// <summary>把命令序列化为 Rust 侧期望的 UTF-8 NUL 结尾字节数组。</summary>
    public static byte[] ToCString(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        Array.Resize(ref bytes, bytes.Length + 1);
        bytes[^1] = 0;
        return bytes;
    }
}
