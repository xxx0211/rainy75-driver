using System;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace Rainy75Driver.Ui;

/// <summary>
/// 主题切换：就地改写 Application 资源里共享的 SolidColorBrush.Color 与背景渐变 Stop，
/// 所有通过 StaticResource 引用这些画刷的页面（含样式 Setter）会立即跟随切换，无需重建页面。
/// </summary>
public static class ThemeManager
{
    public static void Apply(FrameworkElement root, int theme)
    {
        bool dark = theme == 1;
        root.RequestedTheme = dark ? ElementTheme.Dark : ElementTheme.Light;

        // 液态玻璃表面
        Set("CardBrush", dark ? 0xCC232743u : 0xB3FFFFFFu);
        Set("CardStrokeBrush", dark ? 0x33FFFFFFu : 0x66FFFFFFu);
        Set("CardSoftBrush", dark ? 0x22FFFFFFu : 0x66FFFFFFu);
        Set("SidebarBrush", dark ? 0xB31A1E33u : 0x8CFFFFFFu);
        Set("RailBrush", dark ? 0x6615192Au : 0x66FFFFFFu);
        Set("DividerBrush", dark ? 0x1AFFFFFFu : 0x26FFFFFFu);

        // 主色（深色下提亮一档）
        Set("AccentBrush", dark ? 0x8C74E8u : 0x7B61D6u);
        Set("AccentHoverBrush", dark ? 0x9B86F0u : 0x6A52C4u);
        Set("AccentSoftBrush", dark ? 0x4D8C74E8u : 0x337B61D6u);
        Set("AccentSofterBrush", dark ? 0x338C74E8u : 0x1F7B61D6u);

        // 文字三级
        Set("TextPrimaryBrush", dark ? 0xFFF2F4FAu : 0xFF1A2331u);
        Set("TextSecondaryBrush", dark ? 0xFFC6CDE2u : 0xFF3F5374u);
        Set("TextFaintBrush", dark ? 0xFF929DBCu : 0xFF70819Fu);

        // 背景渐变（左上蓝 → 右下紫）
        if (Application.Current.Resources["AppBackgroundBrush"] is LinearGradientBrush lg && lg.GradientStops.Count >= 2)
        {
            lg.GradientStops[0].Color = dark ? Color.FromArgb(255, 0x15, 0x1A, 0x2E) : Color.FromArgb(255, 0xE7, 0xF1, 0xF9);
            lg.GradientStops[1].Color = dark ? Color.FromArgb(255, 0x2B, 0x26, 0x50) : Color.FromArgb(255, 0xD1, 0xC8, 0xF2);
        }
    }

    private static void Set(string key, uint argb)
    {
        if (Application.Current.Resources[key] is SolidColorBrush sb)
        {
            sb.Color = Color.FromArgb((byte)(argb >> 24), (byte)(argb >> 16), (byte)(argb >> 8), (byte)argb);
        }
    }
}
