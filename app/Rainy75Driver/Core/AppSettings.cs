using System;
using System.Diagnostics;
using System.IO;
using System.Text.Json;
using System.Text.Json.Serialization;
using Microsoft.Win32;

namespace Rainy75Driver.Core;

/// <summary>软件设置（持久化到 %LOCALAPPDATA%\Rainy75Driver\settings.json）。</summary>
public sealed class AppSettings
{
    public static AppSettings Current { get; } = new();

    private static readonly JsonSerializerOptions Opts = new() { WriteIndented = true };

    private const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string RunValue = "Rainy75Driver";

    [JsonPropertyName("theme")] public int Theme { get; set; }
    [JsonPropertyName("autostart")] public bool Autostart { get; set; }
    [JsonPropertyName("startMinimized")] public bool StartMinimized { get; set; }
    [JsonPropertyName("closeToTray")] public bool CloseToTray { get; set; }
    [JsonPropertyName("rememberWindow")] public bool RememberWindow { get; set; } = true;
    [JsonPropertyName("lastPage")] public int LastPage { get; set; }
    [JsonPropertyName("windowW")] public int WindowW { get; set; } = 1440;
    [JsonPropertyName("windowH")] public int WindowH { get; set; } = 960;

    public static string ConfigDir =>
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Rainy75Driver");

    private static string ConfigPath => Path.Combine(ConfigDir, "settings.json");

    public static AppSettings Load()
    {
        try
        {
            if (File.Exists(ConfigPath))
            {
                var s = JsonSerializer.Deserialize<AppSettings>(File.ReadAllText(ConfigPath), Opts);
                if (s != null)
                {
                    Current.CopyFrom(s);
                    return Current;
                }
            }
        }
        catch (Exception ex) { Debug.WriteLine($"[settings] {ex}"); }
        return Current;
    }

    private void CopyFrom(AppSettings s)
    {
        Theme = s.Theme;
        Autostart = s.Autostart;
        StartMinimized = s.StartMinimized;
        CloseToTray = s.CloseToTray;
        RememberWindow = s.RememberWindow;
        LastPage = s.LastPage;
        WindowW = s.WindowW;
        WindowH = s.WindowH;
    }

    public void Save()
    {
        try
        {
            Directory.CreateDirectory(ConfigDir);
            File.WriteAllText(ConfigPath, JsonSerializer.Serialize(this, Opts));
        }
        catch (Exception ex) { Debug.WriteLine($"[settings] {ex}"); }
    }

    /// <summary>写入/移除当前用户开机自启项。</summary>
    public void ApplyAutostart()
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(RunKey, writable: true);
            if (key == null) return;
            if (Autostart)
            {
                string? exe = Environment.ProcessPath;
                if (!string.IsNullOrEmpty(exe)) key.SetValue(RunValue, $"\"{exe}\"");
            }
            else
            {
                key.DeleteValue(RunValue, throwOnMissingValue: false);
            }
        }
        catch (Exception ex) { Debug.WriteLine($"[autostart] {ex}"); }
    }

    /// <summary>在资源管理器中打开配置目录。</summary>
    public void OpenConfigDir()
    {
        try
        {
            Directory.CreateDirectory(ConfigDir);
            Process.Start(new ProcessStartInfo { FileName = ConfigDir, UseShellExecute = true });
        }
        catch (Exception ex) { Debug.WriteLine($"[open dir] {ex}"); }
    }
}
