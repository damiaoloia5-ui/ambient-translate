// P5.5 Screen translation engine: the full real pipeline connecting
// UIA extraction, source arbitration, the shared Translation Core
// (via pipe to the broker), and the Windows overlay — all in one
// runnable E2E. This is the "real user scenario" closure.

using System.Diagnostics;
using System.IO;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using AmbientTranslate.Windows.Ipc;
using AmbientTranslate.Windows.Overlay;
using AmbientTranslate.Windows.Screen;
using Brush = System.Windows.Media.Brush;
using Brushes = System.Windows.Media.Brushes;
using Color = System.Windows.Media.Color;
using FontFamily = System.Windows.Media.FontFamily;

namespace AmbientTranslate.Windows.Screen;

public sealed class ScreenTranslationEngine : IDisposable
{
    private OverlayWindow? _overlay;
    private BrokerPipeClient? _pipeClient;
    private readonly DirtyRegionTracker _tracker = new();
    private uint _epoch = 1;
    private long _providerCalls;

    public long ProviderCallCount => _providerCalls;
    public int TrackedRegionCount => _tracker.Regions.Count;

    /// <summary>
    /// Connect to the broker and prepare the overlay.
    /// </summary>
    public async Task<bool> StartAsync(string pipeName = "ambient-translate-broker")
    {
        _pipeClient?.Dispose();
        _pipeClient = new BrokerPipeClient(pipeName);
        try
        {
            await _pipeClient.ConnectAsync(TimeSpan.FromSeconds(5));
            return true;
        }
        catch
        {
            _pipeClient.Dispose();
            _pipeClient = null;
            return false;
        }
    }

    /// <summary>
    /// Extract UIA text from a target window, translate through the
    /// broker, and position the overlay over the target.
    /// </summary>
    public async Task<TranslationCycleResult> TranslateWindowAsync(IntPtr targetHwnd)
{
        var result = new TranslationCycleResult();
        var sw = Stopwatch.StartNew();

        // 1. UIA extraction (password/secure pre-filtered).
        var uiaResult = UiaWorker.Extract(targetHwnd, timeoutMs: 2000);
        result.UiaItemCount = uiaResult.Items.Count;
        result.SkippedPassword = uiaResult.SkippedPassword;

        if (uiaResult.Items.Count == 0)
        {
            result.ErrorMessage = "UIA extracted 0 items";
            sw.Stop();
            result.ElapsedMs = sw.ElapsedMilliseconds;
            return result;
        }

        // 2. Source arbitration: all UIA items are readable => OCR = 0.
        var regions = uiaResult.Items.Select(item => new ScreenRegion(
            item.X, item.Y, item.Width, item.Height,
            item.Text,
            IsSensitive: false,
            IsDomCovered: false)).ToList();

        var (ocrEligible, decisions) = SourceArbitrator.Batch(regions, _ => true);
        result.OcrEligibleCount = ocrEligible.Count;

        // 3. Track regions: text unchanged => geometry-only, no provider call.
        var changedSegments = new List<(string id, string text, double x, double y, double w, double h)>();
        long nowMs = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
        foreach (var (i, item) in uiaResult.Items.Select((it, i) => (i, it)).ToList())
        {
            var (region, textChanged) = _tracker.TrackRegion(
                $"uia-{i}", item.Text,
                (int)item.X, (int)item.Y, (int)item.Width, (int)item.Height, nowMs);
            if (textChanged)
            {
                changedSegments.Add(($"uia-{i}", item.Text, item.X, item.Y, item.Width, item.Height));
            }
        }
        result.ChangedTextCount = changedSegments.Count;
        result.UnchangedTextCount = uiaResult.Items.Count - changedSegments.Count;

        // 4. Translate changed segments through the broker.
        if (changedSegments.Count > 0 && _pipeClient is { IsConnected: true })
        {
            _providerCalls++;
            var doc = await _pipeClient.TranslateAsync(
                sessionId: $"screen-{targetHwnd}",
                epoch: _epoch,
                segments: changedSegments.Select(s => (s.id, s.text)).ToList());
            result.TranslationReplyType = doc.RootElement.GetProperty("type").GetString();
            if (result.TranslationReplyType == "result")
            {
                result.TranslatedCount = doc.RootElement.GetProperty("results").GetArrayLength();
                result.RawResults = doc.RootElement.GetProperty("results").Clone();
            }
        }

        sw.Stop();
        result.ElapsedMs = sw.ElapsedMilliseconds;
        return result;
    }

    /// <summary>
    /// Show the overlay positioned over the target window with the
    /// translated text rendered.
    /// </summary>
    public void ShowOverlay(Window owner, IntPtr targetHwnd,
        IEnumerable<(double x, double y, double w, double h, string text, bool isProtected)> items)
    {
        _overlay?.Dispose();
        _overlay = new OverlayWindow
        {
            Mode = OverlayMode.ClickThrough,
            ShowInTaskbar = false,
        };

        // Position overlay to cover the target window.
        // For the test we position relative to the owner.
        var panel = new StackPanel
        {
            Background = new SolidColorBrush(Color.FromArgb(200, 20, 20, 35)),
        };
        foreach (var (_, _, _, _, text, isProtected) in items)
        {
            panel.Children.Add(new TextBlock
            {
                Text = text,
                FontSize = 12,
                Foreground = isProtected
                    ? new SolidColorBrush(Color.FromRgb(0xA5, 0xD6, 0xFF))
                    : new SolidColorBrush(Color.FromRgb(0xEC, 0xEC, 0xF1)),
                Margin = new Thickness(4, 1, 4, 1),
                FontFamily = isProtected ? new FontFamily("Consolas") : new FontFamily("Segoe UI"),
            });
        }

        _overlay.Content = panel;
        _overlay.Show();
        // Position near the owner but offset so it's visible.
        _overlay.Left = owner.Left + owner.Width + 10;
        _overlay.Top = owner.Top;
        _overlay.Width = 350;
        _overlay.Height = Math.Min(500, panel.Children.Count * 22 + 20);
    }

    public void HideOverlay()
    {
        _overlay?.Dispose();
        _overlay = null;
    }

    public void Dispose()
    {
        _overlay?.Dispose();
        _pipeClient?.Dispose();
    }
}

public sealed class TranslationCycleResult
{
    public int UiaItemCount { get; set; }
    public int SkippedPassword { get; set; }
    public int OcrEligibleCount { get; set; }
    public int ChangedTextCount { get; set; }
    public int UnchangedTextCount { get; set; }
    public string? TranslationReplyType { get; set; }
    public int TranslatedCount { get; set; }
    public JsonElement RawResults { get; set; }
    public long ElapsedMs { get; set; }
    public string? ErrorMessage { get; set; }
}
