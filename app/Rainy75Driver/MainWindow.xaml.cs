using System.Text.Json;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Windowing;
using Windows.Graphics;

namespace Rainy75Driver;

/// <summary>
/// 主窗口：持有核心库桥接，承载侧栏导航与各功能页面。
/// </summary>
public sealed partial class MainWindow : Window
{
    private readonly Core.DriverBridge _bridge = App.Bridge;

    public MainWindow()
    {
        InitializeComponent();
        Title = "Rainy75 V2";

        _bridge.EventReceived += OnCoreEvent;
        _bridge.Start();

        InitializeWindowSize();
    }

    private void InitializeWindowSize()
    {
        var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
        var windowId = Win32Interop.GetWindowIdFromWindow(hwnd);
        var appWindow = AppWindow.GetFromWindowId(windowId);
        appWindow.Resize(new SizeInt32(1400, 980));
    }

    /// <summary>核心库事件派发（状态 / 快照 / 电量 / 提示 / 进度等）。</summary>
    private void OnCoreEvent(JsonElement ev)
    {
        // 任务 4：按事件 "t" 分发到对应 ViewModel / 页面
        if (ev.TryGetProperty("t", out var t))
        {
            string? type = t.GetString();
            System.Diagnostics.Debug.WriteLine($"[core] {type}");
        }
    }

    private void NavView_SelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (args.SelectedItem is NavigationViewItem item && item.Tag is string tag)
        {
            string[] titles =
            {
                "快速设置", "重新映射按键", "灯效", "宏",
                "高级键", "工坊", "键盘设置", "软件设置"
            };
            if (int.TryParse(tag, out int idx) && idx >= 0 && idx < titles.Length)
            {
                PageTitle.Text = titles[idx];
                // 任务 4：ContentFrame 导航到对应页面
            }
        }
    }
}
