using System;
using System.Collections.Generic;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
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
/// 键盘画布：按 Rust 下发的 75% 几何在固定坐标空间（1u = 100）绘制彩虹果冻玻璃键帽，
/// 每个键由「彩色侧壁 + 顶部高光果冻帽面 + 镜面反光」多层叠出 3D 质感，外层用 Viewbox 等比缩放。
/// </summary>
public static class KeyboardView
{
    public const double Unit = 100.0;
    private const double CapDepth = 8.0;  // 键帽侧面厚度（露出在帽面下方）
    private const double ShadowDrop = 8.0; // 键帽底部投影下移量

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
            double w = def.W * Unit - 8;
            double h = def.H * Unit - 8;
            double radius = def.W >= 1.5 ? 20 : 17;
            double capH = h - CapDepth;
            Color baseColor = KeycapBaseColor(def, dim);

            var holder = new Grid { Width = w, Height = h };

            // ① 键帽落影：往下偏移的深色圆角块（叠两层模拟柔和阴影）
            holder.Children.Add(new Border
            {
                Width = w,
                Height = capH,
                CornerRadius = new CornerRadius(radius),
                VerticalAlignment = VerticalAlignment.Top,
                HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(1, ShadowDrop + 3, 0, 0),
                Background = new SolidColorBrush(Color.FromArgb(dim ? (byte)0x14 : (byte)0x24, 0x2B, 0x35, 0x55)),
                IsHitTestVisible = false,
            });
            holder.Children.Add(new Border
            {
                Width = w,
                Height = capH,
                CornerRadius = new CornerRadius(radius),
                VerticalAlignment = VerticalAlignment.Top,
                HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(0.5, ShadowDrop, 0, 0),
                Background = new SolidColorBrush(Color.FromArgb(dim ? (byte)0x22 : (byte)0x3A, 0x2B, 0x35, 0x55)),
                IsHitTestVisible = false,
            });

            // ② 彩色侧壁（更深的一层，从帽面下方露出，形成键帽厚度）
            holder.Children.Add(new Border
            {
                Width = w,
                Height = capH,
                CornerRadius = new CornerRadius(radius),
                VerticalAlignment = VerticalAlignment.Bottom,
                Background = SideWallBrush(baseColor),
                BorderBrush = new SolidColorBrush(Color.FromArgb(0x40, 0x2B, 0x35, 0x55)),
                BorderThickness = new Thickness(1),
                IsHitTestVisible = false,
            });

            // ③ 键帽帽面：顶部镜面高光 → 亮化果冻色 → 基色 → 底部压暗
            var cap = new Border
            {
                Width = w,
                Height = capH,
                CornerRadius = new CornerRadius(radius),
                VerticalAlignment = VerticalAlignment.Top,
                BorderThickness = new Thickness(1.5),
                BorderBrush = KeycapStroke(),
                Background = KeycapBrush(baseColor, dim),
            };
            holder.Children.Add(cap);

            // ④ 帽面上沿果冻高光带
            holder.Children.Add(new Border
            {
                Width = Math.Max(0, w - 16),
                Height = Math.Max(10, capH * 0.36),
                CornerRadius = new CornerRadius(radius - 4),
                VerticalAlignment = VerticalAlignment.Top,
                HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(0, 5, 0, 0),
                IsHitTestVisible = false,
                Background = GlossBrush(dim),
            });

            // ⑤ 左上角镜面亮点
            holder.Children.Add(new Ellipse
            {
                Width = Math.Max(9, w * 0.15),
                Height = Math.Max(4, capH * 0.06),
                Fill = new SolidColorBrush(Color.FromArgb(dim ? (byte)0x50 : (byte)0xCC, 0xFF, 0xFF, 0xFF)),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Top,
                Margin = new Thickness(radius * 0.95, capH * 0.15, 0, 0),
                IsHitTestVisible = false,
            });

            // ⑥ 键名：居中在帽面上（略偏上让出底部厚度）
            var label = new TextBlock
            {
                Text = def.Name,
                FontSize = def.W >= 1.5 ? 15 : 17,
                FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
                Foreground = new SolidColorBrush(Color.FromArgb(0xE6, 0x2B, 0x35, 0x4D)),
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(0, 0, 0, CapDepth),
                IsHitTestVisible = false,
            };
            holder.Children.Add(label);

