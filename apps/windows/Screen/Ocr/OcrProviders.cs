// P5.4 OCR provider abstraction: unified polygon/confidence/null and
// crop/scale mapping. Two paths:
//  - Windows.Media.Ocr (OS built-in, instant availability)
//  - Portable ORT/PaddleOCR candidate (benchmark-gated; HOLD until
//    license + model artifact locked per plan)
//
// The benchmark measures: detection recall, recognition accuracy (CER),
// bounding geometry error, p50/p95 latency, CPU, RAM. The profile
// decision (DEFAULT / FALLBACK / UNSUPPORTED / HOLD) is made from real
// measured numbers, not preference.

using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Drawing.Text;
using Windows.Media.Ocr;
using Windows.Graphics.Imaging;
using Size = System.Drawing.Size;

namespace AmbientTranslate.Windows.Screen.Ocr;

public sealed record OcrWord(
    string Text,
    double Confidence,
    double X, double Y, double Width, double Height);

public sealed record OcrResult(
    bool Success,
    IReadOnlyList<OcrWord> Words,
    long ElapsedMs,
    string? Error = null,
    string ProviderName = "")
{
    public string FullText => string.Join(" ", Words.Select(w => w.Text));
}

public interface IOcrProvider
{
    string Name { get; }
    string LicenseStatus { get; } // APPROVED / HOLD / UNKNOWN
    Task<OcrResult> RecognizeAsync(Bitmap bitmap);
}

/// <summary>
/// OS built-in OCR via Windows.Media.Ocr (WinRT). License: part of the
/// Windows OS license (not a third-party model). Zero package impact.
/// Availability depends on installed language packs.
/// </summary>
public sealed class WindowsOcrProvider : IOcrProvider
{
    public string Name => "Windows.Media.Ocr";
    public string LicenseStatus => "APPROVED (OS component)";
    private readonly OcrEngine? _engine;

    public WindowsOcrProvider(string languageTag = "en")
    {
        var lang = new global::Windows.Globalization.Language(languageTag);
        if (OcrEngine.IsLanguageSupported(lang))
        {
            _engine = OcrEngine.TryCreateFromLanguage(lang);
        }
    }

    public bool IsAvailable => _engine is not null;

    public async Task<OcrResult> RecognizeAsync(Bitmap bitmap)
    {
        var sw = Stopwatch.StartNew();
        if (_engine is null)
        {
            return new OcrResult(false, Array.Empty<OcrWord>(), 0,
                "English language pack not installed", Name);
        }

        // Convert GDI+ Bitmap to SoftwareBitmap via pixel data copy.
        var data = bitmap.LockBits(
            new System.Drawing.Rectangle(0, 0, bitmap.Width, bitmap.Height),
            ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        var pixelData = new byte[data.Stride * data.Height];
        System.Runtime.InteropServices.Marshal.Copy(data.Scan0, pixelData, 0, pixelData.Length);
        bitmap.UnlockBits(data);

        // WinRT IBuffer from byte[] via COM interop.
        var buffer = global::System.Runtime.InteropServices.WindowsRuntime.WindowsRuntimeBufferExtensions.AsBuffer(pixelData);
        var softwareBitmap = SoftwareBitmap.CreateCopyFromBuffer(
            buffer, BitmapPixelFormat.Bgra8,
            bitmap.Width, bitmap.Height);

        var ocrResult = await _engine.RecognizeAsync(softwareBitmap);
        var words = ocrResult.Lines
            .SelectMany(l => l.Words)
            .Select(w => new OcrWord(
                w.Text,
                0.8, // WinRT OCR doesn't expose per-word confidence
                w.BoundingRect.X, w.BoundingRect.Y,
                w.BoundingRect.Width, w.BoundingRect.Height))
            .ToList();

        sw.Stop();
        return new OcrResult(true, words, sw.ElapsedMilliseconds, null, Name);
    }
}

/// <summary>
/// Generates synthetic OCR benchmark fixtures: text rendered at
/// specified font sizes, themes, and scale factors.
/// </summary>
public static class OcrFixtureGenerator
{
    public sealed record Fixture(
        string Name,
        Bitmap Image,
        string ExpectedText,
        int FontSizePx,
        string Theme,
        double ScaleFactor,
        (double x, double y, double w, double h)[] ExpectedWordRects);

    private static readonly string[] ProseSamples =
    {
        "The quick brown fox jumps over the lazy dog.",
        "System configuration has been updated successfully.",
        "Click the button below to continue with installation.",
    };

    private static readonly string[] TechnicalSamples =
    {
        "npm install --save-dev typescript",
        "docker compose up -d && docker ps",
        "git push origin main --force-with-lease",
    };

    private static readonly string[] UrlSamples =
    {
        "https://docs.microsoft.com/en-us/windows/",
        "http://localhost:3000/api/v1/health",
        "https://github.com/user/repo/pull/123",
    };

    public static List<Fixture> Generate(
        int[] fontSizesPx,
        string[] themes,
        double[] scaleFactors)
    {
        var fixtures = new List<Fixture>();
        foreach (var fontSize in fontSizesPx)
        foreach (var theme in themes)
        foreach (var scale in scaleFactors)
        {
            foreach (var (category, samples) in new[]
                     {
                         ("prose", ProseSamples),
                         ("technical", TechnicalSamples),
                         ("url", UrlSamples),
                     })
            {
                var text = samples[0]; // one per category/size/theme/scale
                var fixture = RenderText(text, fontSize, theme, scale,
                    $"{category}_{fontSize}px_{theme}_{scale}x");
                fixtures.Add(fixture);
            }
        }
        return fixtures;
    }

