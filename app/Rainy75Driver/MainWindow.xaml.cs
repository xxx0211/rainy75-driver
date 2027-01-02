using System;
using System.Collections.Generic;
using Microsoft.UI;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Rainy75Driver.Core;
using Rainy75Driver.Ui;
using Windows.Graphics;

namespace Rainy75Driver;

/// <summary>
/// 主窗口：图标轨（与导航逐行对齐）+ 侧栏 + 顶栏 + 页面 Frame，全玻璃拟态布局。
/// </summary>
public sealed partial class MainWindow : Window
{
    /// <summary>当前主窗口（供子页面获取 HWND，如文件选择器）。</summary>
    public static MainWindow? Instance { get; private set; }

    private static readonly string[] Titles =
    {
        "快速设置", "重新映射按键", "灯效", "宏", "高级键", "工坊", "键盘设置", "软件设置",
    };

    private static readonly Type[] PageTypes =
    {
        typeof(Views.QuickSettingsPage), typeof(Views.RemapPage), typeof(Views.LightingPage),
        typeof(Views.MacroPage), typeof(Views.AdvancedPage), typeof(Views.WorkshopPage),
        typeof(Views.KeyboardSettingsPage), typeof(Views.SoftwareSettingsPage),
    };

    private const int DefaultWidth = 1400;
    private const int DefaultHeight = 980;

    private Button[] _railNav = Array.Empty<Button>();
    private Button[] _textNav = Array.Empty<Button>();
    private AppWindow? _appWindow;
    private WindowId _windowId;
    private TrayIcon? _tray;
    private bool _exiting;
    private bool _syncProfile;
    private int _page = -1;

    public MainWindow()
    {
        DiagLog.Write("MainWindow", "begin");
        InitializeComponent();
        DiagLog.Write("MainWindow", "InitializeComponent ok");
        Instance = this;
        Title = "Rainy75 V2";
        _railNav = new[] { Rail0, Rail1, Rail2, Rail3, Rail4, Rail5, Rail6, Rail7 };
        _textNav = new[] { Nav0, Nav1, Nav2, Nav3, Nav4, Nav5, Nav6, Nav7 };

        InitializeWindow();
        DiagLog.Write("MainWindow", "InitializeWindow ok");
        AppState.Current.Changed += UpdateChrome;
        AppState.Current.Toast += (text, isErr) => ShowToast(text, isErr);

        ApplyTheme();
        DiagLog.Write("MainWindow", "ApplyTheme ok");
        UpdateChrome();
        DiagLog.Write("MainWindow", "UpdateChrome ok");
        try
        {
            Navigate(AppSettings.Current.LastPage);
            DiagLog.Write("MainWindow", "Navigate ok");
        }
        catch (Exception ex)
        {
            DiagLog.Write("MainWindow.Navigate", ex.ToString());
        }
    }