            var vis = new KeyVisual { Def = def, Box = cap, Label = label };
            if (onTap != null)
            {
                holder.Tapped += (_, _) => onTap(vis);
            }
            Canvas.SetLeft(holder, def.X * Unit + 4);
            Canvas.SetTop(holder, def.Y * Unit + 4);
            canvas.Children.Add(holder);
            list.Add(vis);
        }
        return list;
    }

    /// <summary>每个键的彩虹基色：随 x 向右推进、随行轻微偏移，形成效果图的粉→橙→黄→绿→青→蓝→紫→粉过渡。</summary>
    private static Color KeycapBaseColor(KeyDefDto def, bool dim)
    {
        double t = def.X + def.Y * 0.55;
        int ci = Math.Clamp((int)Math.Round(t), 0, 15);
        Color c = UiUtil.KeycapColor(ci);
        if (dim) c = Color.FromArgb(0x99, c.R, c.G, c.B);
        return c;
    }

    /// <summary>帽面：果冻玻璃感斜向渐变（顶部镜面高光 → 亮化基色 → 基色 → 底部压暗）。</summary>
    private static Brush KeycapBrush(Color baseColor, bool dim)
    {
        var brush = new LinearGradientBrush
        {
            StartPoint = new Point(0.15, 0.0),
            EndPoint = new Point(0.85, 1.0),
        };
        brush.GradientStops.Add(new GradientStop { Color = Color.FromArgb(0xF2, 0xFF, 0xFF, 0xFF), Offset = 0.0 });
        brush.GradientStops.Add(new GradientStop { Color = UiUtil.Lighten(baseColor, 0.62), Offset = 0.16 });
        brush.GradientStops.Add(new GradientStop { Color = UiUtil.Lighten(baseColor, 0.18), Offset = 0.46 });
        brush.GradientStops.Add(new GradientStop { Color = baseColor, Offset = 0.78 });
        brush.GradientStops.Add(new GradientStop { Color = UiUtil.Darken(baseColor, 0.12), Offset = 1.0 });
        return brush;
    }

    /// <summary>侧壁：高饱和深色，带由上到下加深的立体过渡。</summary>
    private static Brush SideWallBrush(Color baseColor)
    {
        Color top = UiUtil.Darken(baseColor, 0.16);
        Color bottom = UiUtil.Darken(baseColor, 0.42);
        var brush = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
        brush.GradientStops.Add(new GradientStop { Color = top, Offset = 0.0 });
        brush.GradientStops.Add(new GradientStop { Color = bottom, Offset = 1.0 });
        return brush;
    }

    /// <summary>帽面上沿的果冻高光带：上实下透的白色渐变。</summary>
    private static Brush GlossBrush(bool dim)
    {
        var brush = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
        brush.GradientStops.Add(new GradientStop { Color = Color.FromArgb(dim ? (byte)0x30 : (byte)0x72, 0xFF, 0xFF, 0xFF), Offset = 0.0 });
        brush.GradientStops.Add(new GradientStop { Color = Color.FromArgb(dim ? (byte)0x10 : (byte)0x26, 0xFF, 0xFF, 0xFF), Offset = 0.55 });
        brush.GradientStops.Add(new GradientStop { Color = Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF), Offset = 1.0 });
        return brush;
    }

    /// <summary>帽面描边：上白高光 → 下淡隐。</summary>
    private static Brush KeycapStroke()
    {
        var b = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
        b.GradientStops.Add(new GradientStop { Color = Color.FromArgb(0xE0, 0xFF, 0xFF, 0xFF), Offset = 0.0 });
        b.GradientStops.Add(new GradientStop { Color = Color.FromArgb(0x66, 0xFF, 0xFF, 0xFF), Offset = 0.55 });
        b.GradientStops.Add(new GradientStop { Color = Color.FromArgb(0x33, 0xFF, 0xFF, 0xFF), Offset = 1.0 });
        return b;
    }

    public static void SetSelected(KeyVisual? vis, bool selected)
    {
        if (vis == null) return;
        vis.Box.BorderBrush = selected ? UiUtil.Brush("AccentBrush") : KeycapStroke();
        vis.Box.BorderThickness = new Thickness(selected ? 4.5 : 1.5);
    }

    /// <summary>按灯位号（light index）着色的键帽画刷，用于背光/灯效页。</summary>
    public static Brush RgbBrush(byte r, byte g, byte b)
    {
        var c = Color.FromArgb(255, r, g, b);
        var brush = new LinearGradientBrush { StartPoint = new Point(0.15, 0), EndPoint = new Point(0.85, 1) };
        brush.GradientStops.Add(new GradientStop { Color = Color.FromArgb(0xF2, 0xFF, 0xFF, 0xFF), Offset = 0 });
        brush.GradientStops.Add(new GradientStop { Color = UiUtil.Lighten(c, 0.45), Offset = 0.2 });
        brush.GradientStops.Add(new GradientStop { Color = c, Offset = 0.6 });
        brush.GradientStops.Add(new GradientStop { Color = UiUtil.Darken(c, 0.22), Offset = 1 });
        return brush;
    }
}
