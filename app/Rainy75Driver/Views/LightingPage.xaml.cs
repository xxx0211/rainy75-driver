using System;
using System.Collections.Generic;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using Microsoft.UI.Xaml.Shapes;
using Rainy75Driver.Core;
using Rainy75Driver.Ui;

namespace Rainy75Driver.Views;

/// <summary>灯效：固件灯效库 + 参数（亮度/速度/色相/饱和度/方向/色彩）+ 实时预览。</summary>
public sealed partial class LightingPage : Page
{
    private const int PreviewCols = 14;
    private readonly List<string> _items = new();
    private readonly List<int> _rowMode = new();
    private readonly List<Ellipse> _dots = new();
    private bool _sync;

    public LightingPage()
    {
        InitializeComponent();
        BuildEffectList();
        BuildPreviewDots();
    }

    private void BuildEffectList()
    {
        var cat = AppState.Current.Catalog;
        for (int g = 0; g < cat.EffectGroups.Count; g++)
        {
            var group = cat.EffectGroups[g];
            _items.Add($"——  {group}  ——");
            _rowMode.Add(-1);
            foreach (var e in cat.Effects)
            {
                if (e.Group != g) continue;
                _items.Add($"{e.Name}   ·   {e.Desc}");
                _rowMode.Add(e.Value);
            }
        }
        EffectList.ItemsSource = _items;
    }

    private void BuildPreviewDots()
    {
        PreviewCanvas.Children.Clear();
        _dots.Clear();
        for (int i = 0; i < 82; i++)
        {
            int col = i % PreviewCols;
            int row = i / PreviewCols;
            var dot = new Ellipse
            {
                Width = 16,
                Height = 16,
                Fill = UiUtil.Solid(0xC0, 0xC8, 0xE0),
            };
            Canvas.SetLeft(dot, col * 23);
            Canvas.SetTop(dot, row * 23);
            PreviewCanvas.Children.Add(dot);
            _dots.Add(dot);
        }
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        AppState.Current.Changed += OnStateChanged;
        AppState.Current.PreviewRgb += OnPreviewRgb;
        RefreshUi();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        AppState.Current.Changed -= OnStateChanged;
        AppState.Current.PreviewRgb -= OnPreviewRgb;
        base.OnNavigatedFrom(e);
    }

    private void OnStateChanged() => RefreshUi();

    private void OnPreviewRgb(List<List<byte>> frame)
    {
        for (int i = 0; i < _dots.Count && i < frame.Count; i++)
        {
            var c = frame[i];
            if (c.Count < 3) continue;
            _dots[i].Fill = UiUtil.Solid(c[0], c[1], c[2]);
        }
    }

    private void RefreshUi()
    {
        var st = AppState.Current;
        var lm = st.Snap.Light;
        _sync = true;
        try
        {
            LightToggle.IsChecked = lm.Enabled;
            CurEffect.Text = $"当前：{st.EffectName(lm.Mode)}";
            UiUtil.SetSegment(Cm0, lm.ColorMode == 0);
            UiUtil.SetSegment(Cm1, lm.ColorMode != 0);
            UiUtil.SetSegment(Dir0, lm.Direction == 0);
            UiUtil.SetSegment(Dir1, lm.Direction != 0);

            BrightSlider.Value = lm.V;
            BrightVal.Text = $"{Math.Round(lm.V / 240.0 * 100)}%";
            SpeedSlider.Value = lm.Speed;
            SpeedVal.Text = $"{lm.Speed}";
            HueSlider.Value = lm.H;
            HueVal.Text = $"{lm.H}";
            SatSlider.Value = lm.S;
            SatVal.Text = $"{lm.S}";

            int sel = -1;
            for (int i = 0; i < _rowMode.Count; i++)
            {
                if (_rowMode[i] == lm.Mode) { sel = i; break; }
            }
            if (EffectList.SelectedIndex != sel) EffectList.SelectedIndex = sel;
        }
        finally
        {
            _sync = false;
        }
    }

    private void Apply(Action<Core.Models.LightModeDto> mutate)
    {
        var lm = AppState.Current.Snap.Light;
        mutate(lm);
        AppState.Current.SetLight(lm);
    }

    private void Effect_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        int idx = EffectList.SelectedIndex;
        if (_sync || idx < 0 || idx >= _rowMode.Count) return;
        int mode = _rowMode[idx];
        if (mode <= 0)
        {
            // 分组标题：恢复当前灯效选中
            RefreshUi();
            return;
        }
        Apply(lm => lm.Mode = (byte)mode);
        CurEffect.Text = $"当前：{AppState.Current.EffectName((byte)mode)}";
    }

    private void LightToggle_Click(object sender, RoutedEventArgs e)
    {
        if (_sync) return;
        Apply(lm => lm.Enabled = LightToggle.IsChecked == true);
    }

    private void ColorMode_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button b && int.TryParse(b.Tag?.ToString(), out int v))
        {
            Apply(lm => lm.ColorMode = (byte)v);
            UiUtil.SetSegment(Cm0, v == 0);
            UiUtil.SetSegment(Cm1, v != 0);
        }
    }

    private void Dir_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button b && int.TryParse(b.Tag?.ToString(), out int v))
        {
            Apply(lm => lm.Direction = (byte)v);
            UiUtil.SetSegment(Dir0, v == 0);
            UiUtil.SetSegment(Dir1, v != 0);
        }
    }

    private void Bright_Changed(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        if (_sync) return;
        int v = (int)Math.Round(e.NewValue);
        BrightVal.Text = $"{Math.Round(v / 240.0 * 100)}%";
        Apply(lm => lm.V = (byte)Math.Clamp(v, 0, 240));
    }

    private void Speed_Changed(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        if (_sync) return;
        int v = (int)Math.Round(e.NewValue);
        SpeedVal.Text = $"{v}";
        Apply(lm => lm.Speed = (byte)Math.Clamp(v, 0, 255));
    }

    private void Hue_Changed(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        if (_sync) return;
        int v = (int)Math.Round(e.NewValue);
        HueVal.Text = $"{v}";
        Apply(lm => lm.H = (byte)Math.Clamp(v, 0, 255));
    }

    private void Sat_Changed(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        if (_sync) return;
        int v = (int)Math.Round(e.NewValue);
        SatVal.Text = $"{v}";
        Apply(lm => lm.S = (byte)Math.Clamp(v, 0, 255));
    }

    private void ReadPreview_Click(object sender, RoutedEventArgs e)
    {
        AppState.Current.ReadPreview();
    }
}
