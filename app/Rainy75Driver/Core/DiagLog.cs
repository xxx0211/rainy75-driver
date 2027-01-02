using System;
using System.IO;
using System.Text;

namespace Rainy75Driver.Core;

/// <summary>
/// 轻量诊断日志：记录启动步骤与未处理异常，写入 %LOCALAPPDATA%\Rainy75Driver\crash.log。
/// 程序在启动阶段异常退出时，用户可把该文件发回定位问题。
/// </summary>
public static class DiagLog
{
    private static readonly object Gate = new();

    public static string LogPath
    {
        get
        {
            try
            {
                return Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                    "Rainy75Driver", "crash.log");
            }
            catch
            {
                return Path.Combine(AppContext.BaseDirectory, "crash.log");
            }
        }
    }

    public static void Write(string tag, string text)
    {
        try
        {
            lock (Gate)
            {
                string path = LogPath;
                string? dir = Path.GetDirectoryName(path);
                if (!string.IsNullOrEmpty(dir)) Directory.CreateDirectory(dir);
                File.AppendAllText(path, $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss.fff}] {tag}: {text}\r\n", Encoding.UTF8);
            }
        }
        catch { }
    }
}
