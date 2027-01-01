using System;
using System.Collections.Generic;
using System.Text.Json.Serialization;

namespace Rainy75Driver.Core.Models;

/// <summary>灯效模式参数（对应 Rust LightMode）。</summary>
public sealed class LightModeDto
{
    [JsonPropertyName("enabled")] public bool Enabled { get; set; }
    [JsonPropertyName("mode")] public byte Mode { get; set; }
    [JsonPropertyName("h")] public byte H { get; set; }
    [JsonPropertyName("s")] public byte S { get; set; }
    [JsonPropertyName("v")] public byte V { get; set; }
    [JsonPropertyName("speed")] public byte Speed { get; set; }
    [JsonPropertyName("direction")] public byte Direction { get; set; }
    [JsonPropertyName("keep6")] public byte Keep6 { get; set; }
    [JsonPropertyName("colorMode")] public byte ColorMode { get; set; }
}

/// <summary>IPS 彩屏文件条目。</summary>
public sealed class IpsFileDto
{
    [JsonPropertyName("name")] public string Name { get; set; } = "";
    [JsonPropertyName("size")] public long Size { get; set; }
    [JsonPropertyName("slot")] public byte? Slot { get; set; }
    [JsonPropertyName("ext")] public string? Ext { get; set; }
}

/// <summary>设备快照（对应 Rust Snapshot，分页懒加载字段在后续迭代补全）。</summary>
public sealed class SnapshotDto
{
    [JsonPropertyName("fw")] public byte[] Fw { get; set; } = Array.Empty<byte>();
    [JsonPropertyName("fwText")] public string FwText { get; set; } = "";
    [JsonPropertyName("curProfile")] public byte CurProfile { get; set; }
    [JsonPropertyName("names")] public List<string> Names { get; set; } = new();
    [JsonPropertyName("layers")] public List<List<short>> Layers { get; set; } = new();
    [JsonPropertyName("light")] public LightModeDto Light { get; set; } = new();
    [JsonPropertyName("rgb")] public List<List<byte>> Rgb { get; set; } = new();
    [JsonPropertyName("stat")] public List<byte> Stat { get; set; } = new();
    [JsonPropertyName("debounceDown")] public byte DebounceDown { get; set; }
    [JsonPropertyName("debounceUp")] public byte DebounceUp { get; set; }
    [JsonPropertyName("sleep")] public List<ushort> Sleep { get; set; } = new();
    [JsonPropertyName("rate")] public byte Rate { get; set; }
    [JsonPropertyName("keysTotal")] public long KeysTotal { get; set; }
    [JsonPropertyName("uptime")] public long Uptime { get; set; }
    [JsonPropertyName("moduleType")] public byte? ModuleType { get; set; }
    [JsonPropertyName("ipsVersion")] public ushort? IpsVersion { get; set; }
    [JsonPropertyName("matrixCfg")] public List<byte> MatrixCfg { get; set; } = new();
    [JsonPropertyName("matrixFlags")] public List<byte> MatrixFlags { get; set; } = new();
    [JsonPropertyName("matrixRgb")] public List<List<byte>> MatrixRgb { get; set; } = new();
    [JsonPropertyName("ipsFiles")] public List<IpsFileDto>? IpsFiles { get; set; }
}

/// <summary>电量遥测。</summary>
public sealed class BatteryDto
{
    [JsonPropertyName("percent")] public byte? Percent { get; set; }
    [JsonPropertyName("charge")] public byte? Charge { get; set; }
}
