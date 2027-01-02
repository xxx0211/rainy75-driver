using System;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;
using Rainy75Driver.Core;
using Rainy75Driver.Ui;

namespace Rainy75Driver.Views;

/// <summary>
/// 快速设置：大圆角玻璃托板上的彩色玻璃键帽键盘 + 设备 / 背光 / 性能三张玻璃卡。
/// 所有修改即时写入键盘。
/// </summary>
public sealed partial class QuickSettingsPage : Page
{
    private static readonly int[] DebounceOptions = { 0, 1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20 };

    private Button[] _rateButtons = Array.Empty<Button>();
    private bool _sync;

    public QuickSettingsPage()
    {
        InitializeComponent();
        _rateButtons = new[] { Rate0, Rate1, Rate2, Rate3 };
        KeyboardView.Build(KbCanvas, null);
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        AppState.Current.Changed += RefreshUi;
        RefreshUi();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        AppState.Current.Changed -= RefreshUi;
    }

    private void RefreshUi()
    {
        try
        {
            _sync = true;
            var st = AppState.Current;
            var snap = st.Snap;

            DevLink.Text = st.Connected ? st.LinkLabel : "未连接";
            DevLink.Foreground = st.Connected ? UiUtil.Brush("OkBrush") : UiUtil.Brush("TextPrimaryBrush");
            DevFw.Text = st.Connected ? $"v{snap.FwText}" : "—";
            string profileName = snap.CurProfile >= 0 && snap.CurProfile < snap.Names.Count ? snap.Names[snap.CurProfile] : "";
            DevProfile.Text = st.Connected ? (string.IsNullOrWhiteSpace(profileName) ? $"配置 {snap.CurProfile + 1}" : profileName) : "—";
            DevBattery.Text = st.BatteryPercent.HasValue ? $"{st.BatteryPercent}%" : "—";

            var lm = snap.Light;
            LightToggle.IsChecked = lm.Enabled;
            LightName.Text = $"灯效 · {st.EffectName(lm.Mode)}";
            BrightSlider.Value = Math.Clamp((int)lm.V, 0, 240);
            BrightVal.Text = $"亮度 {Math.Round(Math.Clamp((int)lm.V, 0, 240) / 240.0 * 100)}%";

            for (int i = 0; i < _rateButtons.Length; i++)
            {
                UiUtil.SetPill(_rateButtons[i], i == snap.Rate);
            }

            DebDownVal.Text = $"{snap.DebounceDown} ms";
            DebUpVal.Text = $"{snap.DebounceUp} ms";
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"[quick] {ex}");
        }
        finally
        {
            _sync = false;
        }
    }

    private void Reconnect_Click(object sender, RoutedEventArgs e)
    {
        AppState.Current.Rescan();
    }

    private void LightToggle_Click(object sender, RoutedEventArgs e)
    {
        if (_sync) return;
        var lm = AppState.Current.Snap.Light;
        lm.Enabled = LightToggle.IsChecked == true;
        AppState.Current.SetLight(lm);
    }

    private void Bright_Changed(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        if (_sync) return;
        if (BrightVal != null)
        {
            BrightVal.Text = $"亮度 {Math.Round(e.NewValue / 240.0 * 100)}%";
        }
        var lm = AppState.Current.Snap.Light;
        lm.V = (byte)Math.Clamp((int)Math.Round(e.NewValue), 0, 240);
        AppState.Current.SetLight(lm);
    }

    private void Rate_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button b || !int.TryParse(b.Tag?.ToString(), out int hz)) return;
        var rates = AppState.Current.Catalog.ReportRates;
        int idx = 0;
        for (int i = 0; i < rates.Count; i++) if (rates[i] == hz) idx = i;
        for (int i = 0; i < _rateButtons.Length; i++) UiUtil.SetPill(_rateButtons[i], i == idx);
        AppState.Current.SetRate(idx);
    }

    private void DebDown_Click(object sender, RoutedEventArgs e) => ShowDebounceMenu(DebDownRow, true);

    private void DebUp_Click(object sender, RoutedEventArgs e) => ShowDebounceMenu(DebUpRow, false);

    /// <summary>消抖以纯文本行展示，点击弹出候选值菜单。</summary>
    private void ShowDebounceMenu(Button anchor, bool down)
    {
        var snap = AppState.Current.Snap;
        int cur = down ? snap.DebounceDown : snap.DebounceUp;
        var flyout = new MenuFlyout();
        foreach (int v in DebounceOptions)
        {
            var item = new MenuFlyoutItem { Text = (v == cur ? "✓ " : "    ") + $"{v} ms" };
            int val = v;
            item.Click += (_, _) =>
            {
                var s = AppState.Current.Snap;
                if (down) AppState.Current.SetDebounce(val, s.DebounceUp);
                else AppState.Current.SetDebounce(s.DebounceDown, val);
            };
            flyout.Items.Add(item);
        }
        flyout.ShowAt(anchor);
    }
}
