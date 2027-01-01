using System;
using System.Collections.Generic;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;
using Rainy75Driver.Core;
using Rainy75Driver.Core.Models;
using Rainy75Driver.Ui;

namespace Rainy75Driver.Views;

/// <summary>重新映射按键：点键盘选键 → 选键码即时写入当前层。</summary>
public sealed partial class RemapPage : Page
{
    private readonly Button[] _layers;
    private readonly List<CodeDto> _codes;
    private List<KeyVisual> _keys = new();
    private KeyVisual? _sel;
    private int _layer;
    private bool _sync;

    public RemapPage()
    {
        InitializeComponent();
        _layers = new[] { L0, L1, L2, L3, L4, L5 };
        _codes = AppState.Current.Catalog.Codes;
        CodeCombo.ItemsSource = _codes;
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        AppState.Current.Changed += OnStateChanged;
        _keys = KeyboardView.Build(KbCanvas, OnKeyTap);
        AppState.Current.Ensure(1);
        RefreshUi();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        AppState.Current.Changed -= OnStateChanged;
        base.OnNavigatedFrom(e);
    }

    private void OnStateChanged() => RefreshUi();

    private void OnKeyTap(KeyVisual v)
    {
        if (!ReferenceEquals(_sel, v))
        {
            KeyboardView.SetSelected(_sel, false);
            _sel = v;
            KeyboardView.SetSelected(_sel, true);
        }
        RefreshUi();
    }

    private int CurrentCode(int idx)
    {
        var layers = AppState.Current.Snap.Layers;
        if (_layer < 0 || _layer >= layers.Count) return int.MinValue;
        var row = layers[_layer];
        if (idx < 0 || idx >= row.Count) return int.MinValue;
        return unchecked((short)row[idx]);
    }

    private void RefreshUi()
    {
        var st = AppState.Current;
        _sync = true;
        try
        {
            for (int i = 0; i < _layers.Length; i++) UiUtil.SetSegment(_layers[i], i == _layer);

            if (_sel == null)
            {
                SelKeyText.Text = "点击上方键盘选择按键";
                CurCodeText.Text = "—";
                CodeCombo.SelectedIndex = -1;
                return;
            }
            int idx = _sel.Def.Index;
            SelKeyText.Text = $"{_sel.Def.Name}  ·  槽位 {idx}";
            int code = CurrentCode(idx);
            CurCodeText.Text = code == int.MinValue ? "未读取" : $"{st.CodeName(code)}";

            int comboIdx = -1;
            for (int i = 0; i < _codes.Count; i++)
            {
                if (_codes[i].Code == code) { comboIdx = i; break; }
            }
            CodeCombo.SelectedIndex = comboIdx;
        }
        finally
        {
            _sync = false;
        }
    }

    private void Layer_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button b && int.TryParse(b.Tag?.ToString(), out int idx))
        {
            _layer = idx;
            RefreshUi();
        }
    }

    private void Code_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_sync || _sel == null) return;
        if (CodeCombo.SelectedItem is CodeDto cd)
        {
            AppState.Current.SetKey(_layer, _sel.Def.Index, cd.Code);
            CurCodeText.Text = cd.Name;
        }
    }

    private void ResetLayer_Click(object sender, RoutedEventArgs e)
    {
        AppState.Current.ResetLayer(_layer);
    }

    private void Reload_Click(object sender, RoutedEventArgs e)
    {
        AppState.Current.Ensure(1);
    }
}
