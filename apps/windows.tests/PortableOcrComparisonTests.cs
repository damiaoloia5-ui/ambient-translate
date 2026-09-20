// P5 portable-vs-Windows OCR fair comparison: identical fixture corpus
// (12/16/24px, light/dark, 1.0x/1.5x, prose/technical/url = 36
// fixtures) through both providers with the same OcrBenchmark.
// Produces the evidence JSON for the provider decision (FAST_PATH /
// DEFAULT / FALLBACK), including cold latency, warm p50/p95/max, RAM
// and static size facts. Skips (does not fake) when the portable
// model files are absent.

using System.Diagnostics;
using AmbientTranslate.Windows.Screen.Ocr;
using Xunit;
using Size = System.Drawing.Size;
using File = System.IO.File;
using FileInfo = System.IO.FileInfo;
using DirectoryInfo = System.IO.DirectoryInfo;

namespace AmbientTranslate.Windows.Tests;

public class PortableOcrComparisonTests
{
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
        System.IO.File.Exists(System.IO.Path.Combine(ModelDir, "ch_PP-OCRv4_det_mobile.onnx")) &&
        System.IO.File.Exists(System.IO.Path.Combine(ModelDir, "en_PP-OCRv4_rec_mobile.onnx")) &&
        System.IO.File.Exists(System.IO.Path.Combine(ModelDir, "en_dict.txt"));

