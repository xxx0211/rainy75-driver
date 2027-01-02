using System;
using System.Collections.Generic;
using System.Text.Json;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;
using Microsoft.UI.Xaml.Shapes;
using Rainy75Driver.Core;
using Rainy75Driver.Ui;
using Windows.Storage;
using Windows.Storage.Pickers;
using Windows.Storage.Streams;

namespace Rainy75Driver.Views;

/// <summary>工坊：模块位识别、7×7 点阵屏、IPS 液晶彩屏素材管理。</summary>
public sealed partial class WorkshopPage : Page
{
    private const int MatrixCells = 49;
    private readonly List<Ellipse> _dots = new();
    private bool _sync;

    public WorkshopPage()
    {
        InitializeComponent();
        BuildMatrixDots();
        MatrixModeCombo.ItemsSource = AppState.Current.Catalog.MatrixModes;
    }

    private void BuildMatrixDots()
    {
        MatrixCanvas.Children.Clear();
        _dots.Clear();
        for (int i = 0; i < MatrixCells; i++)
        {
            int col = i % 7;
            int row = i / 7;
            var dot = new Ellipse { Width = 22, Height = 22, Fill = UiUtil.Solid(0x3F, 0x53, 0x74, 0x55) };
            Canvas.SetLeft(dot, col * 29);
            Canvas.SetTop(dot, row * 29);
            MatrixCanvas.Children.Add(dot);
            _dots.Add(dot);
        }
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        AppState.Current.Changed += OnStateChanged;
        AppState.Current.IpsProgress += OnIpsProgress;
        AppState.Current.Ensure(16);
        RefreshUi();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        AppState.Current.Changed -= OnStateChanged;
        AppState.Current.IpsProgress -= OnIpsProgress;
        base.OnNavigatedFrom(e);
    }

    private void OnStateChanged() => RefreshUi();

    private void OnIpsProgress(int percent, int phase)
    {
        string label = phase == 0 ? "上传中" : phase == 1 ? "校验中" : "读取目录";
        IpsProgressText.Text = $"{label} {percent}%";
    }

    private void RefreshUi()
    {
        var st = AppState.Current;
        var snap = st.Snap;
        _sync = true;
        try
        {
            // 模块位
            if (!st.Connected)
            {
                ModuleTitle.Text = "未连接设备";
                ModuleDesc.Text = "连接键盘后读取模块位";
            }
            else
            {
                switch (snap.ModuleType)
                {
                    case 1:
                        ModuleTitle.Text = "液晶彩屏";
                        string ver = snap.IpsVersion.HasValue ? $"v{snap.IpsVersion.Value / 100}.{snap.IpsVersion.Value % 100:00}" : "固件版本未确认";
                        ModuleDesc.Text = $"320 × 172 彩色液晶屏 · {ver}";
                        break;
                    case 2:
                        ModuleTitle.Text = "旋钮 + 点阵屏";
                        ModuleDesc.Text = "7×7 点阵屏与旋钮 · 49 灯位";
                        break;
                    case 0:
                        ModuleTitle.Text = "单旋钮";
                        ModuleDesc.Text = "无屏幕旋钮模块";
                        break;
                    case null:
                        ModuleTitle.Text = "未读取模块";
                        ModuleDesc.Text = "设备未返回模块类型";
                        break;
                    default:
                        ModuleTitle.Text = "未知模块";
                        ModuleDesc.Text = $"模块类型 {snap.ModuleType}";
                        break;
                }
            }

            // 点阵屏
            var cfg = snap.MatrixCfg;
            bool enabled = cfg.Count > 0 && cfg[0] != 0;
            byte mode = cfg.Count > 1 ? cfg[1] : (byte)1;
            byte h = cfg.Count > 2 ? cfg[2] : (byte)0;
            byte s = cfg.Count > 3 ? cfg[3] : (byte)255;
            byte v = cfg.Count > 4 ? cfg[4] : (byte)200;
            byte speed = cfg.Count > 5 ? cfg[5] : (byte)120;

            MatrixToggle.IsChecked = enabled;
            int modeIdx = 0;
            var modes = st.Catalog.MatrixModes;
            for (int i = 0; i < modes.Count; i++) if (modes[i].Value == mode) { modeIdx = i; break; }
            MatrixModeCombo.SelectedIndex = modes.Count > 0 ? modeIdx : -1;
            MxHSlider.Value = h;
            MxSSlider.Value = s;
            MxVSlider.Value = Math.Min((int)v, 240);
            MxSpdSlider.Value = speed;
            MxHVal.Text = $"{h}";
            MxSVal.Text = $"{s}";
            MxVVal.Text = $"{Math.Round(v / 240.0 * 100)}%";
            MxSpdVal.Text = $"{speed}";

            // 点阵颜色
            var rgb = snap.MatrixRgb;
            for (int i = 0; i < _dots.Count; i++)
            {
                if (i < rgb.Count && rgb[i].Count >= 3)
                {
                    var c = rgb[i];
                    bool lit = c[0] != 0 || c[1] != 0 || c[2] != 0;
                    _dots[i].Fill = lit ? UiUtil.Solid(c[0], c[1], c[2]) : UiUtil.Solid(0x3F, 0x53, 0x74, 0x40);
                }
            }

            // 液晶彩屏
            IpsVersionText.Text = snap.IpsVersion.HasValue
                ? $"固件 v{snap.IpsVersion.Value / 100}.{snap.IpsVersion.Value % 100:00}"
                : "—";
            var lines = new List<string>();
            if (snap.IpsFiles == null)
            {
                lines.Add("尚未读取目录，点击「刷新」读取");
            }
            else if (snap.IpsFiles.Count == 0)
            {
                lines.Add("屏幕内没有壁纸文件");
            }
            else
            {
                foreach (var f in snap.IpsFiles)
                {
                    string slot = f.Slot.HasValue ? $"S{f.Slot + 1}" : "S?";
                    lines.Add($"{slot}  ·  {f.Name}  ·  {f.Size / 1024} KB");
                }
            }
            IpsList.ItemsSource = lines;
        }
        finally
        {
            _sync = false;
        }
    }

