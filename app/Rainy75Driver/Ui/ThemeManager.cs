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
        SetAcrylic("CardBrush", dark ? C(0xFF, 0x23, 0x27, 0x43) : C(0xFF, 0xFF, 0xFF, 0xFF), dark ? 0.74 : 0.58, dark ? 0xD9232743u : 0x96FFFFFFu);
        SetAcrylic("SidebarBrush", dark ? C(0xFF, 0x1A, 0x1E, 0x33) : C(0xFF, 0xFF, 0xFF, 0xFF), dark ? 0.78 : 0.46, dark ? 0xD91A1E33u : 0x80FFFFFFu);

        // 普通表面
        SetSolid("CardSoftBrush", dark ? 0x22FFFFFFu : 0x59FFFFFFu);
        SetSolid("CardStrokeBrush", dark ? 0x33FFFFFFu : 0x80FFFFFFu);
        SetSolid("DividerBrush", dark ? 0x1AFFFFFFu : 0x26FFFFFFu);
        SetSolid("RailBrush", 0x00000000u);
        SetSolid("ShadowBrush", dark ? 0x33080B18u : 0x14213055u);

        // 主色（深色下提亮一档）
        SetSolid("AccentBrush", dark ? 0xFF8C74E8u : 0xFF6B55DEu);
        SetSolid("AccentHoverBrush", dark ? 0xFF9C88F0u : 0xFF5B46CBu);
        SetSolid("AccentSoftBrush", dark ? 0x4D8C74E8u : 0x296B55DEu);
        SetSolid("AccentSofterBrush", dark ? 0x338C74E8u : 0x1F6B55DEu);

        // 文字三级
        SetSolid("TextPrimaryBrush", dark ? 0xFFF2F4FAu : 0xFF18213Au);
        SetSolid("TextSecondaryBrush", dark ? 0xFFC6CDE2u : 0xFF4D5B76u);
        SetSolid("TextFaintBrush", dark ? 0xFF929DBCu : 0xFF7E8AA2u);

        // 开关与分选胶囊
        SetSolid("SwitchOffBrush", dark ? 0x4D5A6485u : 0xE3E6F0u);
        SetSolid("PillOnBrush", dark ? 0x33FFFFFFu : 0xFFFFFFFFu);
        SetSolid("OkBrush", dark ? 0xFF34D399u : 0xFF22C55Eu);

        // 卡片描边高光（上亮下隐）
        SetGradient("GlassStrokeBrush",
            dark ? new[] { 0x40FFFFFFu, 0x1FFFFFFFu, 0x0AFFFFFFu } : new[] { 0xF2FFFFFFu, 0x8CFFFFFFu, 0x40FFFFFFu });

        // 导航选中胶囊
        SetGradient("NavSelBrush",
            dark ? new[] { 0x598C74E8u, 0x338C74E8u } : new[] { 0xF0FFFFFFu, 0xB8DCD2FAu });

        // 背景渐变（左上晴空蓝 → 淡紫 → 右下近白薰衣草）
        SetGradient("AppBackgroundBrush",
            dark ? new[] { 0xFF101428u, 0xFF1B1F42u, 0xFF262350u, 0xFF342C60u, 0xFF40356Eu }
                 : new[] { 0xFFC2D9F7u, 0xFFCFD0F5u, 0xFFD6C4F0u, 0xFFE6DCF4u, 0xFFF1EEF8u });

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