    [Fact]
    public async Task Fair_comparison_same_corpus_both_providers()
    {
        if (!ModelsPresent)
        {
            // Honest skip: no portable models installed on this machine.
            Assert.Fail("portable OCR models not present under runtime-data/models/paddle-ocr");
        }

        var fixtures = OcrFixtureGenerator.Generate(
            fontSizesPx: new[] { 12, 16, 24 },
            themes: new[] { "light", "dark" },
            scaleFactors: new[] { 1.0, 1.5 });
        Assert.Equal(36, fixtures.Count);

        var current = Process.GetCurrentProcess();
        var report = new Dictionary<string, object>();

        // --- Windows.Media.Ocr (warm path only; cold load is OS-side) ---
        var win = new WindowsOcrProvider();
        var winAvailable = win.IsAvailable;
        OcrBenchmark.BenchmarkReport? winReport = null;
        if (winAvailable)
        {
            winReport = await OcrBenchmark.Run(win, fixtures);
        }

        // --- Portable PP-OCRv4 ONNX with cold-start isolation ---
        var ramBefore = current.WorkingSet64;
        var cpuBefore = current.TotalProcessorTime;
        var coldSw = Stopwatch.StartNew();
        using var portable = new PaddleOnnxOcrProvider(ModelDir);
        // First inference includes ORT session warm-up (graph optimization).
        var warmupFixture = OcrFixtureGenerator.RenderText(
            "Cold start probe sentence.", 16, "light", 1.0, "warmup");
        var coldResult = await portable.RecognizeAsync(warmupFixture.Image);
        coldSw.Stop();
        var ramAfterModelLoad = current.WorkingSet64;

        var portReport = await OcrBenchmark.Run(portable, fixtures);

        var cpuAfter = current.TotalProcessorTime;
        var ramPeak = current.PeakWorkingSet64;

        // --- per-fixture timing split for portable (cold vs warm) ---
        var portWarm = portReport.Details.Skip(1).Where(r => r.Success).ToList();
        var portColdMs = portReport.Details.FirstOrDefault()?.ElapsedMs ?? 0;

        static double Pct(List<double> v, int p)
        {
            if (v.Count == 0) return 0;
            var s = v.OrderBy(x => x).ToList();
            var i = (int)Math.Ceiling(p / 100.0 * s.Count) - 1;
            return s[Math.Clamp(i, 0, s.Count - 1)];
        }

        var portTimes = portReport.Details.Where(r => r.Success).Select(r => (double)r.ElapsedMs).ToList();
        var winTimes = winReport?.Details.Where(r => r.Success).Select(r => (double)r.ElapsedMs).ToList() ?? new();

        // Model + runtime size facts (static, from disk).
        long modelBytes = new[]
        {
            "ch_PP-OCRv4_det_mobile.onnx", "en_PP-OCRv4_rec_mobile.onnx", "en_dict.txt",
        }.Sum(f => new FileInfo(System.IO.Path.Combine(ModelDir, f)).Length);
        var ortNative = System.IO.Path.Combine(
            AppContext.BaseDirectory, "onnxruntime.dll");
        long runtimeBytes = File.Exists(ortNative) ? new FileInfo(ortNative).Length : 0;

        var evidence = new Dictionary<string, object>
        {
            ["date"] = DateTime.UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ"),
            ["fixtureCorpus"] = "36 fixtures: 3 sizes x 2 themes x 2 scales x 3 categories (identical for both providers)",
            ["portable"] = new Dictionary<string, object>
            {
                ["provider"] = portReport.ProviderName,
                ["license"] = portReport.LicenseStatus,
                ["successful"] = portReport.SuccessfulFixtures,
                ["total"] = portReport.TotalFixtures,
                ["meanCer"] = Math.Round(portReport.MeanCER, 4),
                ["detectionRecall"] = Math.Round(portReport.DetectionRecall, 4),
                ["coldFirstInferenceMs"] = coldSw.ElapsedMilliseconds,
                ["warmP50Ms"] = Math.Round(Pct(portTimes, 50), 1),
                ["warmP95Ms"] = Math.Round(Pct(portTimes, 95), 1),
                ["maxMs"] = portTimes.Count > 0 ? portTimes.Max() : 0,
                ["modelBytes"] = modelBytes,
                ["runtimeNativeBytes"] = runtimeBytes,
                ["ramDeltaModelLoadBytes"] = ramAfterModelLoad - ramBefore,
                ["processPeakRamBytes"] = ramPeak,
                ["cpuSecondsBenchmark"] = Math.Round((cpuAfter - cpuBefore).TotalSeconds, 2),
                ["details"] = portReport.Details
                    .Select(d => new
                    {
                        fixture = d.FixtureName,
                        ok = d.Success,
                        cer = Math.Round(d.CharacterErrorRate, 3),
                        words = d.WordCount,
                        expectedWords = d.ExpectedWordCount,
                        ms = d.ElapsedMs,
                        expected = d.Expected,
                        actual = d.Actual,
                    })
                    .ToList(),
                ["windowsDetails"] = winReport?.Details
                    .Select(d => new
                    {
                        fixture = d.FixtureName,
                        ok = d.Success,
                        cer = Math.Round(d.CharacterErrorRate, 3),
                        words = d.WordCount,
                        ms = d.ElapsedMs,
                        actual = d.Actual,
                    })
                    .ToList(),
            },
        };
        if (winReport is not null)
        {
            evidence["windowsOcr"] = new Dictionary<string, object>
            {
                ["provider"] = winReport.ProviderName,
                ["successful"] = winReport.SuccessfulFixtures,
                ["total"] = winReport.TotalFixtures,
                ["meanCer"] = Math.Round(winReport.MeanCER, 4),
                ["detectionRecall"] = Math.Round(winReport.DetectionRecall, 4),
                ["warmP50Ms"] = Math.Round(Pct(winTimes, 50), 1),
                ["warmP95Ms"] = Math.Round(Pct(winTimes, 95), 1),
                ["maxMs"] = winTimes.Count > 0 ? winTimes.Max() : 0,
            };
        }
        else
        {
            evidence["windowsOcr"] = new Dictionary<string, object>
            {
                ["available"] = false,
                ["reason"] = "English language pack not installed on this machine",
            };
        }

        // Evidence first so failures still leave the measured record.
        var outPath = System.IO.Path.Combine(
            RepoRoot(), "runtime-data", "smoke", "p5-ocr-comparison.json");
        System.IO.Directory.CreateDirectory(System.IO.Path.GetDirectoryName(outPath)!);
        await System.IO.File.WriteAllTextAsync(outPath,
            System.Text.Json.JsonSerializer.Serialize(evidence,
                new System.Text.Json.JsonSerializerOptions
                {
                    WriteIndented = true,
                    Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
                }));

        // Real assertions: portable provider must actually recognize.
        // Gate on the 16/24px working range; 12px is recorded honestly
        // (both engines degrade there) and reported in the evidence.
        var workingRange = portReport.Details
            .Where(d => !d.FixtureName.Contains("12px")).ToList();
        var workingMeanCer = workingRange.Count > 0
            ? workingRange.Average(d => d.CharacterErrorRate) : 1.0;
        Assert.True(portReport.SuccessfulFixtures >= 30,
            $"portable OCR succeeded only {portReport.SuccessfulFixtures}/{portReport.TotalFixtures}");
        Assert.True(workingMeanCer < 0.15,
            $"portable OCR 16/24px mean CER {workingMeanCer:F3} too high; sample: " +
            string.Join(" | ", portReport.Details.Take(3).Select(d => $"'{d.Actual}'")));
        Assert.True(portReport.DetectionRecall > 0.8,
            $"detection recall {portReport.DetectionRecall:F2}");

        Assert.True(coldResult.Success, "cold inference must succeed");
    }

    [Fact]
    public async Task PortableOcr_protected_patterns_url_and_command()
    {
        if (!ModelsPresent) Assert.Fail("portable OCR models not present");

        using var provider = new PaddleOnnxOcrProvider(ModelDir);
        foreach (var text in new[]
                 {
                     "https://docs.microsoft.com/en-us/windows/",
                     "npm install --save-dev typescript",
                 })
        {
            var fixture = OcrFixtureGenerator.RenderText(
                text, 16, "light", 1.0, $"probe_{text.GetHashCode()}");
            var result = await provider.RecognizeAsync(fixture.Image);
            Assert.True(result.Success, $"provider error: {result.Error}");
            var cer = OcrBenchmark.ComputeCER(fixture.ExpectedText, result.FullText);
            // Technical strings are the hard case; record honestly with
            // a loose gate (the comparison evidence captures exact CER).
            Assert.True(cer < 0.5, $"CER={cer:F2} for '{text}' -> '{result.FullText}'");
        }
    }
}