    private void ApplyMatrix()
    {
        var st = AppState.Current;
        var cfg = new byte[8];
        var cur = st.Snap.MatrixCfg;
        for (int i = 0; i < 8 && i < cur.Count; i++) cfg[i] = cur[i];
        cfg[0] = (byte)(MatrixToggle.IsChecked == true ? 1 : 0);
        if (MatrixModeCombo.SelectedItem is Core.Models.NamedValueDto mv) cfg[1] = mv.Value;
        cfg[2] = (byte)Math.Clamp((int)Math.Round(MxHSlider.Value), 0, 255);
        cfg[3] = (byte)Math.Clamp((int)Math.Round(MxSSlider.Value), 0, 255);
        cfg[4] = (byte)Math.Clamp((int)Math.Round(MxVSlider.Value), 0, 240);
        cfg[5] = (byte)Math.Clamp((int)Math.Round(MxSpdSlider.Value), 0, 255);
        var payload = new Dictionary<string, object> { ["t"] = "SetMatrixEffect", ["cfg"] = cfg };
        st.Send(JsonSerializer.Serialize(payload));
    }

    private void MatrixToggle_Click(object sender, RoutedEventArgs e)
    {
        if (_sync) return;
        ApplyMatrix();
    }

    private void MatrixMode_Changed(object sender, SelectionChangedEventArgs e)
    {
        if (_sync) return;
        ApplyMatrix();
    }

    private void Matrix_Changed(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        if (_sync) return;
        MxHVal.Text = $"{Math.Round(MxHSlider.Value)}";
        MxSVal.Text = $"{Math.Round(MxSSlider.Value)}";
        MxVVal.Text = $"{Math.Round(MxVSlider.Value / 240.0 * 100)}%";
        MxSpdVal.Text = $"{Math.Round(MxSpdSlider.Value)}";
        ApplyMatrix();
    }

    private void MatrixWrite_Click(object sender, RoutedEventArgs e) => ApplyMatrix();

    private void RefreshWorkshop_Click(object sender, RoutedEventArgs e)
    {
        AppState.Current.Ensure(16);
    }

    private int SelectedSlot => Math.Clamp(SlotCombo.SelectedIndex + 1, 1, 4);

    private void DeleteSlot_Click(object sender, RoutedEventArgs e)
    {
        AppState.Current.Send($"{{\"t\":\"IpsDelete\",\"slot\":{SelectedSlot}}}");
    }

    private async void Upload_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            var picker = new FileOpenPicker();
            if (MainWindow.Instance != null)
            {
                var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(MainWindow.Instance);
                WinRT.Interop.InitializeWithWindow.Initialize(picker, hwnd);
            }
            picker.FileTypeFilter.Add(".bin");
            picker.FileTypeFilter.Add(".gif");
            picker.FileTypeFilter.Add(".png");
            picker.FileTypeFilter.Add(".jpg");
            StorageFile? file = await picker.PickSingleFileAsync();
            if (file == null) return;

            byte[] data;
            using (IRandomAccessStream stream = await file.OpenAsync(FileAccessMode.Read))
            {
                uint size = (uint)stream.Size;
                if (size == 0) return;
                var reader = new DataReader(stream.GetInputStreamAt(0));
                await reader.LoadAsync(size);
                data = new byte[size];
                reader.ReadBytes(data);
                reader.Dispose();
            }
            string ext = System.IO.Path.GetExtension(file.Name).TrimStart('.');
            var payload = new Dictionary<string, object>
            {
                ["t"] = "IpsUpload",
                ["slot"] = SelectedSlot,
                ["ext"] = ext,
                ["dataBase64"] = Convert.ToBase64String(data),
                ["allowReclaim"] = true,
            };
            IpsProgressText.Text = "正在上传…";
            AppState.Current.Send(JsonSerializer.Serialize(payload));
        }
        catch (Exception ex)
        {
            IpsProgressText.Text = $"上传失败：{ex.Message}";
        }
    }
}
