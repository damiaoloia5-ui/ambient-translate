using Brush = System.Windows.Media.Brush;
// P4.5 Models/Settings/Diagnostics minimal panels fed by broker state
// over the pipe. Diagnostics shows counters only — never source text
// (docs/04: no content in diagnostics).

using System.IO;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using AmbientTranslate.Windows.Ipc;

namespace AmbientTranslate.Windows.Panels;

public sealed class ModelsPanel : StackPanel
{
    public ModelsPanel()
    {
        Margin = new Thickness(8);
        Children.Add(new TextBlock
        {
            Text = "模型管理",
            FontSize = 22,
            FontWeight = FontWeights.SemiBold,
            Foreground = (Brush)System.Windows.Application.Current.Resources["TextPrimary"],
        });
        var info = new TextBlock
        {
            FontSize = 13,
            Margin = new Thickness(0, 12, 0, 0),
            Foreground = (Brush)System.Windows.Application.Current.Resources["TextSecondary"],
            Text = "加载中...",
        };
        Children.Add(info);
        Loaded += async (_, _) => await RefreshAsync(info);
    }

    private static async Task RefreshAsync(TextBlock info)
    {
        try
        {
            using var client = new BrokerPipeClient();
            var caps = await client.ConnectAsync(TimeSpan.FromSeconds(3));
            info.Text = $"Provider: {caps.ProviderId}\nModel: {caps.ModelRevision}\nOffline: {caps.Offline}\nWorker: {caps.WorkerState}";
        }
        catch (Exception ex)
        {
            info.Text = $"Broker 不可达: {ex.Message}\n\n当前显示本地文件系统状态。";
            var modelPath = FindModelPath();
            info.Text += $"\n\n模型目录: {modelPath}\n存在: {Directory.Exists(modelPath)}";
        }
    }

    private static string FindModelPath()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "Cargo.toml")))
        {
            dir = dir.Parent;
        }
        return dir is null ? "?" : Path.Combine(dir.FullName, "runtime-data", "models", "opus-mt-en-zh-ct2");
    }
}

public sealed class SettingsPanel : StackPanel
{
    public SettingsPanel()
    {
        Margin = new Thickness(8);
        Children.Add(new TextBlock
        {
            Text = "设置",
            FontSize = 22,
            FontWeight = FontWeights.SemiBold,
            Foreground = (Brush)System.Windows.Application.Current.Resources["TextPrimary"],
        });
        Children.Add(new TextBlock
        {
            Text = "语言对: 英语 → 简体中文\nProfile: CPU Baseline (int8)\n隐私: 本地优先，不上传\n\n完整设置面板在后续 Phase 补充。",
            FontSize = 13,
            Margin = new Thickness(0, 12, 0, 0),
            Foreground = (Brush)System.Windows.Application.Current.Resources["TextSecondary"],
        });
    }
}

public sealed class DiagnosticsPanel : StackPanel
{
    private readonly TextBlock _counters = new()
    {
        FontSize = 13,
        Foreground = (Brush)System.Windows.Application.Current.Resources["TextSecondary"],
    };

    public DiagnosticsPanel()
    {
        Margin = new Thickness(8);
        Children.Add(new TextBlock
        {
            Text = "诊断",
            FontSize = 22,
            FontWeight = FontWeights.SemiBold,
            Foreground = (Brush)System.Windows.Application.Current.Resources["TextPrimary"],
        });
        Children.Add(new TextBlock
        {
            Text = "计数器（不含任何正文内容）",
            FontSize = 12,
            Margin = new Thickness(0, 12, 0, 4),
            Foreground = (Brush)System.Windows.Application.Current.Resources["TextSecondary"],
        });
        Children.Add(_counters);
        Loaded += async (_, _) => await RefreshAsync();
    }

    private async Task RefreshAsync()
    {
        try
        {
            using var client = new BrokerPipeClient();
            await client.ConnectAsync(TimeSpan.FromSeconds(3));
            var health = await client.HealthAsync();
            var root = health.RootElement;
            _counters.Text = $"Broker: 运行中\nWorker 状态: {GetProperty(root, "workerState")}\nOK: {GetProperty(root, "ok")}";
        }
        catch (Exception ex)
        {
            _counters.Text = $"Broker: 不可达 ({ex.GetType().Name})";
        }
    }

    private static string GetProperty(JsonElement el, string name) =>
        el.TryGetProperty(name, out var v) ? v.ToString() : "N/A";
}
