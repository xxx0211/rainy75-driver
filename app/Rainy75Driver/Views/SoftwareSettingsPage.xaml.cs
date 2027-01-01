using System;
using System.Reflection;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;
using Rainy75Driver.Core;
using Rainy75Driver.Ui;

namespace Rainy75Driver.Views;

/// <summary>软件设置：外观、启动与托盘、窗口、关于与维护（对应第二张效果图）。</summary>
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
            UiUtil.SetSegment(ThemeLight, s.Theme == 0);
            UiUtil.SetSegment(ThemeDark, s.Theme != 0);
            AutoStartSwitch.IsOn = s.Autostart;
            StartMinSwitch.IsOn = s.StartMinimized;
            CloseTraySwitch.IsOn = s.CloseToTray;
            RememberWinSwitch.IsOn = s.RememberWindow;

            var v = Assembly.GetExecutingAssembly().GetName().Version;
            VersionText.Text = v != null ? $"v{v.Major}.{v.Minor}.{Math.Max(0, v.Build)}" : "v0.18.0";
            ConfigDirText.Text = AppSettings.ConfigDir;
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
        UiUtil.SetSegment(ThemeLight, t == 0);
        UiUtil.SetSegment(ThemeDark, t != 0);
        MainWindow.Current?.ApplyTheme();
    }

    private void AutoStart_Toggled(object sender, RoutedEventArgs e)
    {
        if (_sync) return;
        var s = AppSettings.Current;
        s.Autostart = AutoStartSwitch.IsOn;
        s.ApplyAutostart();
        s.Save();
    }

    private void StartMin_Toggled(object sender, RoutedEventArgs e)
    {
        if (_sync) return;
        var s = AppSettings.Current;
        s.StartMinimized = StartMinSwitch.IsOn;
        s.Save();
    }

    private void CloseTray_Toggled(object sender, RoutedEventArgs e)
    {
        if (_sync) return;
        var s = AppSettings.Current;
        s.CloseToTray = CloseTraySwitch.IsOn;
        s.Save();
    }

    private void RememberWin_Toggled(object sender, RoutedEventArgs e)
    {
        if (_sync) return;
        var s = AppSettings.Current;
        s.RememberWindow = RememberWinSwitch.IsOn;
        s.Save();
    }

    private void ResetWindow_Click(object sender, RoutedEventArgs e)
    {
        MainWindow.Current?.ResetWindowSize();
    }

    private void OpenDir_Click(object sender, RoutedEventArgs e)
    {
        AppSettings.Current.OpenConfigDir();
    }
}
