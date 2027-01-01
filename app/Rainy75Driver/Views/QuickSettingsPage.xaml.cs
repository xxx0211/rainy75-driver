using System;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;
using Rainy75Driver.Core;
using Rainy75Driver.Ui;

namespace Rainy75Driver.Views;

/// <summary>快速设置：键盘预览 + 设备 / 背光 / 性能三卡。</summary>
public sealed partial class QuickSettingsPage : Page
{
    private readonly Button[] _rateButtons;
    private bool _sync;

    public QuickSettingsPage()
    {
        InitializeComponent();
        _rateButtons = new[] { Rate0, Rate1, Rate2, Rate3 };
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        AppState.Current.Changed += OnStateChanged;
        KeyboardView.Build(KbCanvas, null);
        RefreshUi();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        AppState.Current.Changed -= OnStateChanged;
        base.OnNavigatedFrom(e);
    }

    private void OnStateChanged() => RefreshUi();

    private void RefreshUi()
    {
        var st = AppState.Current;
        var snap = st.Snap;
        _sync = true;
        try
        {
            DevLink.Text = st.Connected ? st.LinkLabel : "未连接";
            DevFw.Text = st.Connected ? $"v{snap.FwText}" : "—";
            string pname = snap.CurProfile < snap.Names.Count ? snap.Names[snap.CurProfile] : "";
            DevProfile.Text = st.Connected ? (string.IsNullOrWhiteSpace(pname) ? $"配置 {snap.CurProfile + 1}" : pname) : "—";
            DevBattery.Text = st.BatteryPercent.HasValue
                ? $"{st.BatteryPercent}%" + (st.BatteryCharge == 2 ? " · 充电中" : st.BatteryCharge == 1 ? " · 已充满" : "")
                : "—";

            // 背光
            var lm = snap.Light;
            LightToggle.IsOn = lm.Enabled;
            LightName.Text = $"灯效 · {st.EffectName(lm.Mode)}";
            BrightSlider.Value = lm.V;
            BrightVal.Text = $"{Math.Round(lm.V / 240.0 * 100)}%";

            // 性能
            for (int i = 0; i < _rateButtons.Length; i++)
            {
                UiUtil.SetSegment(_rateButtons[i], i == snap.Rate);
            }
            DebDownSlider.Value = snap.DebounceDown;
            DebUpSlider.Value = snap.DebounceUp;
            DebDownVal.Text = $"{snap.DebounceDown} ms";
            DebUpVal.Text = $"{snap.DebounceUp} ms";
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

    private void LightToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (_sync) return;
        var lm = AppState.Current.Snap.Light;
        lm.Enabled = LightToggle.IsOn;
        AppState.Current.SetLight(lm);
    }

    private void Bright_Changed(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        if (_sync) return;
        int v = (int)Math.Round(e.NewValue);
        BrightVal.Text = $"{Math.Round(v / 240.0 * 100)}%";
        var lm = AppState.Current.Snap.Light;
        lm.V = (byte)Math.Clamp(v, 0, 240);
        AppState.Current.SetLight(lm);
    }

    private void Rate_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button b) return;
        if (!int.TryParse(b.Tag?.ToString(), out int hz)) return;
        var rates = AppState.Current.Catalog.ReportRates;
        int idx = 0;
        for (int i = 0; i < rates.Count; i++) if (rates[i] == hz) idx = i;
        for (int i = 0; i < _rateButtons.Length; i++) UiUtil.SetSegment(_rateButtons[i], i == idx);
        AppState.Current.SetRate(idx);
    }

    private void DebDown_Changed(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        if (_sync) return;
        int v = (int)Math.Round(e.NewValue);
        DebDownVal.Text = $"{v} ms";
        AppState.Current.SetDebounce(v, AppState.Current.Snap.DebounceUp);
    }

    private void DebUp_Changed(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        if (_sync) return;
        int v = (int)Math.Round(e.NewValue);
        DebUpVal.Text = $"{v} ms";
        AppState.Current.SetDebounce(AppState.Current.Snap.DebounceDown, v);
    }
}