    private void InitializeWindow()
    {
        try
        {
            var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
            _windowId = Win32Interop.GetWindowIdFromWindow(hwnd);
            _appWindow = AppWindow.GetFromWindowId(_windowId);
            var s = AppSettings.Current;
            if (s.RememberWindow && s.WindowW >= 1000 && s.WindowH >= 700)
                _appWindow.Resize(new SizeInt32(s.WindowW, s.WindowH));
            else
                ApplyDefaultBounds();

            // 系统托盘 + 关闭到托盘
            _tray = new TrayIcon();
            _tray.ShowRequested += ShowFromTray;
            _tray.RescanRequested += () => AppState.Current.Rescan();
            _tray.ExitRequested += RealExit;
            _appWindow.Closing += OnAppClosing;

            Closed += (_, _) =>
            {
                SaveWindowState();
                _tray?.Dispose();
                _tray = null;
            };
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"[window] {ex}");
        }
    }

    /// <summary>默认窗口尺寸 1400×980，并在当前显示器工作区居中。</summary>
    private void ApplyDefaultBounds()
    {
        try
        {
            if (_appWindow == null) return;
            var area = DisplayArea.GetFromWindowId(_windowId, DisplayAreaFallback.Primary);
            var wa = area.WorkArea;
            int w = Math.Min(DefaultWidth, Math.Max(800, wa.Width - 40));
            int h = Math.Min(DefaultHeight, Math.Max(600, wa.Height - 40));
            int x = wa.X + Math.Max(0, (wa.Width - w) / 2);
            int y = wa.Y + Math.Max(0, (wa.Height - h) / 2);
            _appWindow.MoveAndResize(new RectInt32(x, y, w, h));
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"[bounds] {ex}");
        }
    }

    /// <summary>关闭窗口：开启“关闭到托盘”时隐藏到托盘，否则正常退出。</summary>
    private void OnAppClosing(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (_exiting) return;
        if (AppSettings.Current.CloseToTray && _tray != null)
        {
            args.Cancel = true;
            SaveWindowState();
            try { sender.Hide(); }
            catch (Exception ex) { System.Diagnostics.Debug.WriteLine($"[hide] {ex}"); }
        }
    }

    private void SaveWindowState()
    {
        try
        {
            if (_appWindow != null && AppSettings.Current.RememberWindow)
            {
                AppSettings.Current.WindowW = _appWindow.Size.Width;
                AppSettings.Current.WindowH = _appWindow.Size.Height;
            }
            AppSettings.Current.Save();
        }
        catch { }
    }

    /// <summary>从托盘恢复并激活主窗口。</summary>
    private void ShowFromTray()
    {
        try
        {
            _appWindow?.Show();
            if (_appWindow?.Presenter is OverlappedPresenter p && p.State == OverlappedPresenterState.Minimized)
            {
                p.Restore();
            }
            Activate();
            var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
            SetForegroundWindow(hwnd);
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"[tray show] {ex}");
        }
    }

    /// <summary>真正退出应用（托盘菜单“退出”）。</summary>
    private void RealExit()
    {
        _exiting = true;
        try
        {
            SaveWindowState();
            _tray?.Dispose();
            _tray = null;
        }
        catch { }
        Application.Current.Exit();
    }

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hWnd);

    /// <summary>应用外观主题：就地改写共享画刷属性，页面与样式即时跟随。</summary>
    public void ApplyTheme()
    {
        try
        {
            if (UiUtil.Find("AppBackgroundBrush") is Brush bg) RootGrid.Background = bg;
            ThemeManager.Apply(RootGrid, AppSettings.Current.Theme);
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"[theme] {ex}");
        }
    }

    /// <summary>恢复默认窗口尺寸并居中。</summary>
    public void ResetWindowSize()
    {
        ApplyDefaultBounds();
    }

    /// <summary>核心状态变化 → 顶栏 / 侧栏设备信息。</summary>
    private void UpdateChrome()
    {
        var st = AppState.Current;

        SideLink.Text = st.LinkLabel;
        if (st.BatteryPercent.HasValue)
        {
            SideBattery.Text = $"{st.BatteryPercent}%";
            BatteryHost.Opacity = 1;
            BatFill.Width = Math.Clamp(16.0 * st.BatteryPercent.Value / 100.0, 1.5, 16);
        }
        else
        {
            SideBattery.Text = "--%";
            BatteryHost.Opacity = 0.35;
            BatFill.Width = 3;
        }
        LinkDot.Fill = st.Connected ? UiUtil.Brush("OkBrush") : UiUtil.Brush("TextFaintBrush");

        string battery = st.BatteryPercent.HasValue ? $"{st.BatteryPercent}%" : "--";
        PageSubtitle.Text = st.Connected
            ? $"{st.LinkLabel} · 固件 {st.Snap.FwText} · 电量 {battery}"
            : "未连接设备 · 请接入 Rainy75 V2";

        _syncProfile = true;
        var names = new List<string>();
        if (st.Snap.Names.Count > 0)
        {
            for (int i = 0; i < st.Snap.Names.Count; i++)
            {
                string n = st.Snap.Names[i];
                names.Add("配置：" + (string.IsNullOrWhiteSpace(n) ? $"配置 {i + 1}" : n));
            }
        }
        else
        {
            names.AddRange(new[] { "配置：配置 1", "配置：配置 2", "配置：配置 3", "配置：配置 4" });
        }
        ProfileCombo.ItemsSource = names;
        if (st.Snap.CurProfile < names.Count) ProfileCombo.SelectedIndex = st.Snap.CurProfile;
        _syncProfile = false;
    }

    private void Nav_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button b && int.TryParse(b.Tag?.ToString(), out int idx))
        {
            Navigate(idx);
        }
    }

    private void Navigate(int idx)
    {
        if (idx < 0 || idx >= PageTypes.Length) idx = 0;
        if (idx == _page) return;
        _page = idx;
        PageTitle.Text = Titles[idx];
        for (int i = 0; i < PageTypes.Length; i++)
        {
            bool on = i == idx;
            // 侧栏文字：选中为淡紫渐变胶囊 + 紫字加粗
            var tb = _textNav[i];
            tb.Background = on ? UiUtil.Paint("NavSelBrush") : UiUtil.Brush("TransparentBrush");
            tb.BorderBrush = on ? UiUtil.Paint("GlassStrokeBrush") : UiUtil.Brush("TransparentBrush");
            tb.Foreground = on ? UiUtil.Brush("AccentBrush") : UiUtil.Brush("TextSecondaryBrush");
            tb.FontWeight = on ? Microsoft.UI.Text.FontWeights.SemiBold : Microsoft.UI.Text.FontWeights.Normal;
            // 图标轨：选中项仅图标变紫（无底色块）
            var rb = _railNav[i];
            rb.Background = UiUtil.Brush("TransparentBrush");
            rb.Foreground = on ? UiUtil.Brush("AccentBrush") : UiUtil.Brush("TextSecondaryBrush");
        }
        ContentFrame.Navigate(PageTypes[idx]);
        AppSettings.Current.LastPage = idx;
        AppSettings.Current.Save();
    }

    private void Refresh_Click(object sender, RoutedEventArgs e)
    {
        AppState.Current.Rescan();
    }

    private void Profile_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_syncProfile) return;
        if (ProfileCombo.SelectedIndex >= 0)
        {
            AppState.Current.SetProfile(ProfileCombo.SelectedIndex);
        }
    }

    private void ShowToast(string text, bool isError)
    {
        try
        {
            if (string.IsNullOrWhiteSpace(text)) return;
            var tb = new TextBlock
            {
                Text = text,
                Foreground = UiUtil.Brush("WhiteBrush"),
                FontSize = 13,
                TextWrapping = TextWrapping.Wrap,
                MaxWidth = 460,
            };
            var border = new Border
            {
                Background = isError ? UiUtil.Solid(0xEF, 0x44, 0x44, 0xF0) : UiUtil.Solid(0x1A, 0x23, 0x31, 0xE6),
                CornerRadius = new CornerRadius(10),
                Padding = new Thickness(16, 10, 16, 10),
                Child = tb,
            };
            ToastLayer.Children.Add(border);
            var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(3.5) };
            timer.Tick += (_, _) =>
            {
                timer.Stop();
                ToastLayer.Children.Remove(border);
            };
            timer.Start();
        }
        catch { }
    }
}
