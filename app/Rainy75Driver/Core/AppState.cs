using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text.Json;
using Rainy75Driver.Core.Models;

namespace Rainy75Driver.Core;

/// <summary>
/// 全局应用状态：持有目录与设备快照，订阅核心库事件并在 UI 线程通知各页面刷新。
/// </summary>
public sealed class AppState
{
    public static AppState Current { get; } = new();

    private static readonly JsonSerializerOptions JsonOpts = new() { PropertyNameCaseInsensitive = true };

    private DriverBridge? _bridge;

    public CatalogDto Catalog { get; private set; } = new();
    public SnapshotDto Snap { get; private set; } = new();

    public bool Connected { get; private set; }
    public string Link { get; private set; } = "";
    public string StatusText { get; private set; } = "正在连接…";
    public byte? BatteryPercent { get; private set; }
    public byte? BatteryCharge { get; private set; }

    /// <summary>状态/快照/电量变化（UI 线程）。</summary>
    public event Action? Changed;

    /// <summary>实时灯光帧（82 灯 RGB）。</summary>
    public event Action<List<List<byte>>>? PreviewRgb;

    /// <summary>核心库提示消息。</summary>
    public event Action<string, bool>? Toast;

    /// <summary>IPS 上传进度。</summary>
    public event Action<int, int>? IpsProgress;

    public string LinkLabel => Link == "Wireless" ? "2.4G" : Link == "Usb" ? "USB" : "—";

    public string DeviceTitle => "Rainy75 V2";

    /// <summary>初始化目录与事件订阅（在窗口创建前调用一次）。</summary>
    public void Init(DriverBridge bridge)
    {
        _bridge = bridge;
        try
        {
            int len = NativeDriver.rs_catalog_json(out IntPtr ptr);
            if (ptr != IntPtr.Zero)
            {
                string json = Marshal.PtrToStringUTF8(ptr) ?? "{}";
                NativeDriver.rs_string_free(ptr);
                if (len > 0)
                {
                    Catalog = JsonSerializer.Deserialize<CatalogDto>(json, JsonOpts) ?? new CatalogDto();
                }
            }
        }
        catch (Exception ex)
        {
            Debug.WriteLine($"[catalog] {ex}");
        }
        bridge.EventReceived += OnEvent;
    }

    private void OnEvent(JsonElement ev)
    {
        string t = ev.TryGetProperty("t", out var te) ? te.GetString() ?? "" : "";
        switch (t)
        {
            case "Status":
                Connected = ev.TryGetProperty("connected", out var c) && c.GetBoolean();
                Link = ev.TryGetProperty("link", out var l) ? l.GetString() ?? "" : "";
                StatusText = ev.TryGetProperty("text", out var tx) ? tx.GetString() ?? "" : "";
                break;
            case "Snapshot":
                if (ev.TryGetProperty("snap", out var s)) Snap = ParseSnap(s) ?? Snap;
                break;
            case "Partial":
                if (ev.TryGetProperty("snap", out var ps) && ev.TryGetProperty("mask", out var mk))
                {
                    MergePartial(mk.GetInt32(), ParseSnap(ps));
                }
                break;
            case "Battery":
                BatteryPercent = ReadNullableByte(ev, "percent");
                BatteryCharge = ReadNullableByte(ev, "charge");
                break;
            case "PreviewRgb":
                if (ev.TryGetProperty("rgb", out var rgb) && rgb.ValueKind == JsonValueKind.Array)
                {
                    try
                    {
                        var frame = JsonSerializer.Deserialize<List<List<byte>>>(rgb.GetRawText(), JsonOpts);
                        if (frame != null) PreviewRgb?.Invoke(frame);
                    }
                    catch (Exception ex) { Debug.WriteLine($"[preview] {ex}"); }
                }
                return;
            case "PreviewFailed":
                return;
            case "Toast":
                Toast?.Invoke(ev.TryGetProperty("text", out var tt) ? tt.GetString() ?? "" : "", ev.TryGetProperty("error", out var er) && er.GetBoolean());
                return;
            case "IpsProgress":
                IpsProgress?.Invoke(ev.TryGetProperty("percent", out var pc) ? pc.GetInt32() : 0, ev.TryGetProperty("phase", out var ph) ? ph.GetInt32() : 0);
                return;
            case "IpsDone":
                if (ev.TryGetProperty("files", out var fs) && fs.ValueKind == JsonValueKind.Array)
                {
                    try { Snap.IpsFiles = JsonSerializer.Deserialize<List<IpsFileDto>>(fs.GetRawText(), JsonOpts) ?? new(); }
                    catch (Exception ex) { Debug.WriteLine($"[ips] {ex}"); }
                }
                Toast?.Invoke(ev.TryGetProperty("text", out var it) ? it.GetString() ?? "" : "", !(ev.TryGetProperty("ok", out var ok) && ok.GetBoolean()));
                break;
            default:
                return;
        }
        Changed?.Invoke();
    }