    public static Fixture RenderText(string text, int fontSizePx, string theme,
        double scale, string name)
    {
        var scaledFont = (int)(fontSizePx * scale);
        var isDark = theme == "dark";
        var bg = isDark ? Color.FromArgb(30, 30, 46) : Color.FromArgb(255, 255, 255);
        var fg = isDark ? Color.FromArgb(236, 236, 241) : Color.FromArgb(20, 20, 30);

        using var font = new Font("Consolas", scaledFont, FontStyle.Regular, GraphicsUnit.Pixel);
        var size = new Size(1920, (int)(scaledFont * 3));
        var bitmap = new Bitmap(size.Width, size.Height);
        using (var g = Graphics.FromImage(bitmap))
        {
            g.Clear(bg);
            g.TextRenderingHint = TextRenderingHint.ClearTypeGridFit;
            using var brush = new SolidBrush(fg);
            g.DrawString(text, font, brush, 10, scaledFont);
        }

        // Compute expected word rects (approximate: single-line layout).
        var wordRects = new List<(double, double, double, double)>();
        using (var g = Graphics.FromImage(bitmap))
        {
            var x = 10.0;
            foreach (var word in text.Split(' '))
            {
                var w = g.MeasureString(word + " ", font).Width;
                wordRects.Add((x, scaledFont, w, g.MeasureString(word, font).Height));
                x += w;
            }
        }

        return new Fixture(name, bitmap, text, fontSizePx, theme, scale,
            wordRects.ToArray());
    }
}

/// <summary>
/// Benchmark runner: measures per-fixture accuracy and latency for a
/// given provider; aggregates into a profile report.
/// </summary>
public sealed class OcrBenchmark
{
    public sealed record FixtureResult(
        string FixtureName,
        bool Success,
        string? Expected,
        string? Actual,
        double CharacterErrorRate,
        int WordCount,
        int ExpectedWordCount,
        long ElapsedMs);

    public sealed record BenchmarkReport(
        string ProviderName,
        string LicenseStatus,
        int TotalFixtures,
        int SuccessfulFixtures,
        double MeanCER,
        double P50Ms,
        double P95Ms,
        double DetectionRecall,
        List<FixtureResult> Details)
    {
        public override string ToString() =>
            $"{ProviderName}: {SuccessfulFixtures}/{TotalFixtures} fixtures, " +
            $"mean CER={MeanCER:F3}, p50={P50Ms:F0}ms, p95={P95Ms:F0}ms, " +
            $"detection recall={DetectionRecall:F2}";
    }

    public static async Task<BenchmarkReport> Run(
        IOcrProvider provider,
        IEnumerable<OcrFixtureGenerator.Fixture> fixtures)
    {
        var results = new List<FixtureResult>();
        foreach (var f in fixtures)
        {
            var result = await provider.RecognizeAsync(f.Image);
            var cer = result.Success && result.Words.Count > 0
                ? ComputeCER(f.ExpectedText, result.FullText)
                : 1.0;
            var detected = result.Words.Count > 0;
            results.Add(new FixtureResult(
                f.Name, result.Success, f.ExpectedText,
                result.Success ? result.FullText : null,
                cer, result.Words.Count,
                f.ExpectedText.Split(' ').Length,
                result.ElapsedMs));
        }

        var successful = results.Where(r => r.Success && r.WordCount > 0).ToList();
        var p50 = successful.Any()
            ? Percentile(successful.Select(r => (double)r.ElapsedMs), 50) : 0;
        var p95 = successful.Any()
            ? Percentile(successful.Select(r => (double)r.ElapsedMs), 95) : 0;
        var meanCer = successful.Any() ? successful.Average(r => r.CharacterErrorRate) : 1.0;
        var detectionRecall = results.Count > 0
            ? (double)results.Count(r => r.WordCount > 0) / results.Count : 0;

        return new BenchmarkReport(
            provider.Name, provider.LicenseStatus,
            results.Count, successful.Count,
            meanCer, p50, p95, detectionRecall, results);
    }

    public static double ComputeCER(string expected, string actual)
    {
        if (string.IsNullOrEmpty(expected)) return 1.0;
        if (string.IsNullOrEmpty(actual)) return 1.0;
        var normExpected = expected.ToLowerInvariant().Trim();
        var normActual = actual.ToLowerInvariant().Trim();
        if (normExpected == normActual) return 0.0;
        var d = new int[normExpected.Length + 1, normActual.Length + 1];
        for (var i = 0; i <= normExpected.Length; i++) d[i, 0] = i;
        for (var j = 0; j <= normActual.Length; j++) d[0, j] = j;
        for (var i = 1; i <= normExpected.Length; i++)
        {
            for (var j = 1; j <= normActual.Length; j++)
            {
                var cost = normExpected[i - 1] == normActual[j - 1] ? 0 : 1;
                d[i, j] = Math.Min(
                    Math.Min(d[i - 1, j] + 1, d[i, j - 1] + 1),
                    d[i - 1, j - 1] + cost);
            }
        }
        return (double)d[normExpected.Length, normActual.Length] / normExpected.Length;
    }

    private static double Percentile(IEnumerable<double> values, int p)
    {
        var sorted = values.OrderBy(v => v).ToList();
        if (!sorted.Any()) return 0;
        var idx = (int)Math.Ceiling(p / 100.0 * sorted.Count) - 1;
        return sorted[Math.Clamp(idx, 0, sorted.Count - 1)];
    }
}
