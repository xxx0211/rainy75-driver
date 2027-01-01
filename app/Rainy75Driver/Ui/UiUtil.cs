using System;
using System.Diagnostics;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace Rainy75Driver.Ui;

/// <summary>界面工具：资源画刷读取、颜色运算、分段按钮状态。</summary>
public static class UiUtil
{
    public static SolidColorBrush Brush(string key)
    {
        try
        {
            if (Application.Current.Resources[key] is SolidColorBrush b) return b;
        }
        catch (Exception ex) { Debug.WriteLine($"[brush] {key}: {ex.Message}"); }
        return new SolidColorBrush(Color.FromArgb(0, 0, 0, 0));
    }

    public static Color ColorRes(string key)
    {
        try
        {
            if (Application.Current.Resources[key] is Color c) return c;
        }
        catch { }
        return Color.FromArgb(255, 128, 128, 128);
    }

    public static Color Rgb(byte r, byte g, byte b, byte a = 255) => Color.FromArgb(a, r, g, b);

    public static SolidColorBrush Solid(byte r, byte g, byte b, byte a = 255) => new(Rgb(r, g, b, a));

    /// <summary>分段按钮选中/未选中样式（柔紫主色）。</summary>
    public static void SetSegment(Button b, bool on)
    {
        b.Background = on ? Brush("AccentBrush") : Brush("TransparentBrush");
        b.Foreground = on ? Brush("OnAccentBrush") : Brush("TextSecondaryBrush");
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
