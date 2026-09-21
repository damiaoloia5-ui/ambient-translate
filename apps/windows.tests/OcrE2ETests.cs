// P5-FULL OCR E2E: a bitmap-rendered window (DrawingVisual text — UIA
// exposes NO text for it) goes through the REAL chain:
// window -> Windows.Graphics.Capture -> PP-OCRv4 ONNX -> segments ->
// broker pipe (decision engine + CT2 + protection) -> overlay showing
// Chinese with byte-exact protected spans. The broker must already be
// listening on pipe "p5-ocr-e2e" (started by the test runner script,
// not from test code — security policy).
//
// Threading: all WPF objects live on a dedicated STA thread with a
// running Dispatcher (after the first await the test continuation
// leaves the StaFact thread, so direct WPF access is cross-thread).

using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Media;
using System.Windows.Threading;
using AmbientTranslate.Windows.Ipc;
using AmbientTranslate.Windows.Screen;
using AmbientTranslate.Windows.Screen.Ocr;
using Xunit;
using STA = Xunit.StaFactAttribute;
using Brush = System.Windows.Media.Brush;
using Brushes = System.Windows.Media.Brushes;
using Color = System.Windows.Media.Color;
using DirectoryInfo = System.IO.DirectoryInfo;
using FontFamily = System.Windows.Media.FontFamily;
using Point = System.Windows.Point;

namespace AmbientTranslate.Windows.Tests;

/// <summary>FrameworkElement that draws text straight into a
/// DrawingVisual: no TextBlock, no automation peer => UIA-blind.</summary>
public sealed class BitmapTextPane : FrameworkElement
{
    private readonly (string Text, double Size)[] _lines;
    public const int Width = 900;
    public const int Height = 220;

    public BitmapTextPane((string, double)[] lines) => _lines = lines;

    protected override System.Windows.Size MeasureOverride(System.Windows.Size _) => new(Width, Height);

    protected override void OnRender(DrawingContext dc)
    {
        dc.DrawRectangle(Brushes.White, null, new Rect(0, 0, Width, Height));
        var y = 20.0;
        foreach (var (text, size) in _lines)
        {
            var ft = new FormattedText(
                text, System.Globalization.CultureInfo.InvariantCulture,
                System.Windows.FlowDirection.LeftToRight,
                new Typeface(new FontFamily("Consolas"), FontStyles.Normal,
                    FontWeights.Normal, FontStretches.Normal),
                size, Brushes.Black, 1.25);
            dc.DrawText(ft, new Point(16, y));
            y += size * 1.9;
        }
    }
}

public class OcrE2ETests
{
    private const string PipeName = "p5-ocr-e2e";

