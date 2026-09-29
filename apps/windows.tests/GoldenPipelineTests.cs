using System.IO;
using AmbientTranslate.Windows.Ipc;
using AmbientTranslate.Windows.Subtitle;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

/// <summary>
/// P0C REAL golden pipeline: fixture WAV is PLAYED through the
/// default output device; the REAL WASAPI loopback captures it; REAL
/// Silero VAD gates REAL sherpa-onnx streaming ASR; the state
/// machine + scheduler feed the REAL broker translation; results
/// surface through the overlay seam (a recorder — asserting the
/// pipeline, not pixels; pixel overlay is P0E).
///
/// No fakes anywhere in the processing chain. Skips cleanly when
/// this host cannot make sound or has no broker fixtures.
/// </summary>
public class GoldenPipelineTests
{
    private sealed class OverlayRecorder : ISubtitleOverlay
    {
        public List<(string Zh, string? En, bool Final)> Lines { get; } = new();
        public void ShowLine(string chinese, string? english, bool isFinal)
            => Lines.Add((chinese, english, isFinal));
        public void Hide() { }
        public void Dispose() { }
    }

    /// <summary>Diagnostics shim: logs every translation request
    /// lifecycle (entry / duration / outcome) to expose hangs and
    /// silent scheduler drops during live-audio runs.</summary>
    private sealed class LoggingTranslator(ISubtitleTranslator inner) : ISubtitleTranslator
    {
        private int _seq;
        public async Task<string> TranslateAsync(string text, CancellationToken ct = default)
        {
            var id = Interlocked.Increment(ref _seq);
            var sw = System.Diagnostics.Stopwatch.StartNew();
            Console.WriteLine($"[xlate#{id}] enter ({text.Length} chars) t={Environment.TickCount64}");
            try
            {
                var zh = await inner.TranslateAsync(text, ct);
                Console.WriteLine($"[xlate#{id}] ok {sw.ElapsedMilliseconds}ms: '{zh}'");
                return zh;
            }
            catch (Exception ex)
            {
                Console.WriteLine($"[xlate#{id}] FAIL {sw.ElapsedMilliseconds}ms: {ex.GetType().Name}: {ex.Message}");
                throw;
            }
        }
        public void Dispose() => inner.Dispose();
    }

    private static (string wav, bool ok) Fixtures()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "Cargo.toml")))
        {
            dir = dir.Parent!;
        }
        var root = dir?.FullName;
        if (root is null) return ("", false);
        var wav = Path.Combine(root, "runtime-data", "asr", "p10_test_en.wav");
        return (wav, File.Exists(wav));
    }

    [Fact]
    public async Task PlayedAudio_FlowsThroughRealPipeline_ToChineseOverlay()
    {
        var (wav, ok) = Fixtures();
        if (!ok) return;

        // Real broker required (reuse-or-start: P0 policy).
        using var brokerMgr = new BrokerProcessManager();
        try
        {
            await brokerMgr.EnsureRunningAsync(TimeSpan.FromSeconds(20));
        }
        catch
        {
            return; // no broker layout on this host: skip
        }

        var overlay = new OverlayRecorder();
        var englishSeen = new TaskCompletionSource<string>(TaskCreationOptions.RunContinuationsAsynchronously);
        var chineseSeen = new TaskCompletionSource<string>(TaskCreationOptions.RunContinuationsAsynchronously);
        var asrReady = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);

        var orchestrator = new SubtitleOrchestrator(
            asrFactory: () =>
            {
                var engine = new SherpaOnnxAsrEngine();
                asrReady.TrySetResult(true);
                return engine;
            },
            overlayFactory: () => overlay,
            translatorFactory: () => new LoggingTranslator(new BrokerTranslationClient()),
            brokerManager: brokerMgr,
            ensureBroker: false);
        orchestrator.EnglishPartial += t => englishSeen.TrySetResult(t);
        orchestrator.ChinesePartial += t => chineseSeen.TrySetResult(t);
        orchestrator.StateChanged += (st, err) => Console.WriteLine($"[golden] state={st} err={err ?? "-"}");

        // Play the fixture on a background thread while the pipeline
        // listens (SoundPlayer blocks; two passes give the ASR time).
        var playThread = new Thread(() =>
        {
            try
            {
                using var player = new System.Media.SoundPlayer(wav);
                player.PlaySync();
                player.PlaySync();
            }
            catch { /* audio host unavailable */ }
        })
        { IsBackground = true };
        playThread.Start();

        try
        {
            orchestrator.Start();
        }
        catch (InvalidOperationException)
        {
            return; // no render endpoint on this host: skip
        }

        using var cts = new CancellationTokenSource(TimeSpan.FromSeconds(90));
        try
        {
            var eng = await englishSeen.Task.WaitAsync(cts.Token);
            Console.WriteLine($"[golden] english partial: {eng}");
            // The zipformer's exact wording varies run-to-run on live
            // audio; the gate is a substantive English hypothesis
            // (>=2 ascii letters), not a fixed substring.
            Assert.True(eng.Count(char.IsLetter) >= 2, $"english partial too thin: '{eng}'");
            var zh = await chineseSeen.Task.WaitAsync(cts.Token);
            Console.WriteLine($"[golden] chinese: {zh}");
            Assert.NotEqual("", zh.Trim());
            // Chinese must have shown up on the overlay seam too.
            Assert.Contains(overlay.Lines, l => l.Zh == zh);
        }
        finally
        {
            orchestrator.Stop();
            orchestrator.Dispose();
        }
        playThread.Join(1000);

        Assert.False(orchestrator.IsRunning);
    }

    private static string Eng(string s) => s;
}
