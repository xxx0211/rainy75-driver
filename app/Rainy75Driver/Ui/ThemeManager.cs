using System;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace Rainy75Driver.Ui;

/// <summary>
/// 主题切换：就地改写 Application 资源里共享画刷的属性（SolidColorBrush.Color /
/// AcrylicBrush.TintColor / LinearGradientBrush 各 GradientStop），
/// 所有通过 StaticResource 引用这些画刷的页面与样式 Setter 会立即跟随切换。
/// </summary>
public static class ThemeManager
{
    public static void Apply(FrameworkElement root, int theme)
    {
        bool dark = theme == 1;
        root.RequestedTheme = dark ? ElementTheme.Dark : ElementTheme.Light;

        // 亚克力玻璃表面（卡片 / 侧栏 / 图标轨）
        SetAcrylic("CardBrush", dark ? C(0xFF, 0x23, 0x27, 0x43) : C(0xFF, 0xFF, 0xFF, 0xFF), dark ? 0.72 : 0.62, dark ? 0xD9232743u : 0xC8FFFFFFu);
        SetAcrylic("SidebarBrush", dark ? C(0xFF, 0x1A, 0x1E, 0x33) : C(0xFF, 0xFF, 0xFF, 0xFF), dark ? 0.78 : 0.45, dark ? 0xD91A1E33u : 0xB8FFFFFFu);
        SetAcrylic("RailBrush", dark ? C(0xFF, 0x15, 0x19, 0x2A) : C(0xFF, 0xFF, 0xFF, 0xFF), dark ? 0.72 : 0.30, dark ? 0xCC15192Au : 0x99FFFFFFu);

        // 普通表面
        SetSolid("CardSoftBrush", dark ? 0x22FFFFFFu : 0x66FFFFFFu);
        SetSolid("CardStrokeBrush", dark ? 0x33FFFFFFu : 0x66FFFFFFu);
        SetSolid("DividerBrush", dark ? 0x1AFFFFFFu : 0x26FFFFFFu);

        // 主色（深色下提亮一档）
        SetSolid("AccentBrush", dark ? 0xFF8C74E8u : 0xFF7B61D6u);
        SetSolid("AccentHoverBrush", dark ? 0xFF9B86F0u : 0xFF6A52C4u);
        SetSolid("AccentSoftBrush", dark ? 0x4D8C74E8u : 0x337B61D6u);
        SetSolid("AccentSofterBrush", dark ? 0x338C74E8u : 0x1F7B61D6u);

        // 文字三级
        SetSolid("TextPrimaryBrush", dark ? 0xFFF2F4FAu : 0xFF1A2331u);
        SetSolid("TextSecondaryBrush", dark ? 0xFFC6CDE2u : 0xFF3F5374u);
        SetSolid("TextFaintBrush", dark ? 0xFF929DBCu : 0xFF70819Fu);

        // 开关与分选胶囊
        SetSolid("SwitchOffBrush", dark ? 0x4D5A6485u : 0x4D8E9BB5u);
        SetSolid("PillOnBrush", dark ? 0x598C74E8u : 0xF2FFFFFFu);

        // 卡片描边高光（上亮下隐）
        SetGradient("GlassStrokeBrush",
            dark ? new[] { 0x40FFFFFFu, 0x1FFFFFFFu, 0x0AFFFFFFu } : new[] { 0xB3FFFFFFu, 0x33FFFFFFu, 0x1AFFFFFFu });

        // 导航选中胶囊
        SetGradient("NavSelBrush",
            dark ? new[] { 0x598C74E8u, 0x338C74E8u } : new[] { 0xE6FFFFFFu, 0xA6DCD2FAu });

        // 背景渐变（左上淡蓝 → 右下淡紫）
        SetGradient("AppBackgroundBrush",
            dark ? new[] { 0xFF151A2Eu, 0xFF2B2650u } : new[] { 0xFFE7F1F9u, 0xFFD1C8F2u });

        // 同步背景画刷到根网格（防止缓存引用过期）
        try
        {
            if (root is Grid g && UiUtil.Find("AppBackgroundBrush") is Brush bg) g.Background = bg;
        }
        catch { }
    }

    private static Color C(byte a, byte r, byte g, byte b) => Color.FromArgb(a, r, g, b);

    private static Color FromArgb(uint argb) =>
        Color.FromArgb((byte)(argb >> 24), (byte)(argb >> 16), (byte)(argb >> 8), (byte)argb);

    private static void SetSolid(string key, uint argb)
    {
        try
        {
            if (UiUtil.Find(key) is SolidColorBrush sb) sb.Color = FromArgb(argb);
            else if (UiUtil.Find(key) is AcrylicBrush ab) { ab.TintColor = FromArgb(argb); ab.FallbackColor = FromArgb(argb); }
        }
        catch (Exception ex) { System.Diagnostics.Debug.WriteLine($"[theme] {key}: {ex.Message}"); }
    }

    private static void SetAcrylic(string key, Color tint, double tintOpacity, uint fallback)
    {
        try
        {
            if (UiUtil.Find(key) is AcrylicBrush ab)
            {
                ab.TintColor = tint;
                ab.TintOpacity = tintOpacity;
                ab.FallbackColor = FromArgb(fallback);
            }
            else if (UiUtil.Find(key) is SolidColorBrush sb)
            {
                sb.Color = FromArgb(fallback);
            }
        }
        catch (Exception ex) { System.Diagnostics.Debug.WriteLine($"[theme] {key}: {ex.Message}"); }
    }

    private static void SetGradient(string key, uint[] argbs)
    {
        try
        {
            if (UiUtil.Find(key) is LinearGradientBrush lg)
            {
                for (int i = 0; i < argbs.Length && i < lg.GradientStops.Count; i++)
                {
                    lg.GradientStops[i].Color = FromArgb(argbs[i]);
                }
            }
        }
        catch (Exception ex) { System.Diagnostics.Debug.WriteLine($"[theme] {key}: {ex.Message}"); }
    }
}