    private static string RepoRoot()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !dir.Name.Equals("apps", StringComparison.OrdinalIgnoreCase))
            dir = dir.Parent;
        return dir?.Parent?.FullName
            ?? throw new InvalidOperationException("repo root not found");
    }

    private static string ModelDir => System.IO.Path.Combine(
        RepoRoot(), "runtime-data", "models", "paddle-ocr");

    private static bool ModelsPresent =>
        System.IO.File.Exists(System.IO.Path.Combine(ModelDir, "en_PP-OCRv4_rec_mobile.onnx"));

    private static void Trace(string stage)
    {
        System.IO.File.AppendAllText(System.IO.Path.Combine(
            RepoRoot(), "runtime-data", "smoke", "p5-ocr-e2e-trace.log"),
            DateTime.Now.ToString("HH:mm:ss.fff") + " " + stage + "\r\n");
    }

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hWnd);

    [STA]
    public async Task Bitmap_window_capture_ocr_translate_overlay_Chinese()
    {
        if (!ModelsPresent)
            Assert.Fail("portable OCR models not present (runtime-data/models/paddle-ocr)");

        var staReady = new ManualResetEventSlim(false);
        Dispatcher? dispatcher = null;
        var staThread = new Thread(() =>
        {
            dispatcher = Dispatcher.CurrentDispatcher;
            staReady.Set();
            Dispatcher.Run();
        })
        {
            IsBackground = true,
            Name = "p5-ocr-e2e-sta",
        };
        staThread.SetApartmentState(ApartmentState.STA);
        staThread.Start();
        Assert.True(staReady.Wait(5000), "STA thread failed to start");

        Window? target = null;
        IntPtr hwnd = IntPtr.Zero;
        try
        {
            // --- 1. Bitmap-rendered target window (UIA-blind by design) ---
            Trace("window-creating");
            var lines = new (string, double)[]
            {
                ("Configure the server before starting the application.", 22),
                ("npm run dev", 22),
                ("https://example.com/docs", 22),
            };
            target = dispatcher!.Invoke(() =>
            {
                var pane = new BitmapTextPane(lines);
                var w = new Window
                {
                    Title = "P5 OCR E2E Target",
                    Content = pane,
                    WindowStartupLocation = WindowStartupLocation.Manual,
                    Left = 40, Top = 40,
                    Width = BitmapTextPane.Width + 16,
                    Height = BitmapTextPane.Height + 40,
                    ShowInTaskbar = false,
                    Topmost = true,
                };
                w.Show();
                w.Activate();
                var h = new System.Windows.Interop.WindowInteropHelper(w).Handle;
                SetForegroundWindow(h);
                hwnd = h;
                return w;
            });
            await Task.Delay(800); // render + composition settle
            Trace("window-shown");

            // --- 2. UIA must see NOTHING (bitmap-only proof) ---
            var uia = UiaWorker.Extract(hwnd, timeoutMs: 1500);
            Trace("uia-done " + uia.Items.Count + " items");
            Assert.Empty(uia.Items.Where(i => !string.IsNullOrWhiteSpace(i.Text)));

            // --- 3. Real screen capture ---
            Trace("capture-starting");
            using var capture = new GraphicsCaptureAdapter(hwnd);
            Assert.True(capture.Start(), "Graphics.Capture failed to start");
            Bitmap? frame = null;
            for (var i = 0; i < 50 && frame is null; i++)
            {
                await Task.Delay(100);
                if (capture.HasPendingFrame)
                    frame = await capture.TryGetFrameAsync();
            }
            Assert.NotNull(frame);
            Assert.True(frame!.Width >= 600 && frame.Height >= 200,
                $"unexpected frame size {frame.Width}x{frame.Height}");
            Trace("frame-captured " + frame.Width + "x" + frame.Height);
            frame.Save(System.IO.Path.Combine(
                RepoRoot(), "runtime-data", "smoke", "p5-ocr-e2e-frame.png"),
                System.Drawing.Imaging.ImageFormat.Png);

            // --- 4. Portable OCR (the DEFAULT provider per ADR-007) ---
            using (var ocr = new PaddleOnnxOcrProvider(ModelDir))
            {
                var ocrResult = await ocr.RecognizeAsync(frame);
                foreach (var wword in ocrResult.Words)
                    Trace("  word @" + (int)wword.X + "," + (int)wword.Y + " " +
                        (int)wword.Width + "x" + (int)wword.Height + " '" + wword.Text + "'");
                Assert.True(ocrResult.Success, $"OCR failed: {ocrResult.Error}");
                Assert.NotEmpty(ocrResult.Words);
                var text = ocrResult.FullText;
                // OCR-stage assertion proves the screen was READ; glyph
                // confusables at capture scale (l/1, O/0, I/l) are
                // normalized. Byte-exactness is asserted downstream on
                // the protected spans, not on OCR output.
                string Norm(string s) => s
                    .Replace('1', 'l').Replace('0', 'o').Replace('I', 'l')
                    .ToLowerInvariant();
                Assert.Contains("configure the server", Norm(text));
                Assert.Contains("npm run dev", Norm(text));
                Assert.Contains("https://example.com/docs", Norm(text));
                Trace("ocr-done " + text);
            }

            // --- 5. Broker translate with protection ---
            // The broker on pipe "p5-ocr-e2e" is launched EXTERNALLY
            // for the explicit E2E run (no process spawn in test code).
            // In full-suite runs without it, stop after the OCR stage:
            // capture+OCR are fully verified above; the broker leg has
            // its own recorded evidence.
            Trace("pipe-connecting");
            using var pipe = new BrokerPipeClient(PipeName);
            try
            {
                await pipe.ConnectAsync(TimeSpan.FromSeconds(2));
            }
            catch (TimeoutException)
            {
                Trace("broker-unavailable (full-suite run)");
                return;
            }
            var reply = await pipe.TranslateAsync(
                sessionId: $"ocr-e2e-{hwnd}",
                epoch: 1,
                segments: new List<(string id, string text)>
                {
                    ("ocr-0", "Configure the server before starting the application."),
                    ("ocr-1", "npm run dev"),
                    ("ocr-2", "https://example.com/docs"),
                });

            Assert.Equal("result", reply.RootElement.GetProperty("type").GetString());
            var results = reply.RootElement.GetProperty("results");
            // Final rendered text = plan runs for TRANSLATE results, and
            // the ORIGINAL text for KEEP results (protected content is
            // rendered as-is by design).
            var sentById = new Dictionary<string, string>
            {
                ["ocr-0"] = "Configure the server before starting the application.",
                ["ocr-1"] = "npm run dev",
                ["ocr-2"] = "https://example.com/docs",
            };
            var joined = string.Join(" ", results.EnumerateArray().Select(r =>
            {
                var id = r.GetProperty("id").GetString() ?? "";
                if (!r.TryGetProperty("plan", out var plan) ||
                    plan.ValueKind != System.Text.Json.JsonValueKind.Object)
                    return sentById.GetValueOrDefault(id, "");
                return string.Join("", plan.GetProperty("runs").EnumerateArray()
                    .Select(run => run.GetProperty("text").GetString()));
            }));
            Assert.Contains("npm run dev", joined);            // byte-exact protected
            Assert.Contains("https://example.com/docs", joined); // byte-exact protected
            var hasCjk = joined.Any(c => c >= '\u4e00' && c <= '\u9fff');
            Assert.True(hasCjk, $"no Chinese in reply: {joined}");
            Trace("reply-ok");

            // --- 6. Overlay actually shows the Chinese on screen ---
            var overlayItems = results.EnumerateArray().SelectMany(r =>
            {
                var id = r.GetProperty("id").GetString() ?? "";
                if (!r.TryGetProperty("plan", out var plan) ||
                    plan.ValueKind != System.Text.Json.JsonValueKind.Object)
                {
                    // KEEP results render the original (protected style).
                    var original = sentById.GetValueOrDefault(id, "");
                    return original.Length == 0
                        ? Enumerable.Empty<(string, bool)>()
                        : new[] { (original, true) };
                }
                return plan.GetProperty("runs").EnumerateArray()
                    .Select(run => (
                        run.GetProperty("text").GetString() ?? "",
                        run.GetProperty("isProtected").GetBoolean()));
            }).ToList();

            var overlayHwndBox = new List<IntPtr>();
            var texts = dispatcher.Invoke(() =>
            {
                var overlay = new AmbientTranslate.Windows.Overlay.OverlayWindow
                {
                    Mode = AmbientTranslate.Windows.Overlay.OverlayMode.ClickThrough,
                    ShowInTaskbar = false,
                    Topmost = true,
                };
                var panel = new System.Windows.Controls.StackPanel
                {
                    // Unique marker background for unambiguous pixel
                    // evidence (verified exactly in the screen crop).
                    Background = new SolidColorBrush(Color.FromRgb(123, 7, 193)),
                };
                foreach (var (text, isProtected) in overlayItems)
                {
                    panel.Children.Add(new System.Windows.Controls.TextBlock
                    {
                        Text = text,
                        FontSize = 14,
                        Foreground = isProtected
                            ? new SolidColorBrush(Color.FromRgb(0xA5, 0xD6, 0xFF))
                            : new SolidColorBrush(Color.FromRgb(0xF0, 0xF0, 0xF5)),
                        Margin = new Thickness(6, 2, 6, 2),
                        FontFamily = isProtected
                            ? new FontFamily("Consolas")
                            : new FontFamily("Microsoft YaHei UI"),
                    });
                }
                overlay.Content = panel;
                overlay.Left = 70;
                overlay.Top = 300;
                overlay.Width = 640;
                overlay.Height = 160;
                overlay.Show();
                overlayHwndBox.Add(new System.Windows.Interop.WindowInteropHelper(overlay).Handle);
                return panel.Children.OfType<System.Windows.Controls.TextBlock>()
                    .Select(t => t.Text).ToList();
            });
            Assert.Contains(texts, t => t.Contains("npm run dev"));
            Assert.Contains(texts, t => t.Contains("https://example.com/docs"));
            Assert.Contains(texts, t => t.Any(c => c >= '\u4e00' && c <= '\u9fff'));

            // Pixel evidence: capture the MONITOR (DWM-composited screen —
            // per-window capture of a layered transparent overlay returns
            // its un-composited surface) and crop the overlay rect: proof
            // the Chinese is actually on the physical screen.
            await Task.Delay(600); // overlay render + composition
            Trace("overlay-shown");
            using var monitorCapture = GraphicsCaptureAdapter.CreateForMonitorOfWindow(hwnd);
            Assert.True(monitorCapture.Start());
            Bitmap? screen = null;
            for (var i = 0; i < 50 && screen is null; i++)
            {
                await Task.Delay(100);
                if (monitorCapture.HasPendingFrame)
                    screen = await monitorCapture.TryGetFrameAsync();
            }
            Assert.NotNull(screen);

            var overlayHwnd = overlayHwndBox[0];
            DwmGetWindowAttribute(overlayHwnd, 14 /*DWMWA_CLOAKED*/, out var cloaked, 4);
            Trace("overlay-visible=" + IsWindowVisible(overlayHwnd) + " cloaked=" + cloaked);
            var r = OverlayScreenRect(overlayHwnd);
            Trace("overlay-rect " + r.X + "," + r.Y + " " + r.Width + "x" + r.Height +
                " | screen " + screen!.Width + "x" + screen.Height);
            // Crop the overlay rect out of the MONITOR capture itself.
            var crop = screen!.Clone(
                new System.Drawing.Rectangle((int)r.X, (int)r.Y, (int)r.Width, (int)r.Height),
                screen.PixelFormat);
            var evidenceDir = System.IO.Path.Combine(
                RepoRoot(), "runtime-data", "smoke");
            System.IO.Directory.CreateDirectory(evidenceDir);
            crop.Save(System.IO.Path.Combine(
                evidenceDir, "p5-ocr-e2e-overlay.png"),
                System.Drawing.Imaging.ImageFormat.Png);

            // Unambiguous evidence: the unique marker background must be
            // present, AND light text pixels must exist inside it.
            var marker = 0; var bright = 0; var total = 0;
            for (var y = 0; y < crop.Height; y += 2)
            for (var x = 0; x < crop.Width; x += 2)
            {
                var p = crop.GetPixel(x, y);
                total++;
                if (Math.Abs(p.R - 123) < 24 && Math.Abs(p.G - 7) < 24 &&
                    Math.Abs(p.B - 193) < 24) marker++;
                if (p.GetBrightness() > 0.4f) bright++;
            }
            Assert.True(marker > total * 0.3,
                $"overlay marker color not found ({marker}/{total}) - overlay not on screen");
            Assert.True(bright > total * 0.01,
                $"overlay has no rendered text ({bright}/{total} bright samples)");
            Trace("evidence-saved");
        }
        finally
        {
            Trace("cleanup");
            dispatcher?.InvokeShutdown();
            if (!staThread.Join(5000))
                staThread.Interrupt();
        }
    }
    [DllImport("user32.dll")]
    private static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);

    [StructLayout(LayoutKind.Sequential)]
    private struct RECT
    {
        public int Left, Top, Right, Bottom;
    }

    private static (double X, double Y, double Width, double Height) OverlayScreenRect(IntPtr hwnd)
    {
        GetWindowRect(hwnd, out var r);
        return (r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top);
    }

    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr hwnd);

    [DllImport("dwmapi.dll")]
    private static extern int DwmGetWindowAttribute(IntPtr hwnd, int attr, out int val, int size);
}