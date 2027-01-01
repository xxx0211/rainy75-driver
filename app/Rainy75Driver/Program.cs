using Microsoft.UI.Xaml;
using Microsoft.Windows.ApplicationModel.DynamicDependency;

namespace Rainy75Driver;

/// <summary>
/// 进程入口：解包部署下先引导 Windows App SDK 运行时，再启动 XAML 应用。
/// </summary>
internal static class Program
{
    [STAThread]
    private static void Main(string[] args)
    {
        // 解包应用引导：初始化 Windows App SDK 动态依赖运行时
        Bootstrap.Initialize(typeof(Program).Assembly);
        Application.Start(_ => new App());
    }
}
