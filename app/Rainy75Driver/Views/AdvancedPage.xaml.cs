using System;
using System.Collections.Generic;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;
using Rainy75Driver.Core;
using Rainy75Driver.Core.Models;
using Rainy75Driver.Ui;

namespace Rainy75Driver.Views;

/// <summary>高级键：点键盘选键 → 选择规则（关闭/改键/按住/SOCD/覆盖）→ 写入键盘。</summary>
public sealed partial class AdvancedPage : Page
{
    private readonly Button[] _modes;
    private readonly Button[] _socdButtons;
    private readonly Button[] _modButtons;
    private readonly List<CodeDto> _codes;
    private readonly List<string> _key2Names = new();
    private readonly List<int> _key2Values = new();

    private List<KeyVisual> _keys = new();
    private KeyVisual? _sel;
    private int _selIdx = -1;
    private int _slot = -1;

    private byte _mode;
    private int _outCode;
    private byte _hold = 1;
    private byte _key2;
    private byte _socd;
    private byte _inMods;
    private bool _sync;

    public AdvancedPage()
    {
        InitializeComponent();
        _modes = new[] { M0, M1, M2, M3, M4 };
        _socdButtons = new[] { S0, S1, S2, S3 };
        _modButtons = new[] { Mod0, Mod1, Mod2, Mod3 };
        _codes = AppState.Current.Catalog.Codes;
        OutCombo.ItemsSource = _codes;

        _key2Names.Add("未设置");
        _key2Values.Add(0);
        foreach (var k in AppState.Current.Catalog.Keys)
        {
            if (k.Index == 0) continue;
            _key2Names.Add(k.Name);
            _key2Values.Add(k.Index);
        }
        Key2Combo.ItemsSource = _key2Names;
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        AppState.Current.Changed += OnStateChanged;
        _keys = KeyboardView.Build(KbCanvas, OnKeyTap);
        AppState.Current.Ensure(2);
        RefreshUi();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        AppState.Current.Changed -= OnStateChanged;
        base.OnNavigatedFrom(e);
    }

    private void OnStateChanged()
    {
        if (_selIdx < 0 && AppState.Current.Snap.Adv.Count > 0) return;
        // 快照刷新后重新读取当前键规则（丢弃未写入草稿）
        if (_selIdx >= 0) LoadAdv(_selIdx);
        Render();
    }

    private void OnKeyTap(KeyVisual v)
    {
        if (!ReferenceEquals(_sel, v))
        {
            KeyboardView.SetSelected(_sel, false);
            _sel = v;
            KeyboardView.SetSelected(_sel, true);
            _selIdx = v.Def.Index;
            LoadAdv(_selIdx);
        }
        Render();
    }

    private void LoadAdv(int idx)
    {
        var st = AppState.Current;
        var adv = st.Snap.Adv;
        _slot = -1;
        _mode = 0; _outCode = 0; _hold = 1; _key2 = 0; _socd = 0; _inMods = 0;

        for (int i = 0; i < adv.Count; i++)
        {
            if (adv[i].Mode != 0 && adv[i].Key1 == idx)
            {
                _slot = i;
                var a = adv[i];
                _mode = a.Mode;
                _outCode = a.OutCode;
                _hold = (byte)Math.Clamp(a.Hold == 0 ? 1 : a.Hold, 1, 100);
                _key2 = a.Key2;
                _socd = a.Socd;
                _inMods = a.InMods;
                break;
            }
        }
        if (_slot < 0)
        {
            for (int i = 0; i < adv.Count; i++)
            {
                if (adv[i].Mode == 0) { _slot = i; break; }
            }
        }
    }

    private void RefreshUi() => Render();

