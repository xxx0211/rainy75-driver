using System;
using System.Reflection;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;
using Rainy75Driver.Core;
using Rainy75Driver.Ui;

namespace Rainy75Driver.Views;

/// <summary>
/// 软件设置：左列「外观 / 启动与托盘」、右列「窗口 / 关于与维护」两张错落玻璃卡（对应第二张效果图）。
/// </summary>
public sealed partial class SoftwareSettingsPage : Page
{
    private bool _sync;

    public SoftwareSettingsPage()
    {
        InitializeComponent();
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        LoadFromSettings();
    }

    private void LoadFromSettings()
    {
        var s = AppSettings.Current;
        _sync = true;
        try
        {
            UiUtil.SetPill(ThemeLight, s.Theme == 0);
            UiUtil.SetPill(ThemeDark, s.Theme != 0);
            AutoStartSwitch.IsChecked = s.Autostart;
            StartMinSwitch.IsChecked = s.StartMinimized;
            CloseTraySwitch.IsChecked = s.CloseToTray;
            RememberWinSwitch.IsChecked = s.RememberWindow;

            var v = Assembly.GetExecutingAssembly().GetName().Version;
            VersionText.Text = v != null ? $"v{v.Major}.{v.Minor}.{Math.Max(0, v.Build)}" : "v0.19.0";
        }
        finally
        {
            _sync = false;
        }
    }

    private void Theme_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button b || !int.TryParse(b.Tag?.ToString(), out int t)) return;
        var s = AppSettings.Current;
        s.Theme = t;
        s.Save();
        UiUtil.SetPill(ThemeLight, t == 0);
        UiUtil.SetPill(ThemeDark, t != 0);
        MainWindow.Instance?.ApplyTheme();
    }

    private void AutoStart_Click(object sender, RoutedEventArgs e)
    {
        if (_sync) return;
        var s = AppSettings.Current;
        s.Autostart = AutoStartSwitch.IsChecked == true;
        s.ApplyAutostart();
        s.Save();
    }

    private void StartMin_Click(object sender, RoutedEventArgs e)
    {
        if (_sync) return;
        var s = AppSettings.Current;
        s.StartMinimized = StartMinSwitch.IsChecked == true;
        s.Save();
    }

    private void CloseTray_Click(object sender, RoutedEventArgs e)
    {
        if (_sync) return;
        var s = AppSettings.Current;
        s.CloseToTray = CloseTraySwitch.IsChecked == true;
        s.Save();
    }

    private void RememberWin_Click(object sender, RoutedEventArgs e)
    {
        if (_sync) return;
        var s = AppSettings.Current;
        s.RememberWindow = RememberWinSwitch.IsChecked == true;
        s.Save();
    }

    private void ResetWindow_Click(object sender, RoutedEventArgs e)
    {
        MainWindow.Instance?.ResetWindowSize();
    }

    private void OpenDir_Click(object sender, RoutedEventArgs e)
    {
        AppSettings.Current.OpenConfigDir();
    }
}
