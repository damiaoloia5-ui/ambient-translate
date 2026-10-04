using System.Windows;
using System.Windows.Controls;
using AmbientTranslate.Windows.Overlay;
using Brushes = System.Windows.Media.Brushes;
using Color = System.Windows.Media.Color;
using FontFamily = System.Windows.Media.FontFamily;
using SolidColorBrush = System.Windows.Media.SolidColorBrush;
using Thickness = System.Windows.Thickness;

namespace AmbientTranslate.Windows.Subtitle;

/// <summary>
/// Product subtitle overlay: one bottom-of-screen bar, always-on-top
/// and click-through (OverlayWindow), semi-transparent dark
/// background, Chinese-first with optional English second line, max
/// two lines, partial updates replace the SAME text blocks (no
/// flicker), CJK-safe font chain. Positioned on the primary screen
/// at 70% width; DPI-aware bounds via SystemParameters.WorkArea.
/// </summary>
public sealed class OverlaySubtitleRenderer : ISubtitleOverlay
{
    private OverlayWindow? _window;
    private TextBlock? _chinese;
    private TextBlock? _english;
    private readonly Thread _uiThread;

    public OverlaySubtitleRenderer()
    {
        // OverlayWindow is a WPF Window: own it on a dedicated UI
        // thread so the subtitle never competes with the main shell.
        _uiThread = new Thread(ShowWindow) { IsBackground = true, Name = "subtitle-overlay" };
        _uiThread.SetApartmentState(ApartmentState.STA);
        _uiThread.Start();
    }

    private void ShowWindow()
    {
        _window = new OverlayWindow
        {
            // Fixed marker title: never rendered (borderless tool
            // window) but exposed to UI Automation so the product E2E
            // and screen readers can identify THIS window precisely.
            Title = "AmbientTranslateSubtitleOverlay",
        };
        var area = SystemParameters.WorkArea;
        var width = area.Width * 0.70;
        var height = 120;
        _window.Left = area.Left + (area.Width - width) / 2;
        _window.Top = area.Bottom - height - 24;
        _window.Width = width;
        _window.Height = height;

        var grid = new Grid { Background = new SolidColorBrush(
            Color.FromArgb(170, 16, 16, 20)) };
        _chinese = new TextBlock
        {
            Foreground = Brushes.White,
            FontSize = 26,
            FontWeight = FontWeights.SemiBold,
            TextAlignment = TextAlignment.Center,
            TextWrapping = TextWrapping.NoWrap,
            TextTrimming = TextTrimming.CharacterEllipsis,
            FontFamily = new FontFamily("Microsoft YaHei UI, Microsoft YaHei, SimHei, Global User Interface"),
            Margin = new Thickness(16, 10, 16, 2),
        };
        _english = new TextBlock
        {
            Foreground = new SolidColorBrush(Color.FromRgb(0xC9, 0xD1, 0xD9)),
            FontSize = 15,
            TextAlignment = TextAlignment.Center,
            TextWrapping = TextWrapping.NoWrap,
            TextTrimming = TextTrimming.CharacterEllipsis,
            FontFamily = new FontFamily("Segoe UI, Global User Interface"),
            Margin = new Thickness(16, 0, 16, 10),
        };
        var panel = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        panel.Children.Add(_chinese);
        panel.Children.Add(_english);
        grid.Children.Add(panel);
        _window.Content = grid;
        // Create the HWND (ex-styles apply on source init) but keep
        // it INVISIBLE until real subtitle content exists — a
        // permanently-visible dark bar with no text is a nuisance
        // (user-reported: 黑色悬浮框).
        _window.Show();
        _window.Hide();
        System.Windows.Threading.Dispatcher.Run();
    }

    public void ShowLine(string chinese, string? english, bool isFinal)
    {
        RunOnUi(() =>
        {
            if (_chinese is null || _window is null) return;
            // Same-instance updates: partial/final replace content in
            // place (no window recreation -> no flicker).
            _chinese.Text = chinese;
            _chinese.Opacity = isFinal ? 1.0 : 0.92;
            _english.Text = english ?? "";
            _english.Visibility = string.IsNullOrEmpty(english)
                ? Visibility.Collapsed
                : Visibility.Visible;
            if (!_window.IsVisible)
            {
                _window.Show();
            }
        });
    }

    public void Hide()
    {
        RunOnUi(() =>
        {
            if (_chinese is null || _window is null) return;
            _chinese.Text = "";
            _english!.Text = "";
            // Empty bar = no value on screen: hide the window too.
            _window.Hide();
        });
    }

    private void RunOnUi(Action action)
    {
        var dispatcher = _window?.Dispatcher;
        if (dispatcher is null || dispatcher.HasShutdownStarted)
        {
            return;
        }
        try
        {
            dispatcher.Invoke(action);
        }
        catch
        {
            // overlay thread torn down concurrently
        }
    }

    public void Dispose()
    {
        var dispatcher = _window?.Dispatcher;
        if (dispatcher is null || dispatcher.HasShutdownStarted)
        {
            return;
        }
        try
        {
            dispatcher.InvokeShutdown();
        }
        catch { }
    }
}
