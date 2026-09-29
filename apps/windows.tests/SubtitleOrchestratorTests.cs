using AmbientTranslate.Windows.Ipc;
using AmbientTranslate.Windows.Subtitle;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

/// <summary>
/// P0A runtime-skeleton tests. The ASR/overlay/translator seams are
/// exercised through in-test fakes — these types live ONLY in this
/// test assembly; production wiring never constructs fakes.
/// </summary>
public class SubtitleOrchestratorTests
{
    private sealed class FakeAsr : IAsrEngine
    {
        public event Action<string>? PartialTranscript;
        public event Action<string>? FinalTranscript;
        public int Sessions;
        public void StartSession() => Sessions++;
        public void FeedPcm(ReadOnlySpan<short> pcm16k) { }
        public void EndSession() { }
        public void EmitPartial(string text) => PartialTranscript?.Invoke(text);
        public void EmitFinal(string text) => FinalTranscript?.Invoke(text);
        public void Dispose() { }
    }

    private sealed class FakeOverlay : ISubtitleOverlay
    {
        public List<(string Zh, string? En, bool Final)> Lines { get; } = new();
        public int Hides;
        public void ShowLine(string chinese, string? english, bool isFinal)
            => Lines.Add((chinese, english, isFinal));
        public void Hide() => Hides++;
        public void Dispose() { }
    }

    private sealed class FakeTranslator(Func<string, string> map) : ISubtitleTranslator
    {
        public int Calls;
        public Task<string> TranslateAsync(string text, CancellationToken ct = default)
        {
            Calls++;
            return Task.FromResult(map(text));
        }
        public void Dispose() { }
    }

    private sealed class FailingTranslator : ISubtitleTranslator
    {
        public Task<string> TranslateAsync(string text, CancellationToken ct = default)
            => throw new BrokerProtocolException("PIPE_CLOSED", "x");
        public void Dispose() { }
    }

    private static SubtitleOrchestrator Make(
        FakeAsr asr,
        FakeOverlay overlay,
        ISubtitleTranslator translator) =>
        new(
            asrFactory: () => asr,
            overlayFactory: () => overlay,
            translatorFactory: () => translator,
            brokerManager: new BrokerProcessManager(),
            ensureBroker: false);

    [Fact]
    public void StartFailsLoudlyWithoutAudio()
    {
        var orch = Make(new FakeAsr(), new FakeOverlay(), new FakeTranslator(_ => "译"));
        // No audio device loopback in CI/headless runs: Start must
        // either come up (dev machine with a render endpoint) or
        // throw the human message — never a crash.
        try
        {
            orch.Start();
            Assert.True(orch.IsRunning);
            orch.Stop();
        }
        catch (Exception ex)
        {
            Assert.False(orch.IsRunning);
            Assert.Contains("声音", ex.Message);
        }
        finally
        {
            orch.Dispose();
        }
    }

    [Fact]
    public void AsrEventsDriveStateMachineTranslationAndOverlay()
    {
        var asr = new FakeAsr();
        var overlay = new FakeOverlay();
        var translator = new FakeTranslator(en => $"译[{en}]");
        var orch = Make(asr, overlay, translator);

        // Simulate the pump: ASR partials/final arrive after Start.
        Exception? startEx = null;
        try { orch.Start(); } catch (Exception ex) { startEx = ex; }
        if (startEx is not null)
        {
            // Headless CI without a render endpoint: seam-level check only.
            Assert.False(orch.IsRunning);
            return;
        }

        asr.EmitPartial("hello wor");
        asr.EmitFinal("hello world");
        // Scheduler translates on a background thread; wait for it.
        var deadline = DateTime.UtcNow + TimeSpan.FromSeconds(5);
        while (overlay.Lines.Count == 0 && DateTime.UtcNow < deadline)
        {
            Thread.Sleep(50);
        }
        Assert.NotEmpty(overlay.Lines);
        Assert.StartsWith("译[", overlay.Lines[0].Zh);

        orch.Stop();
        Assert.False(orch.IsRunning);
        orch.Dispose();
    }

    [Fact]
    public void TranslationFailureSurfacesErrorStateWithHumanMessage()
    {
        var asr = new FakeAsr();
        var overlay = new FakeOverlay();
        var orch = Make(asr, overlay, new FailingTranslator());
        SubtitleOrchestrator.RunState? sawError = null;
        string? errMsg = null;
        orch.StateChanged += (s, e) =>
        {
            if (s == SubtitleOrchestrator.RunState.Error) { sawError = s; errMsg = e; }
        };
        try { orch.Start(); } catch { return; }
        asr.EmitFinal("some english");
        var deadline = DateTime.UtcNow + TimeSpan.FromSeconds(5);
        while (sawError is null && DateTime.UtcNow < deadline) Thread.Sleep(50);
        Assert.NotNull(sawError);
        Assert.Contains("翻译服务", errMsg);
        orch.Dispose();
    }

    [Fact]
    public void StopIsIdempotent()
    {
        var orch = Make(new FakeAsr(), new FakeOverlay(), new FakeTranslator(_ => "x"));
        orch.Stop();
        orch.Stop();
        orch.Dispose();
        Assert.False(orch.IsRunning);
    }

    [Fact]
    public async Task BrokerReusePolicy_NeverKillsRunningBroker()
    {
        if (!await BrokerProcessManager.IsBrokerRespondingAsync(600))
        {
            return; // skip when no broker (same semantics as P5Soak)
        }
        using var mgr = new BrokerProcessManager();
        await mgr.EnsureRunningAsync(TimeSpan.FromSeconds(5));
        Assert.False(mgr.SpawnedByUs);
        mgr.Dispose(); // P0 policy: broker must survive our dispose
        Assert.True(await BrokerProcessManager.IsBrokerRespondingAsync(600));
    }
}
