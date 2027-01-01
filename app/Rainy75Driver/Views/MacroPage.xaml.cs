using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;
using Rainy75Driver.Core;
using Rainy75Driver.Core.Models;

namespace Rainy75Driver.Views;

/// <summary>宏：仅列出已创建的宏槽位，动作草稿编辑后「写入键盘」；下方支持把当前宏绑定到目标按键。</summary>
public sealed partial class MacroPage : Page
{
    private static readonly string[] StopNames = { "松开即停", "再按停止", "循环" };

    private readonly List<CodeDto> _codes;
    private readonly List<int> _visible = new();
    private readonly List<string> _keyNames = new();
    private readonly List<int> _keyIndexes = new();
    private List<MacroActionDto> _draft = new();
    private int _slot = -1;
    private bool _dirty;
    private bool _sync;

    private int _bindKey = -1;
    private int _bindLayer;
    private int _bindStop;

    public MacroPage()
    {
        InitializeComponent();
        _codes = AppState.Current.Catalog.Codes;
        CodeCombo.ItemsSource = _codes;
        if (_codes.Count > 0) CodeCombo.SelectedIndex = 0;

        foreach (var k in AppState.Current.Catalog.Keys)
        {
            _keyNames.Add(k.Name);
            _keyIndexes.Add(k.Index);
        }
        BindKeyCombo.ItemsSource = _keyNames;
        BindLayerCombo.ItemsSource = new List<string> { "层 1", "层 2", "层 3", "层 4", "层 5", "层 6" };
        BindStopCombo.ItemsSource = StopNames;
        BindLayerCombo.SelectedIndex = 0;
        BindStopCombo.SelectedIndex = 0;
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        AppState.Current.Changed += OnStateChanged;
        AppState.Current.Ensure(4 | 8);
        RefreshList();
        RenderEditor();
        RefreshBindings();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        AppState.Current.Changed -= OnStateChanged;
        base.OnNavigatedFrom(e);
    }

    private void OnStateChanged()
    {
        RefreshList();
        if (_slot >= 0 && !_dirty) LoadDraft(_slot);
        RenderEditor();
        RefreshBindings();
    }

    private void RefreshList()
    {
        var st = AppState.Current;
        var acts = st.Snap.MacroActions;
        var en = st.Snap.MacroEn;
        int total = Math.Max(acts.Count, st.Catalog.Macros);

        _visible.Clear();
        var items = new List<string>();
        for (int i = 0; i < total; i++)
        {
            int n = i < acts.Count && acts[i] != null ? acts[i].Count : 0;
            bool on = (i < en.Count && en[i] != 0) || n > 0;
            if (on)
            {
                _visible.Add(i);
                items.Add($"宏 {i + 1}   ·   {n} 步");
            }
        }
        if (_slot >= 0 && !_visible.Contains(_slot))
        {
            _visible.Insert(0, _slot);
            items.Insert(0, $"宏 {_slot + 1}   ·   新建");
        }

        _sync = true;
        MacroList.ItemsSource = items;
        EmptyHint.Visibility = items.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        if (_slot >= 0)
        {
            int idx = _visible.IndexOf(_slot);
            if (MacroList.SelectedIndex != idx) MacroList.SelectedIndex = idx;
        }
        _sync = false;
    }

    private void LoadDraft(int slot)
    {
        var acts = AppState.Current.Snap.MacroActions;
        _draft = new List<MacroActionDto>();
        if (slot >= 0 && slot < acts.Count && acts[slot] != null)
        {
            foreach (var a in acts[slot])
            {
                _draft.Add(new MacroActionDto { Code = a.Code, Down = a.Down, Delay = a.Delay });
            }
        }
    }

    private void RenderEditor()
    {
        var st = AppState.Current;
        EditorTitle.Text = _slot < 0 ? "宏编辑" : $"宏 {_slot + 1}";
        EditorSub.Text = _slot < 0
            ? "从左侧选择或新建一个宏"
            : $"{_draft.Count} 步 · {(_dirty ? "未写入" : "与键盘同步")}";

        var lines = new List<string>();
        for (int i = 0; i < _draft.Count; i++)
        {
            var a = _draft[i];
            lines.Add($"{i + 1,2}.  {(a.Down ? "按下" : "抬起")}   {st.CodeName(a.Code)}   ·   延迟 {a.Delay} ms");
        }
        ActionList.ItemsSource = lines;
    }

    private void RefreshBindings()
    {
        var st = AppState.Current;
        var list = st.Snap.Binding;
        var lines = new List<string>();
        for (int i = 0; i < list.Count; i++)
        {
            var b = list[i];
            if (b.Repeat == 0 && b.Key == 0 && b.MacroId == 0) continue;
            string stop = b.Stop < StopNames.Length ? StopNames[b.Stop] : "—";
            lines.Add($"{st.KeyCap(b.Key)}   ·   层 {b.Layer + 1}   ·   {stop}   ·   重复 {b.Repeat} 次   ·   宏 {b.MacroId + 1}");
        }
        if (lines.Count == 0) lines.Add("还没有绑定任何宏");
        BindList.ItemsSource = lines;
    }

