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
using RadioButton = System.Windows.Controls.RadioButton;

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
    private readonly RadioButton _defaultRadio;
    private readonly RadioButton _qualityRadio;
    private readonly TextBlock _status;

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
            Text = "语言对: 英语 → 简体中文\n隐私: 本地优先，不上传",
            FontSize = 13,
            Margin = new Thickness(0, 12, 0, 0),
            Foreground = (Brush)System.Windows.Application.Current.Resources["TextSecondary"],
        });

        Children.Add(new TextBlock
        {
            Text = "翻译质量档位 (Quality Profile)",
            FontSize = 15,
            FontWeight = FontWeights.SemiBold,
            Margin = new Thickness(0, 16, 0, 6),
            Foreground = (Brush)System.Windows.Application.Current.Resources["TextPrimary"],
        });

        var settings = AmbientTranslate.Windows.Settings.AppSettings.Load();
        _defaultRadio = new RadioButton
        {
            Content = "默认 (OPUS-MT int8，交互速度)",
            GroupName = "qualityProfile",
            IsChecked = settings.QualityProfile != AmbientTranslate.Windows.Settings.AppSettings.QualityProfileValue,
            Margin = new Thickness(0, 4, 0, 2),
            FontSize = 13,
        };
        _qualityRadio = new RadioButton
        {
            Content = "高质量 (MADLAD-400-3B，速度较慢)",
            GroupName = "qualityProfile",
            IsChecked = settings.QualityProfile == AmbientTranslate.Windows.Settings.AppSettings.QualityProfileValue,
            Margin = new Thickness(0, 2, 0, 2),
            FontSize = 13,
        };
        _defaultRadio.Checked += (_, _) => Apply(AmbientTranslate.Windows.Settings.AppSettings.DefaultProfile);
        _qualityRadio.Checked += (_, _) => Apply(AmbientTranslate.Windows.Settings.AppSettings.QualityProfileValue);
        Children.Add(_defaultRadio);
        Children.Add(_qualityRadio);

        _status = new TextBlock
        {
            FontSize = 12,
            Margin = new Thickness(0, 10, 0, 0),
            TextWrapping = TextWrapping.Wrap,
            Foreground = (Brush)System.Windows.Application.Current.Resources["TextSecondary"],
        };
        Children.Add(_status);
        UpdateStatus(settings.QualityProfile);
    }

    /// <summary>Persist the selection; the broker consumes the same
    /// file via --settings-file, so this genuinely switches provider /
    /// model / tokenizer / protected-span codec on broker restart.</summary>
    private void Apply(string profile)
    {
        var settings = AmbientTranslate.Windows.Settings.AppSettings.Load();
        if (settings.QualityProfile == profile)
        {
            return;
        }
        settings.QualityProfile = profile;
        try
        {
            settings.Save();
            UpdateStatus(profile);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            _status.Text = $"保存失败: {ex.GetType().Name}";
        }
    }

    private void UpdateStatus(string profile)
    {
        var name = profile == AmbientTranslate.Windows.Settings.AppSettings.QualityProfileValue
            ? "MADLAD-400-3B (高质量)"
            : "OPUS-MT int8 (默认)";
        _status.Text =
            $"当前选择: {name}\n" +
            $"已写入 {AmbientTranslate.Windows.Settings.AppSettings.SettingsPath}\n" +
            "重启翻译服务 (broker) 后生效。";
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
