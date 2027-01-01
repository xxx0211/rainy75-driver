using Microsoft.UI.Xaml;

namespace Rainy75Driver;

/// <summary>
/// 应用程序入口。核心库桥接实例在应用生命周期内单例持有。
/// </summary>
public partial class App : Application
{
    /// <summary>核心库桥接（设备 worker / 事件轮询）。</summary>
    public static Core.DriverBridge Bridge { get; } = new();

    /// <summary>主窗口引用，避免被 GC 回收。</summary>
    private Window? _window;

    public App()
    {
        InitializeComponent();
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        Core.AppSettings.Load();
        Core.AppState.Current.Init(Bridge);
        Bridge.Start();
        _window = new MainWindow();
        // “启动时最小化到托盘”：不激活窗口，仅保留托盘图标
        if (!Core.AppSettings.Current.StartMinimized)
        {
            _window.Activate();
        }
    }
}