    private void MacroList_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_sync) return;
        int idx = MacroList.SelectedIndex;
        if (idx < 0 || idx >= _visible.Count) return;
        int slot = _visible[idx];
        if (slot != _slot)
        {
            _slot = slot;
            _dirty = false;
            LoadDraft(_slot);
            RenderEditor();
        }
    }

    private void NewMacro_Click(object sender, RoutedEventArgs e)
    {
        var st = AppState.Current;
        var acts = st.Snap.MacroActions;
        var en = st.Snap.MacroEn;
        int total = Math.Max(acts.Count, st.Catalog.Macros);
        for (int i = 0; i < total; i++)
        {
            int n = i < acts.Count && acts[i] != null ? acts[i].Count : 0;
            bool on = (i < en.Count && en[i] != 0) || n > 0;
            if (!on)
            {
                _slot = i;
                _draft = new List<MacroActionDto>();
                _dirty = true;
                RefreshList();
                RenderEditor();
                return;
            }
        }
    }

    private bool TryDelay(out ushort delay)
    {
        delay = 10;
        if (int.TryParse(DelayBox.Text.Trim(), out int d))
        {
            delay = (ushort)Math.Clamp(d, 0, 5000);
            return true;
        }
        return false;
    }

    private void AddAction(bool down)
    {
        if (_slot < 0 || CodeCombo.SelectedItem is not CodeDto code) return;
        if (!TryDelay(out ushort delay)) return;
        _draft.Add(new MacroActionDto { Code = code.Code, Down = down, Delay = delay });
        _dirty = true;
        RenderEditor();
    }

    private void AddDown_Click(object sender, RoutedEventArgs e) => AddAction(true);
    private void AddUp_Click(object sender, RoutedEventArgs e) => AddAction(false);

    private void RemoveLast_Click(object sender, RoutedEventArgs e)
    {
        if (_draft.Count == 0) return;
        _draft.RemoveAt(_draft.Count - 1);
        _dirty = true;
        RenderEditor();
    }

    private void Clear_Click(object sender, RoutedEventArgs e)
    {
        if (_slot < 0) return;
        _draft.Clear();
        _dirty = true;
        RenderEditor();
    }

    private void Write_Click(object sender, RoutedEventArgs e)
    {
        if (_slot < 0) return;
        var payload = new Dictionary<string, object>
        {
            ["t"] = "SetMacro",
            ["slot"] = _slot,
            ["actions"] = _draft.Select(a => new Dictionary<string, object>
            {
                ["code"] = a.Code,
                ["down"] = a.Down,
                ["delay"] = a.Delay,
            }).ToList(),
        };
        AppState.Current.Send(JsonSerializer.Serialize(payload));
        _dirty = false;
        RenderEditor();
    }

    // ---------------------------------------------------------------- 绑定到按键

    private void BindKey_Changed(object sender, SelectionChangedEventArgs e)
    {
        if (_sync) return;
        int i = BindKeyCombo.SelectedIndex;
        _bindKey = i >= 0 && i < _keyIndexes.Count ? _keyIndexes[i] : -1;
    }

    private void BindLayer_Changed(object sender, SelectionChangedEventArgs e)
    {
        if (_sync) return;
        _bindLayer = Math.Clamp(BindLayerCombo.SelectedIndex, 0, 5);
    }

    private void BindStop_Changed(object sender, SelectionChangedEventArgs e)
    {
        if (_sync) return;
        _bindStop = Math.Clamp(BindStopCombo.SelectedIndex, 0, 2);
    }

    private void Bind_Click(object sender, RoutedEventArgs e)
    {
        var st = AppState.Current;
        if (_slot < 0)
        {
            BindHint.Text = "请先在左侧选择或新建一个宏";
            return;
        }
        if (_bindKey < 0)
        {
            BindHint.Text = "请先选择目标键";
            return;
        }
        int repeat = 1;
        if (int.TryParse(BindRepeatBox.Text.Trim(), out int r)) repeat = Math.Clamp(r, 1, 1000);
        BindRepeatBox.Text = repeat.ToString();

        var list = st.Snap.Binding;
        int exist = -1;
        int free = -1;
        for (int i = 0; i < list.Count; i++)
        {
            if (list[i].Key == _bindKey && list[i].Layer == _bindLayer) { exist = i; break; }
        }
        if (exist < 0)
        {
            for (int i = 0; i < list.Count; i++)
            {
                if (list[i].MacroId == 0 && list[i].Key == 0 && list[i].Repeat == 0) { free = i; break; }
            }
        }
        int slot = exist >= 0 ? exist : free;
        if (slot < 0)
        {
            BindHint.Text = "宏绑定槽位已满（40 个）";
            return;
        }

        var binding = new Dictionary<string, object>
        {
            ["key"] = _bindKey,
            ["layer"] = _bindLayer,
            ["stop"] = _bindStop,
            ["macroId"] = _slot,
            ["repeat"] = repeat,
        };
        var payload = new Dictionary<string, object>
        {
            ["t"] = "SetBinding",
            ["slot"] = slot,
            ["binding"] = binding,
        };
        st.Send(JsonSerializer.Serialize(payload));
        BindHint.Text = $"已写入：{st.KeyCap(_bindKey)} · 层 {_bindLayer + 1} → 宏 {_slot + 1}";
    }
}
