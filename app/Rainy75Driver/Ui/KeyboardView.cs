using System;
using System.Collections.Generic;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Rainy75Driver.Core;
using Rainy75Driver.Core.Models;
using Windows.Foundation;
using Windows.UI;

namespace Rainy75Driver.Ui;

/// <summary>键帽视觉对象。</summary>
public sealed class KeyVisual
{
    public KeyDefDto Def { get; init; } = new();
    public Border Box { get; init; } = null!;
    public TextBlock Label { get; init; } = null!;
}

/// <summary>
/// 键盘画布：按 Rust 下发的 75% 几何在固定坐标空间（1u = 100）绘制彩虹玻璃键帽，
/// 外层用 Viewbox 等比缩放。
/// </summary>
public static class KeyboardView
{
    public const double Unit = 100.0;

    public static double CanvasWidth(int cols) => cols * Unit;
    public static double CanvasHeight(double rowPitch) => 5 * rowPitch * Unit + Unit;

    public static List<KeyVisual> Build(Canvas canvas, Action<KeyVisual>? onTap, bool dim = false)
    {
        canvas.Children.Clear();
        var list = new List<KeyVisual>();
        var cat = AppState.Current.Catalog;
        if (cat.Keys.Count == 0)
        {
            canvas.Width = CanvasWidth(16);
            canvas.Height = CanvasHeight(1.25);
            return list;
        }
        canvas.Width = CanvasWidth((int)Math.Round(cat.Cols));
        canvas.Height = CanvasHeight(cat.RowPitch);

        foreach (var def in cat.Keys)
        {
            var box = new Border
            {
                Width = def.W * Unit - 8,
                Height = def.H * Unit - 8,
                CornerRadius = new CornerRadius(def.W >= 1.5 ? 18 : 15),
                BorderThickness = new Thickness(1.5),
                BorderBrush = KeycapStroke(),
                Background = KeycapBrush(def, dim),
            };
            var label = new TextBlock
            {
                Text = def.Name,
                FontSize = def.W >= 1.5 ? 19 : 22,
                FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
                Foreground = UiUtil.Solid(0x1A, 0x23, 0x31),
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
            };
            box.Child = label;

            var vis = new KeyVisual { Def = def, Box = box, Label = label };
            if (onTap != null)
            {
                box.Tapped += (_, _) => onTap(vis);
            }
            Canvas.SetLeft(box, def.X * Unit + 4);
            Canvas.SetTop(box, def.Y * Unit + 4);
            canvas.Children.Add(box);
            list.Add(vis);
        }
        return list;
    }

    /// <summary>每个键的彩虹配色：随 x 向右推进、随行轻微偏移，形成效果图的粉→橙→黄→绿→青→蓝→紫→粉过渡。</summary>
    private static Brush KeycapBrush(KeyDefDto def, bool dim)
    {
        double t = def.X + def.Y * 0.55;
        int ci = Math.Clamp((int)Math.Round(t), 0, 15);
        Color baseColor = UiUtil.KeycapColor(ci);
        if (dim) baseColor = Color.FromArgb(0x99, baseColor.R, baseColor.G, baseColor.B);

        // 果冻玻璃感：顶部镜面高光 → 亮化基色 → 基色 → 底部压暗
        var brush = new LinearGradientBrush
        {
            StartPoint = new Point(0.2, 0.0),
            EndPoint = new Point(0.8, 1.0),
        };
        brush.GradientStops.Add(new GradientStop { Color = Color.FromArgb(0xE6, 0xFF, 0xFF, 0xFF), Offset = 0.0 });
        brush.GradientStops.Add(new GradientStop { Color = UiUtil.Lighten(baseColor, 0.72), Offset = 0.2 });
        brush.GradientStops.Add(new GradientStop { Color = baseColor, Offset = 0.52 });
        brush.GradientStops.Add(new GradientStop { Color = UiUtil.Darken(baseColor, 0.08), Offset = 1.0 });
        return brush;
    }

    /// <summary>键帽描边：上白高光 → 下淡隐。</summary>
    private static Brush KeycapStroke()
    {
        var b = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
        b.GradientStops.Add(new GradientStop { Color = Color.FromArgb(0xCC, 0xFF, 0xFF, 0xFF), Offset = 0.0 });
        b.GradientStops.Add(new GradientStop { Color = Color.FromArgb(0x40, 0xFF, 0xFF, 0xFF), Offset = 1.0 });
        return b;
    }

    public static void SetSelected(KeyVisual? vis, bool selected)
    {
        if (vis == null) return;
        vis.Box.BorderBrush = selected ? UiUtil.Brush("AccentBrush") : UiUtil.Brush("CardStrokeBrush");
        vis.Box.BorderThickness = new Thickness(selected ? 4.5 : 1.5);
    }

    /// <summary>按灯位号（light index）着色的键帽画刷，用于背光/灯效页。</summary>
    public static Brush RgbBrush(byte r, byte g, byte b)
    {
        var c = Color.FromArgb(255, r, g, b);
        var brush = new LinearGradientBrush { StartPoint = new Point(0.15, 0), EndPoint = new Point(0.85, 1) };
        brush.GradientStops.Add(new GradientStop { Color = UiUtil.Lighten(c, 0.45), Offset = 0 });
        brush.GradientStops.Add(new GradientStop { Color = c, Offset = 0.55 });
        brush.GradientStops.Add(new GradientStop { Color = UiUtil.Darken(c, 0.2), Offset = 1 });
        return brush;
    }
}