    private void Render()
    {
        var st = AppState.Current;
        _sync = true;
        try
        {
            for (int i = 0; i < _modes.Length; i++) UiUtil.SetSegment(_modes[i], i == _mode);

            if (_selIdx < 0 || _sel == null)
            {
                SelKeyText.Text = "—";
                SlotInfo.Text = "点击上方键盘选择按键";
                PanelOut.Visibility = Visibility.Collapsed;
                PanelSocd.Visibility = Visibility.Collapsed;
                PanelOv.Visibility = Visibility.Collapsed;
                return;
            }

            SelKeyText.Text = $"{_sel.Def.Name}  ·  槽位 {_selIdx}";
            SlotInfo.Text = _slot >= 0 ? $"高级键槽位 {_slot + 1}" : "槽位已满";

            PanelOut.Visibility = _mode == 1 || _mode == 2 || _mode == 4 ? Visibility.Visible : Visibility.Collapsed;
            HoldRow.Visibility = _mode == 1 || _mode == 2 ? Visibility.Visible : Visibility.Collapsed;
            PanelSocd.Visibility = _mode == 3 ? Visibility.Visible : Visibility.Collapsed;
            PanelOv.Visibility = _mode == 4 ? Visibility.Visible : Visibility.Collapsed;

            int outIdx = 0;
            for (int i = 0; i < _codes.Count; i++)
            {
                if (_codes[i].Code == _outCode) { outIdx = i; break; }
            }
            OutCombo.SelectedIndex = outIdx;

            HoldSlider.Value = _hold;
            HoldVal.Text = $"{_hold * 10} ms";

            int k2Idx = Math.Max(0, _key2Values.IndexOf(_key2));
            Key2Combo.SelectedIndex = k2Idx;

            for (int i = 0; i < _socdButtons.Length; i++) UiUtil.SetSegment(_socdButtons[i], i == _socd);
            for (int i = 0; i < _modButtons.Length; i++)
            {
                int bit = 1 << i;
                UiUtil.SetSegment(_modButtons[i], (_inMods & bit) != 0);
            }
        }
        finally
        {
            _sync = false;
        }
    }

    private void Mode_Click(object sender, RoutedEventArgs e)
    {
        if (_selIdx < 0) return;
        if (sender is Button b && int.TryParse(b.Tag?.ToString(), out int m))
        {
            _mode = (byte)m;
            Render();
        }
    }

    private void Out_Changed(object sender, SelectionChangedEventArgs e)
    {
        if (_sync) return;
        if (OutCombo.SelectedItem is CodeDto cd) _outCode = cd.Code;
    }

    private void Hold_Changed(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        if (_sync) return;
        _hold = (byte)Math.Clamp((int)Math.Round(e.NewValue), 1, 100);
        HoldVal.Text = $"{_hold * 10} ms";
    }

    private void Key2_Changed(object sender, SelectionChangedEventArgs e)
    {
        if (_sync) return;
        int i = Key2Combo.SelectedIndex;
        if (i >= 0 && i < _key2Values.Count) _key2 = (byte)_key2Values[i];
    }

    private void Socd_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button b && int.TryParse(b.Tag?.ToString(), out int v))
        {
            _socd = (byte)v;
            for (int i = 0; i < _socdButtons.Length; i++) UiUtil.SetSegment(_socdButtons[i], i == _socd);
        }
    }

    private void Mod_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button b && int.TryParse(b.Tag?.ToString(), out int bit))
        {
            _inMods = (byte)(_inMods ^ bit);
            for (int i = 0; i < _modButtons.Length; i++)
            {
                UiUtil.SetSegment(_modButtons[i], (_inMods & (1 << i)) != 0);
            }
        }
    }

    private void Revert_Click(object sender, RoutedEventArgs e)
    {
        if (_selIdx >= 0) LoadAdv(_selIdx);
        Render();
    }

    private void Write_Click(object sender, RoutedEventArgs e)
    {
        if (_selIdx < 0) return;
        if (_slot < 0)
        {
            AppState.Current.Send("{\"t\":\"Refresh\"}");
            return;
        }
        var adv = new Dictionary<string, object>
        {
            ["mode"] = _mode,
            ["layer"] = 0,
            ["key1"] = _selIdx,
            ["key2"] = _mode == 3 ? _key2 : 0,
            ["socd"] = _socd,
            ["inMods"] = _inMods,
            ["outMods"] = 0,
            ["outCode"] = _outCode,
            ["hold"] = _hold,
        };
        var payload = new Dictionary<string, object>
        {
            ["t"] = "SetAdv",
            ["slot"] = _slot,
            ["adv"] = adv,
        };
        AppState.Current.Send(JsonSerializer.Serialize(payload));
    }
}
