using System;
using System.Collections.Generic;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;
using Rainy75Driver.Core;
using Rainy75Driver.Ui;

namespace Rainy75Driver.Views;

/// <summary>键盘设置：板载配置/重命名、性能（回报率/消抖）、电源（休眠/低电量）。</summary>
public sealed partial class KeyboardSettingsPage : Page
{
    private readonly Button[] _rateButtons;
    private bool _sync;

    public KeyboardSettingsPage()
    {
        InitializeComponent();
        _rateButtons = new[] { Rate0, Rate1, Rate2, Rate3 };
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        AppState.Current.Changed += OnStateChanged;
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
            var names = new List<string>();
            for (int i = 0; i < st.Catalog.Profiles; i++)
            {
                string n = i < snap.Names.Count ? snap.Names[i] : "";
                names.Add(string.IsNullOrWhiteSpace(n) ? $"配置 {i + 1}" : n);
            }
            ProfileCombo.ItemsSource = names;
            int cur = Math.Clamp((int)snap.CurProfile, 0, Math.Max(0, names.Count - 1));
            ProfileCombo.SelectedIndex = cur;
            if (cur < names.Count) RenameBox.Text = names[cur];

            for (int i = 0; i < _rateButtons.Length; i++) UiUtil.SetSegment(_rateButtons[i], i == snap.Rate);

            DebDownSlider.Value = snap.DebounceDown;
            DebDownVal.Text = $"{snap.DebounceDown} ms";
            DebUpSlider.Value = snap.DebounceUp;
            DebUpVal.Text = $"{snap.DebounceUp} ms";

            int lightMin = snap.Sleep.Count > 0 ? Math.Clamp(snap.Sleep[0] / 60, 1, 60) : 10;
            int deepMin = snap.Sleep.Count > 1 ? Math.Clamp(snap.Sleep[1] / 60, 1, 180) : 30;
            SleepLightSlider.Value = lightMin;
            SleepLightVal.Text = $"{lightMin} 分钟";
            SleepDeepSlider.Value = deepMin;
            SleepDeepVal.Text = $"{deepMin} 分钟";

            int low = Math.Clamp((int)snap.LowBatt, 5, 50);
            LowBattSlider.Value = low;
            LowBattVal.Text = $"{low}%";
        }
        finally
        {
            _sync = false;
        }
    }

    private void Profile_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_sync) return;
        int idx = ProfileCombo.SelectedIndex;
        if (idx >= 0)
        {
            AppState.Current.SetProfile(idx);
            var names = AppState.Current.Snap.Names;
            RenameBox.Text = idx < names.Count && !string.IsNullOrWhiteSpace(names[idx]) ? names[idx] : $"配置 {idx + 1}";
        }
    }

    private void Rename_Click(object sender, RoutedEventArgs e)
    {
        int idx = ProfileCombo.SelectedIndex;
        if (idx < 0) return;
        string name = RenameBox.Text.Trim();
        if (name.Length == 0) return;
        AppState.Current.SetProfileName(idx, name);
    }

    private void Rate_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button b || !int.TryParse(b.Tag?.ToString(), out int hz)) return;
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

    private void SleepLight_Changed(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        int v = (int)Math.Round(e.NewValue);
        SleepLightVal.Text = $"{v} 分钟";
        if (_sync) return;
        AppState.Current.SetSleep(v, CurrentDeep);
    }

    private void SleepDeep_Changed(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        int v = (int)Math.Round(e.NewValue);
        SleepDeepVal.Text = $"{v} 分钟";
        if (_sync) return;
        AppState.Current.SetSleep(CurrentLight, v);
    }

    private int CurrentLight => Math.Clamp((int)Math.Round(SleepLightSlider.Value), 1, 60);
    private int CurrentDeep => Math.Clamp((int)Math.Round(SleepDeepSlider.Value), 1, 180);

    private void LowBatt_Changed(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        int v = (int)Math.Round(e.NewValue);
        LowBattVal.Text = $"{v}%";
        if (_sync) return;
        AppState.Current.SetLowBatt(v);
    }
}
