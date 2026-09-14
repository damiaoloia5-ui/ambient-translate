using Color = System.Windows.Media.Color;
using Brush = System.Windows.Media.Brush;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace AmbientTranslate.Windows;

public partial class ShellWindow : Window
{
    private bool _translateOn;
    private bool _subtitleOn;

    private static readonly string RepoRoot = FindRepoRoot();

    public ShellWindow()
    {
        InitializeComponent();
        UpdateStatus();
    }

    private static string FindRepoRoot()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "Cargo.toml")))
        {
            dir = dir.Parent;
        }
        return dir?.FullName ?? AppContext.BaseDirectory;
    }

    private void UpdateStatus()
    {
        var modelDir = Path.Combine(RepoRoot, "runtime-data", "models", "opus-mt-en-zh-ct2");
        var modelPresent = File.Exists(Path.Combine(modelDir, "model.bin"));
        StatusDot.Fill = modelPresent
            ? new SolidColorBrush(Color.FromRgb(0x34, 0xD3, 0x99))
            : new SolidColorBrush(Color.FromRgb(0x66, 0x66, 0x80));
        StatusText.Text = modelPresent ? "本地模型就绪 (opus-mt-en-zh int8)" : "本地模型未检测";
    }

    private void NavList_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (PageHost is null)
        {
            return;
        }
        var tag = (NavList.SelectedItem as ListBoxItem)?.Tag as string ?? "home";
        PageHost.Content = BuildPage(tag);
    }

    private static object BuildPage(string tag) => tag switch
    {
        "home" => Page("主页", "翻译总开关、当前 Profile 与最近活动。\n\n- Web 翻译：通过浏览器扩展连接本地 broker\n- 屏幕翻译：P5 提供（UIA 优先）\n- 实时字幕：P6 提供"),
        "web" => Page("Web 翻译", "Chrome/Edge 扩展状态与站点开关。\n\n扩展通过 Native Messaging 连接本进程的 broker；未安装扩展时显示安装指引。"),
        "screen" => Page("屏幕翻译", "全局屏幕翻译（P5）。\n\n结构化文本优先：浏览器 DOM > UI Automation > OCR 兜底；敏感窗口永不采集。"),
        "subtitle" => Page("实时字幕", "实时字幕（P6）。\n\n选择合法系统音源，本地流式 ASR + 快速翻译，可修订字幕覆盖层。"),
        "history" => Page("历史", "翻译历史（默认关闭；opt-in 后记录，可随时清除）。"),
        "glossary" => Page("术语表", "三级术语（用户 > 领域 > 全局）；导入导出、冲突预览。"),
        "models" => new AmbientTranslate.Windows.Panels.ModelsPanel(),
        "settings" => new AmbientTranslate.Windows.Panels.SettingsPanel(),
        "diagnostics" => new AmbientTranslate.Windows.Panels.DiagnosticsPanel(),
        _ => Page("主页", string.Empty),
    };

    private static object Page(string title, string body) => new StackPanel
    {
        Margin = new Thickness(8),
        Children =
        {
            new TextBlock
            {
                Text = title,
                FontSize = 22,
                FontWeight = FontWeights.SemiBold,
                Foreground = (Brush)System.Windows.Application.Current.Resources["TextPrimary"],
            },
            new TextBlock
            {
                Text = body,
                FontSize = 13,
                Margin = new Thickness(0, 12, 0, 0),
                Foreground = (Brush)System.Windows.Application.Current.Resources["TextSecondary"],
            },
        },
    };

    private void ToggleTranslate_Click(object sender, RoutedEventArgs e)
    {
        _translateOn = !_translateOn;
        ToggleTranslate.Content = _translateOn ? "翻译 ●开" : "翻译 开/关";
    }

    private void ToggleSubtitle_Click(object sender, RoutedEventArgs e)
    {
        _subtitleOn = !_subtitleOn;
        ToggleSubtitle.Content = _subtitleOn ? "字幕 ●开" : "字幕 开/关";
    }
}
