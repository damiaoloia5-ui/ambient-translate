using System.IO;
using System.Windows;
using System.Windows.Controls;
using AmbientTranslate.Windows.Subtitle;
using Application = System.Windows.Application;
using Brush = System.Windows.Media.Brush;
using Color = System.Windows.Media.Color;
using Orientation = System.Windows.Controls.Orientation;
using SolidColorBrush = System.Windows.Media.SolidColorBrush;

namespace AmbientTranslate.Windows;

public partial class ShellWindow : Window
{
    private readonly SubtitleViewModel _subtitleVm = new();

    public ShellWindow()
    {
        InitializeComponent();
        _subtitleVm.PropertyChanged += (_, e) => Dispatcher.InvokeAsync(() =>
        {
            if (e.PropertyName is nameof(SubtitleViewModel.StateText)
                or nameof(SubtitleViewModel.ButtonText)
                or nameof(SubtitleViewModel.ErrorText))
            {
                SyncSubtitleUi();
            }
        });
        Loaded += (_, _) =>
        {
            _subtitleVm.RefreshModelStatus();
            ModelStatus.Text = _subtitleVm.ModelStatus;
            SyncSubtitleUi();
        };
        Closed += (_, _) => _subtitleVm.Dispose(); // subtitle stops; shared translation service keeps running
    }

    private void SyncSubtitleUi()
    {
        ToggleSubtitle.Content = _subtitleVm.ButtonText;
        StatusText.Text = _subtitleVm.HasError ? _subtitleVm.ErrorText : _subtitleVm.StateText;
        StatusDot.Fill = _subtitleVm.State switch
        {
            SubtitleViewModel.UiState.Listening => new SolidColorBrush(Color.FromRgb(0x34, 0xD3, 0x99)),
            SubtitleViewModel.UiState.Error => new SolidColorBrush(Color.FromRgb(0xF8, 0x71, 0x71)),
            SubtitleViewModel.UiState.Initializing => new SolidColorBrush(Color.FromRgb(0xFB, 0xBF, 0x24)),
            _ => new SolidColorBrush(Color.FromRgb(0x66, 0x66, 0x80)),
        };
    }

    private void ToggleSubtitle_Click(object sender, RoutedEventArgs e)
        => _subtitleVm.StartStopCommand.Execute(null);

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
        "models" => new AmbientTranslate.Windows.Panels.ModelsPanel(),
        "settings" => new AmbientTranslate.Windows.Panels.SettingsPanel(),
        "web" => Page("网页翻译",
            "在 Chrome / Edge 安装 Ambient Translate 扩展后，网页会自动连接本地翻译服务。\n\n扩展安装包位于安装目录的 extensions 文件夹中。"),
        _ => BuildHomePage(),
    };

    private static object BuildHomePage()
    {
        var stack = new StackPanel { Margin = new Thickness(0, 12, 0, 0) };
        stack.Children.Add(new TextBlock
        {
            Text = "实时字幕",
            FontSize = 22,
            FontWeight = FontWeights.SemiBold,
            Foreground = (Brush)Application.Current.Resources["TextPrimary"],
        });
        stack.Children.Add(new TextBlock
        {
            Text = "播放英文视频或音频，然后点击右上角的“开始字幕”。\n字幕会以中文显示在屏幕下方。",
            FontSize = 14,
            Margin = new Thickness(0, 10, 0, 18),
            Foreground = (Brush)Application.Current.Resources["TextSecondary"],
            LineHeight = 24,
        });

        var langs = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 0, 0, 12) };
        langs.Children.Add(new TextBlock
        {
            Text = "源语言：English　　目标语言：简体中文",
            FontSize = 13,
            Foreground = (Brush)Application.Current.Resources["TextSecondary"],
        });
        stack.Children.Add(langs);

        stack.Children.Add(new TextBlock
        {
            Text = "所有翻译和语音识别都在本机完成，不上传任何音频或文本。",
            FontSize = 12,
            Foreground = (Brush)Application.Current.Resources["TextSecondary"],
            Margin = new Thickness(0, 4, 0, 0),
        });
        return stack;
    }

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
                Foreground = (Brush)Application.Current.Resources["TextPrimary"],
            },
            new TextBlock
            {
                Text = body,
                FontSize = 13,
                Margin = new Thickness(0, 12, 0, 0),
                Foreground = (Brush)Application.Current.Resources["TextSecondary"],
            },
        },
    };
}