    private static SnapshotDto? ParseSnap(JsonElement el)
    {
        try { return JsonSerializer.Deserialize<SnapshotDto>(el.GetRawText(), JsonOpts); }
        catch (Exception ex) { Debug.WriteLine($"[snap] {ex}"); return null; }
    }

    private void MergePartial(int mask, SnapshotDto? p)
    {
        if (p == null) return;
        if ((mask & 1) != 0) Snap.Layers = p.Layers;
        if ((mask & 2) != 0) { Snap.Adv = p.Adv; Snap.AdvMode = p.AdvMode; }
        if ((mask & 4) != 0) { Snap.Binding = p.Binding; Snap.BindKey = p.BindKey; }
        if ((mask & 8) != 0) { Snap.MacroEn = p.MacroEn; Snap.MacroActions = p.MacroActions; }
        if ((mask & 16) != 0)
        {
            Snap.ModuleType = p.ModuleType;
            Snap.IpsVersion = p.IpsVersion;
            Snap.MatrixCfg = p.MatrixCfg;
            Snap.MatrixFlags = p.MatrixFlags;
            Snap.MatrixRgb = p.MatrixRgb;
            Snap.IpsFiles = p.IpsFiles;
        }
    }

    private static byte? ReadNullableByte(JsonElement ev, string name)
    {
        if (!ev.TryGetProperty(name, out var v) || v.ValueKind == JsonValueKind.Null) return null;
        return v.TryGetByte(out var b) ? b : null;
    }

    // ---------------------------------------------------------------- 命令下发

    public void Send(string json) => _bridge?.Send(json);

    public void Rescan() => Send("{\"t\":\"Rescan\"}");
    public void Refresh() => Send("{\"t\":\"Refresh\"}");
    public void Ensure(int mask) => Send($"{{\"t\":\"Ensure\",\"mask\":{mask}}}");

    public void SetKey(int layer, int idx, int code) =>
        Send($"{{\"t\":\"SetKey\",\"layer\":{layer},\"idx\":{idx},\"code\":{code}}}");

    public void ResetLayer(int layer) => Send($"{{\"t\":\"ResetLayer\",\"layer\":{layer}}}");

    public void SetLight(LightModeDto m)
    {
        Send(JsonSerializer.Serialize(new Dictionary<string, object>
        {
            ["t"] = "SetLightMode",
            ["enabled"] = m.Enabled,
            ["mode"] = m.Mode,
            ["h"] = m.H,
            ["s"] = m.S,
            ["v"] = m.V,
            ["speed"] = m.Speed,
            ["direction"] = m.Direction,
            ["keep6"] = m.Keep6,
            ["color_mode"] = m.ColorMode,
        }));
    }

    public void SetRate(int rate) => Send($"{{\"t\":\"SetRate\",\"rate\":{rate}}}");
    public void SetDebounce(int down, int up) => Send($"{{\"t\":\"SetDebounce\",\"down\":{down},\"up\":{up}}}");
    public void SetSleep(int lightMin, int deepMin) => Send($"{{\"t\":\"SetSleep\",\"lightMin\":{lightMin},\"deepMin\":{deepMin}}}");
    public void SetProfile(int p) => Send($"{{\"t\":\"SetProfile\",\"profile\":{p}}}");
    public void SetProfileName(int idx, string name) => Send(JsonSerializer.Serialize(new Dictionary<string, object>
    {
        ["t"] = "SetProfileName", ["idx"] = idx, ["name"] = name,
    }));
    public void SetLowBatt(int v) => Send($"{{\"t\":\"SetLowBatt\",\"value\":{v}}}");
    public void ReadPreview() => Send("{\"t\":\"ReadPreview\"}");

    // ---------------------------------------------------------------- 标签辅助

    public EffectDto? Effect(byte value)
    {
        foreach (var e in Catalog.Effects) if (e.Value == value) return e;
        return null;
    }

    public string EffectName(byte value) => Effect(value)?.Name ?? (value == 0 ? "未设置" : $"灯效 {value}");

    /// <summary>键码显示名：优先用目录表，其次走 Rust layout::keycode_name。</summary>
    public string CodeName(int code)
    {
        foreach (var c in Catalog.Codes) if (c.Code == code) return c.Name;
        return KeyLabel(code);
    }

    /// <summary>键帽上的短标签（Rust layout::key_label）。</summary>
    public string KeyLabel(int code)
    {
        try
        {
            IntPtr p = NativeDriver.rs_key_label(code);
            if (p == IntPtr.Zero) return code.ToString();
            string s = Marshal.PtrToStringUTF8(p) ?? code.ToString();
            NativeDriver.rs_string_free(p);
            return s;
        }
        catch { return code.ToString(); }
    }

    public KeyDefDto? KeyByIndex(int idx)
    {
        foreach (var k in Catalog.Keys) if (k.Index == idx) return k;
        return null;
    }

    public string KeyCap(int idx) => KeyByIndex(idx)?.Name ?? $"#{idx}";
}
