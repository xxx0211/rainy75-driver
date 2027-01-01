using Microsoft.UI.Xaml;

namespace Rainy75Driver;

/// <summary>
/// 应用程序入口。核心库桥接实例在应用生命周期内单例持有。
/// </summary>
public partial class App : Application
{
    /// <summary>核心库桥接（设备 worker / 事件轮询）。</summary>
    public static Core.DriverBridge Bridge { get; } = new();

    public App()
    {
        InitializeComponent();
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        if (Window.Current is not MainWindow window)
        {
            window = new MainWindow();
            window.Activate();
        }
    }
}
