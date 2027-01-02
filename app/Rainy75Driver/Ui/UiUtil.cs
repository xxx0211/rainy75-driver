using System;
using System.Collections.Generic;
using System.Diagnostics;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace Rainy75Driver.Ui;

/// <summary>界面工具：资源查找、画刷读取、颜色运算、分段按钮状态。</summary>
public static class UiUtil
{
    private static readonly Dictionary<string, SolidColorBrush> Cache = new();
    private static readonly Dictionary<string, Brush> AnyCache = new();
    private static readonly Dictionary<string, uint> FallbackColors = new()
    {
        ["AccentBrush"] = 0xFF7B61D6u,
        ["OnAccentBrush"] = 0xFFFFFFFFu,
        ["TextPrimaryBrush"] = 0xFF1A2331u,
        ["TextSecondaryBrush"] = 0xFF3F5374u,
        ["TextFaintBrush"] = 0xFF70819Fu,
        ["TransparentBrush"] = 0x00000000u,
        ["PillOnBrush"] = 0xF2FFFFFFu,
        ["OkBrush"] = 0xFF22C55Eu,
        ["WarnBrush"] = 0xFFEAB308u,
        ["ErrBrush"] = 0xFFEF4444u,
        ["WhiteBrush"] = 0xFFFFFFFFu,
        ["CardStrokeBrush"] = 0x66FFFFFFu,
    };

    /// <summary>
    /// 在应用资源及其各级 MergedDictionaries 中递归查找键（WinUI 的 ResourceDictionary 索引器不会自动深入合并字典）。
    /// </summary>
    public static object? Find(string key)
    {
        try
        {
            var v = FindIn(Application.Current?.Resources, key);
            if (v != null) return v;
        }
        catch (Exception ex) { Debug.WriteLine($"[find] {key}: {ex.Message}"); }
        return null;
    }

    private static object? FindIn(ResourceDictionary? dict, string key)
    {
        if (dict == null) return null;
        try
        {
            if (dict.TryGetValue(key, out var v) && v != null) return v;
        }
        catch { }
        try
        {
            foreach (var merged in dict.MergedDictionaries)
            {
                var v = FindIn(merged, key);
                if (v != null) return v;
            }
        }
        catch { }
        return null;
    }

    public static SolidColorBrush Brush(string key)
    {
        if (Cache.TryGetValue(key, out var cached)) return cached;
        try
        {
            if (Find(key) is SolidColorBrush b)
            {
                Cache[key] = b;
                return b;
            }
            // 键存在但类型不是纯色（如主题资源包装），退回兜底色
            var fb = FallbackColors.TryGetValue(key, out uint c) ? FromArgb(c) : Colors.Transparent;
            var fallback = new SolidColorBrush(fb);
            Cache[key] = fallback;
            return fallback;
        }
        catch (Exception ex)
        {
            Debug.WriteLine($"[brush] {key}: {ex.Message}");
            return new SolidColorBrush(Colors.Transparent);
        }
    }

    /// <summary>取任意类型共享画刷（含 LinearGradientBrush 等），用于需整刷赋值的场景。</summary>
    public static Brush Paint(string key)
    {
        if (AnyCache.TryGetValue(key, out var cached)) return cached;
        try
        {
            if (Find(key) is Brush b)
            {
                if (b is SolidColorBrush sbc) { Cache[key] = sbc; }
                AnyCache[key] = b;
                return b;
            }
        }
        catch (Exception ex) { Debug.WriteLine($"[paint] {key}: {ex.Message}"); }
        return Brush(key);
    }

    public static Color ColorRes(string key)
    {
        try
        {
            if (Find(key) is Color c) return c;
        }
        catch { }
        return Color.FromArgb(255, 128, 128, 128);
    }

    public static Color Rgb(byte r, byte g, byte b, byte a = 255) => Color.FromArgb(a, r, g, b);

    public static Color FromArgb(uint argb) =>
        Color.FromArgb((byte)(argb >> 24), (byte)(argb >> 16), (byte)(argb >> 8), (byte)argb);

    public static SolidColorBrush Solid(byte r, byte g, byte b, byte a = 255) => new(Rgb(r, g, b, a));

    /// <summary>分段按钮选中/未选中样式（柔紫主色）。</summary>
    public static void SetSegment(Button b, bool on)
    {
        b.Background = on ? Brush("AccentBrush") : Brush("TransparentBrush");
        b.Foreground = on ? Brush("OnAccentBrush") : Brush("TextSecondaryBrush");
        b.FontWeight = on ? Microsoft.UI.Text.FontWeights.SemiBold : Microsoft.UI.Text.FontWeights.Normal;
    }

    /// <summary>玻璃分段槽按钮：选中为白底紫字小胶囊，未选中为透明灰字。</summary>
    public static void SetPill(Button b, bool on)
    {
        b.Background = on ? Brush("PillOnBrush") : Brush("TransparentBrush");
        b.Foreground = on ? Brush("AccentBrush") : Brush("TextSecondaryBrush");
        b.FontWeight = on ? Microsoft.UI.Text.FontWeights.SemiBold : Microsoft.UI.Text.FontWeights.Normal;
    }

    public static Color Lighten(Color c, double amount)
    {
        byte Mix(byte v) => (byte)Math.Clamp(v + (255 - v) * amount, 0, 255);
        return Color.FromArgb(c.A, Mix(c.R), Mix(c.G), Mix(c.B));
    }

    public static Color Darken(Color c, double amount)
    {
        byte Mix(byte v) => (byte)Math.Clamp(v * (1 - amount), 0, 255);
        return Color.FromArgb(c.A, Mix(c.R), Mix(c.G), Mix(c.B));
    }

    public static Color KeycapColor(int index)
    {
        int i = Math.Clamp(index, 0, 15);
        return ColorRes($"Keycap{i}");
    }
}
