using Microsoft.UI.Xaml.Controls;

namespace Rainy75Driver.Ui;

/// <summary>
/// 液态玻璃面板：模板由 Themes/Brushes.xaml 中的隐式样式提供——
/// 多层柔和投影 + 半透明磨砂面 + 顶部高光渐变描边，内容作为普通 Content 放入。
/// </summary>
public sealed class GlassPanel : ContentControl
{
    public GlassPanel()
    {
        DefaultStyleKey = typeof(GlassPanel);
    }
}
