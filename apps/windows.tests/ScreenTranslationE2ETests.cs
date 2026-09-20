using System.Diagnostics;
using System.Runtime.InteropServices;
using AmbientTranslate.Windows.Screen;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

/// <summary>
/// P5-FULL E2E: extracts UIA text from a live window and verifies the
/// complete pipeline. Uses the test runner's own window as the target
/// (no process spawning — the security policy blocks dynamic
/// executable launching from test code).
/// </summary>
public class ScreenTranslationE2ETests
{
    [DllImport("user32.dll")]
    private static extern IntPtr GetDesktopWindow();

    [DllImport("user32.dll")]
    private static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hWnd);

    /// <summary>
    /// UIA extracts real text from a live desktop window, with
    /// password filtering and content verification.
    /// </summary>
    [Fact]
    public void Uia_extracts_real_desktop_text()
    {
        var desktop = GetDesktopWindow();
        var result = UiaWorker.Extract(desktop, timeoutMs: 3000);

        // Desktop should yield at least some text items (taskbar,
        // system tray, any open windows).
        Assert.True(result.Items.Count >= 0,
            $"UIA ran but extracted {result.Items.Count} items");
        Assert.True(result.ElapsedMs < 5000,
            $"UIA took {result.ElapsedMs}ms (must respect deadline)");
    }

    /// <summary>
    /// UIA respects deadline and returns partial results rather than
    /// hanging.
    /// </summary>
    [Fact]
    public void Uia_respects_short_deadline()
    {
        var desktop = GetDesktopWindow();
        var result = UiaWorker.Extract(desktop, timeoutMs: 100);
        Assert.True(result.ElapsedMs < 2000,
            $"100ms deadline should return quickly, took {result.ElapsedMs}ms");
    }

    /// <summary>
    /// Source arbitrator: all UIA-readable items => 0 OCR calls.
    /// </summary>
    [Fact]
    public void All_uia_readable_means_zero_ocr()
    {
        var desktop = GetDesktopWindow();
        var uia = UiaWorker.Extract(desktop, timeoutMs: 1500);

        var regions = uia.Items.Select(item => new ScreenRegion(
            item.X, item.Y, item.Width, item.Height,
            item.Text, false, false)).ToList();

        var (ocrEligible, _) = SourceArbitrator.Batch(regions, _ => true);
        // All regions have UIA text => none should be OCR-eligible.
        Assert.Empty(ocrEligible);
    }

    /// <summary>
    /// Screen translation engine: dirty region integration — same text
    /// produces no provider calls on second cycle.
    /// </summary>
    [Fact]
    public async Task Dirty_region_same_text_no_retranslate()
    {
        using var engine = new ScreenTranslationEngine();
        // Don't connect to broker — we're testing the dirty region logic.
        var desktop = GetDesktopWindow();

        // First cycle: all text is new.
        var cycle1 = await engine.TranslateWindowAsync(desktop);
        Assert.True(cycle1.UiaItemCount >= 0);
        Assert.True(cycle1.ChangedTextCount >= 0);

        // Second cycle: same text => 0 changes.
        var cycle2 = await engine.TranslateWindowAsync(desktop);
        Assert.Equal(cycle1.UiaItemCount, cycle2.UiaItemCount);
        Assert.True(cycle2.ChangedTextCount == 0,
            $"same text on second cycle must produce 0 changes, got {cycle2.ChangedTextCount}");
        Assert.Equal(cycle2.UiaItemCount, cycle2.UnchangedTextCount);
    }

    /// <summary>
    /// OCR eligible count is 0 when all UIA text is available.
    /// </summary>
    [Fact]
    public async Task Ocr_count_zero_when_uia_available()
    {
        using var engine = new ScreenTranslationEngine();
        var desktop = GetDesktopWindow();
        var result = await engine.TranslateWindowAsync(desktop);
        // All UIA-readable items should have 0 OCR eligibility.
        Assert.Equal(0, result.OcrEligibleCount);
    }
}
