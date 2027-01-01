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

/// <summary>高级键槽位（对应 Rust proto::Adv）。</summary>
public sealed class AdvDto
{
    [JsonPropertyName("mode")] public byte Mode { get; set; }
    [JsonPropertyName("layer")] public byte Layer { get; set; }
    [JsonPropertyName("key1")] public byte Key1 { get; set; }
    [JsonPropertyName("key2")] public byte Key2 { get; set; }
    [JsonPropertyName("socd")] public byte Socd { get; set; }
    [JsonPropertyName("inMods")] public byte InMods { get; set; }
    [JsonPropertyName("outMods")] public byte OutMods { get; set; }
    [JsonPropertyName("outCode")] public int OutCode { get; set; }
    [JsonPropertyName("hold")] public byte Hold { get; set; }
}

/// <summary>宏绑定槽位（对应 Rust proto::Binding）。</summary>
public sealed class BindingDto
{
    [JsonPropertyName("key")] public byte Key { get; set; }
    [JsonPropertyName("layer")] public byte Layer { get; set; }
    [JsonPropertyName("stop")] public byte Stop { get; set; }
    [JsonPropertyName("macroId")] public byte MacroId { get; set; }
    [JsonPropertyName("repeat")] public uint Repeat { get; set; }
}

/// <summary>宏动作（对应 Rust proto::Action）。</summary>
public sealed class MacroActionDto
{
    [JsonPropertyName("code")] public int Code { get; set; }
    [JsonPropertyName("down")] public bool Down { get; set; }
    [JsonPropertyName("delay")] public ushort Delay { get; set; }
}

/// <summary>IPS 彩屏文件条目。</summary>
public sealed class IpsFileDto
{
    [JsonPropertyName("name")] public string Name { get; set; } = "";
    [JsonPropertyName("size")] public long Size { get; set; }
    [JsonPropertyName("slot")] public byte? Slot { get; set; }
    [JsonPropertyName("ext")] public string? Ext { get; set; }
}

/// <summary>设备快照（对应 Rust Snapshot）。</summary>
public sealed class SnapshotDto
{
    [JsonPropertyName("fw")] public List<byte> Fw { get; set; } = new();
    [JsonPropertyName("fwText")] public string FwText { get; set; } = "";
    [JsonPropertyName("curProfile")] public byte CurProfile { get; set; }
    [JsonPropertyName("extra")] public List<byte> Extra { get; set; } = new();
    [JsonPropertyName("names")] public List<string> Names { get; set; } = new();
    [JsonPropertyName("layers")] public List<List<ushort>> Layers { get; set; } = new();
    [JsonPropertyName("light")] public LightModeDto Light { get; set; } = new();
    [JsonPropertyName("rgb")] public List<List<byte>> Rgb { get; set; } = new();
    [JsonPropertyName("stat")] public List<byte> Stat { get; set; } = new();
    [JsonPropertyName("adv")] public List<AdvDto> Adv { get; set; } = new();
    [JsonPropertyName("advMode")] public List<byte> AdvMode { get; set; } = new();
    [JsonPropertyName("binding")] public List<BindingDto> Binding { get; set; } = new();
    [JsonPropertyName("bindKey")] public List<byte> BindKey { get; set; } = new();
    [JsonPropertyName("macroEn")] public List<byte> MacroEn { get; set; } = new();
    [JsonPropertyName("macroActions")] public List<List<MacroActionDto>> MacroActions { get; set; } = new();
    [JsonPropertyName("lowBatt")] public byte LowBatt { get; set; }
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

/// <summary>键位几何（来自 Rust layout::KEYS）。</summary>
public sealed class KeyDefDto
{
    [JsonPropertyName("name")] public string Name { get; set; } = "";
    [JsonPropertyName("x")] public double X { get; set; }
    [JsonPropertyName("y")] public double Y { get; set; }
    [JsonPropertyName("w")] public double W { get; set; }
    [JsonPropertyName("h")] public double H { get; set; }
    [JsonPropertyName("index")] public int Index { get; set; }
    [JsonPropertyName("light")] public int Light { get; set; }
}

public sealed class EffectDto
{
    [JsonPropertyName("value")] public byte Value { get; set; }
    [JsonPropertyName("name")] public string Name { get; set; } = "";
    [JsonPropertyName("desc")] public string Desc { get; set; } = "";
    [JsonPropertyName("group")] public byte Group { get; set; }
}

public sealed class CodeDto
{
    [JsonPropertyName("code")] public int Code { get; set; }
    [JsonPropertyName("name")] public string Name { get; set; } = "";
    [JsonPropertyName("label")] public string Label { get; set; } = "";
    public override string ToString() => Name;
}

public sealed class NamedValueDto
{
    [JsonPropertyName("name")] public string Name { get; set; } = "";
    [JsonPropertyName("value")] public byte Value { get; set; }
    public override string ToString() => Name;
}

/// <summary>静态目录：键位几何 / 灯效表 / 键码表 / 矩阵灯效（来自 rs_catalog_json）。</summary>
public sealed class CatalogDto
{
    [JsonPropertyName("keys")] public List<KeyDefDto> Keys { get; set; } = new();
    [JsonPropertyName("cols")] public double Cols { get; set; } = 16;
    [JsonPropertyName("rowPitch")] public double RowPitch { get; set; } = 1.25;
    [JsonPropertyName("lights")] public int Lights { get; set; } = 82;
    [JsonPropertyName("layers")] public int Layers { get; set; } = 6;
    [JsonPropertyName("profiles")] public int Profiles { get; set; } = 4;
    [JsonPropertyName("macros")] public int Macros { get; set; } = 20;
    [JsonPropertyName("reportRates")] public List<uint> ReportRates { get; set; } = new();
    [JsonPropertyName("effects")] public List<EffectDto> Effects { get; set; } = new();
    [JsonPropertyName("effectGroups")] public List<string> EffectGroups { get; set; } = new();
    [JsonPropertyName("codes")] public List<CodeDto> Codes { get; set; } = new();
    [JsonPropertyName("matrixModes")] public List<NamedValueDto> MatrixModes { get; set; } = new();
}
