using System;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.UI.Xaml;

namespace Rainy75Driver;

/// <summary>
/// 应用程序入口：单实例互斥 + 核心库桥接 + 主窗口生命周期。
/// </summary>
public partial class App : Application
{
    /// <summary>核心库桥接（设备 worker / 事件轮询）。</summary>
    public static Core.DriverBridge Bridge { get; } = new();

    /// <summary>主窗口引用，避免被 GC 回收。</summary>
    private Window? _window;

    /// <summary>单实例互斥体（进程结束自动释放）。</summary>
    private Mutex? _instanceMutex;

    public App()
    {
        Core.DiagLog.Write("App", "ctor begin");
        try
        {
            InitializeComponent();
            Core.DiagLog.Write("App", "InitializeComponent ok");
        }
        catch (Exception ex)
        {
            Core.DiagLog.Write("App.InitializeComponent", ex.ToString());
            throw;
        }
        UnhandledException += (_, e) =>
        {
            Core.DiagLog.Write("UnhandledException", $"{e.Message}\r\n{e.Exception}");
        };
        AppDomain.CurrentDomain.UnhandledException += (_, e) =>
        {
            Core.DiagLog.Write("AppDomainUnhandled", e.ExceptionObject?.ToString() ?? "?");
        };
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        try
        {
            Core.DiagLog.Write("Launch", "enter OnLaunched");

            // 单实例：重复启动时唤起已运行的窗口后退出，避免出现两个托盘图标
            _instanceMutex = new Mutex(true, "Rainy75Driver.SingleInstance", out bool created);
            if (!created)
            {
                Core.DiagLog.Write("Launch", "second instance -> activate existing");
                ActivateExisting();
                Exit();
                return;
            }

            Core.AppSettings.Load();
            Core.DiagLog.Write("Launch", "settings loaded");
            Core.AppState.Current.Init(Bridge);
            Core.DiagLog.Write("Launch", "state inited");
            Bridge.Start();
            Core.DiagLog.Write("Launch", "bridge started");

            _window = new MainWindow();
            Core.DiagLog.Write("Launch", "window created");

            // “启动时最小化到托盘”：不激活窗口，仅保留托盘图标
            if (!Core.AppSettings.Current.StartMinimized)
            {
                _window.Activate();
            }
            Core.DiagLog.Write("Launch", "launch complete");
        }
        catch (Exception ex)
        {
            Core.DiagLog.Write("LaunchFailed", ex.ToString());
            ShowFatal(ex);
            throw;
        }
    }

    /// <summary>启动失败时弹窗告知并指向日志文件，避免“双击无反应”。</summary>
    private static void ShowFatal(Exception ex)
    {
        try
        {
            string msg = $"Rainy75 驱动启动失败：\n{ex.GetType().Name}: {ex.Message}\n\n详细日志：{Core.DiagLog.LogPath}";
            MessageBoxW(IntPtr.Zero, msg, "Rainy75 V2", 0x10);
        }
        catch { }
    }

    /// <summary>唤醒已运行实例的主窗口（含隐藏到托盘的情况）。</summary>
    private static void ActivateExisting()
    {
        try
        {
            IntPtr h = FindWindowW(null, "Rainy75 V2");
            if (h != IntPtr.Zero)
            {
                ShowWindow(h, 9); // SW_RESTORE
                ShowWindow(h, 5); // SW_SHOW
                SetForegroundWindow(h);
            }
        }
        catch { }
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr FindWindowW(string? lpClassName, string lpWindowName);

    [DllImport("user32.dll")]
    private static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int MessageBoxW(IntPtr hWnd, string text, string caption, uint type);
}
