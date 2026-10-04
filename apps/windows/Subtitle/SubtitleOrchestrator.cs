using AmbientTranslate.Windows.Ipc;

namespace AmbientTranslate.Windows.Subtitle;

/// <summary>Overlay seam: renders the latest subtitle line. The
/// product implementation drives OverlayWindow; tests provide a
/// recorder.</summary>
public interface ISubtitleOverlay : IDisposable
{
    void ShowLine(string chinese, string? english, bool isFinal);
    void Hide();
}

/// <summary>
/// Product runtime for the live-subtitle golden path. Owns the real
/// pipeline and wires ONLY real components: WASAPI loopback capture
/// → resample → Silero VAD → IAsrEngine (native, P0B) →
/// SubtitleStateMachine → PartialTranslationScheduler → broker
/// translation → overlay. Fake engines exist exclusively in the test
/// project (injected via the same interfaces) — production wiring
/// never constructs them.
/// </summary>
public sealed class SubtitleOrchestrator : IDisposable
{
    public enum RunState { Idle, Initializing, Listening, Error }

    /// <summary>UI-facing events (thread-safe post to UI context in
    /// the ViewModel; raised on pipeline threads here).</summary>
    public event Action<RunState, string?>? StateChanged;
    public event Action<string>? EnglishPartial;
    public event Action<string>? ChinesePartial;
    public event Action<string, string>? FinalSubtitle;

    private readonly Func<IAsrEngine> _asrFactory;
    private readonly Func<ISubtitleOverlay> _overlayFactory;
    private readonly Func<ISubtitleTranslator> _translatorFactory;
    private readonly BrokerProcessManager _brokerManager;

    private WasapiLoopbackCapture? _capture;
    private IVad? _vad;
    private IAsrEngine? _asr;
    private PartialTranslationScheduler? _scheduler;
    private SubtitleStateMachine? _stateMachine;
    private ISubtitleTranslator? _translator;
    private ISubtitleOverlay? _overlay;
    private Thread? _pump;
    private CancellationTokenSource? _cts;
    private readonly object _startStopLock = new();
    private volatile bool _running;
    private int _recoveryAttempts;

    public bool IsRunning => _running;
    public int RecoveryAttempts => _recoveryAttempts;

    /// <summary>Technical detail of the last translation failure (for
    /// logs/diagnostics); the user-facing message stays clean.</summary>
    public string? LastErrorDetail { get; private set; }

    public SubtitleOrchestrator(
        Func<IAsrEngine> asrFactory,
        Func<ISubtitleOverlay> overlayFactory,
        Func<ISubtitleTranslator> translatorFactory,
        BrokerProcessManager? brokerManager = null,
        bool ensureBroker = true)
    {
        _asrFactory = asrFactory;
        _overlayFactory = overlayFactory;
        _translatorFactory = translatorFactory;
        _brokerManager = brokerManager ?? new BrokerProcessManager();
        _ensureBroker = ensureBroker;
    }

    private readonly bool _ensureBroker;

    /// <summary>Brings the whole chain up. Throws with a
    /// human-readable Chinese message on failure (mapped by callers
    /// or shown directly).</summary>
    public void Start()
    {
        lock (_startStopLock)
        {
            if (_running) return;
            _running = true;
            try
            {
                StateChanged?.Invoke(RunState.Initializing, null);

                // 1) Broker (reuse-or-start; shared-owner policy).
                if (_ensureBroker)
                {
                    _brokerManager
                        .EnsureRunningAsync(TimeSpan.FromSeconds(15))
                        .GetAwaiter().GetResult();
                }
                _translator = _translatorFactory();

                // 2) VAD + ASR + state machine + scheduler + overlay.
                _vad = VadFactory.Create().Vad;
                _asr = _asrFactory();
                _stateMachine = new SubtitleStateMachine();
                _overlay = _overlayFactory();
                var sm = _stateMachine;
                var overlay = _overlay;
                _scheduler = new PartialTranslationScheduler((pending, ct) =>
                    TranslateSegment(pending, sm, overlay, ct),
                    // Snappy subtitle cadence (short segments keep the
                    // NMT input small, so translations complete fast).
                    minIntervalMs: 150, minDeltaChars: 2, minLcpRatio: 0.8);

                _asr.PartialTranscript += text =>
                {
                    // SHORT-LINE PRODUCT RULE: a growing utterance is
                    // segmented at ~SegmentMaxWords words — each segment
                    // becomes its own utterance with its own short
                    // translation (fast: NMT input stays a few words;
                    // readable: one subtitle line per breath). The full
                    // transcript still reaches the events/history.
                    var (forCurrent, overflow) = SplitSegment(pendingSegmentText, text);
                    if (overflow is not null)
                    {
                        // Close the completed segment as FINAL.
                        var (done, dOk) = sm.FeedAsr(pendingUtterance, forCurrent!, true, NowMs());
                        if (dOk)
                        {
                            _scheduler!.Offer(pendingUtterance, (uint)done.Revision, forCurrent!, NowMs());
                        }
                        utteranceCounter++;
                        pendingUtterance = $"u{utteranceCounter}";
                        pendingSegmentText = overflow;
                        var (line2, ok2) = sm.FeedAsr(pendingUtterance, overflow, false, NowMs());
                        if (ok2)
                        {
                            EnglishPartial?.Invoke(overflow);
                            _scheduler!.Offer(pendingUtterance, (uint)line2.Revision, overflow, NowMs());
                        }
                        return;
                    }
                    pendingSegmentText = text;
                    var (line, accepted) = sm.FeedAsr(pendingUtterance, forCurrent ?? text, false, NowMs());
                    if (!accepted) return;
                    EnglishPartial?.Invoke(forCurrent ?? text);
                    _scheduler!.Offer(pendingUtterance, (uint)line.Revision, forCurrent ?? text, NowMs());
                };
                _asr.FinalTranscript += text =>
                {
                    var (line, accepted) = sm.FeedAsr(pendingUtterance, text, true, NowMs());
                    if (!accepted) return;
                    pendingSegmentText = "";
                    _scheduler!.Offer(pendingUtterance, (uint)line.Revision, text, NowMs());
                };

                // 3) Audio capture (default playback endpoint loopback).
                _capture = new WasapiLoopbackCapture();
                if (!_capture.Start())
                {
                    throw new InvalidOperationException(
                        "未检测到正在播放的声音，请先播放音频再开始字幕");
                }
                _cts = new CancellationTokenSource();
                _pump = new Thread(PumpLoop) { IsBackground = true, Name = "subtitle-pump" };
                _pump.Start();
                StateChanged?.Invoke(RunState.Listening, null);
            }
            catch (Exception)
            {
                StopInternal();
                throw;
            }
        }
    }

    /// <summary>Idempotent full teardown; leaves the shared broker
    /// process alive by design.</summary>
    public void Stop()
    {
        lock (_startStopLock)
        {
            StopInternal();
        }
    }

    private void StopInternal()
    {
        _running = false;
        try { _cts?.Cancel(); } catch { }
        try { _capture?.Stop(); } catch { }
        try { _pump?.Join(3000); } catch { }
        _pump = null;
        try { _scheduler?.Dispose(); } catch { }
        _scheduler = null;
        try { _asr?.Dispose(); } catch { }
        _asr = null;
        _vad?.Reset();
        _vad = null;
        try { _overlay?.Hide(); _overlay?.Dispose(); } catch { }
        _overlay = null;
        try { _translator?.Dispose(); } catch { }
        _translator = null;
        _capture = null;
        _cts?.Dispose();
        _cts = null;
        _stateMachine = null;
        StateChanged?.Invoke(RunState.Idle, null);
    }

    /// <summary>Audio pump: ring → mono → 16k → VAD-gated ASR feed.
    /// VAD edges open/close ASR sessions (utterance semantics).</summary>
    private void PumpLoop()
    {
        var raw = new byte[8192];
        var inSpeech = false;
        utteranceCounter++;
        pendingUtterance = $"u{utteranceCounter}";
        var captureSampleRate = 0u;
        var captureChannels = 0u;
        StreamingResampler? resampler = null;
        while (_running && _cts is { IsCancellationRequested: false })
        {
            int bytes = 0;
            try
            {
                bytes = _capture?.Ring.Read(raw) ?? 0;
            }
            catch { break; }
            if (bytes <= 0)
            {
                Thread.Sleep(20);
                continue;
            }
            if (captureSampleRate == 0)
            {
                captureSampleRate = _capture!.State.SampleRate == 0 ? 48000 : _capture.State.SampleRate;
                captureChannels = _capture.State.Channels == 0 ? 2 : _capture.State.Channels;
                resampler = captureSampleRate == 16000
                    ? null
                    : new StreamingResampler(captureSampleRate, 16000);
            }
            var samples = new short[bytes / 2];
            Buffer.BlockCopy(raw, 0, samples, 0, bytes);
            var mono = Resampler.StereoToMono(samples, (int)captureChannels);
            var pcm16k = resampler is null ? mono : resampler.Process(mono);

            var voiced = _vad!.Process(pcm16k, 16000, NowMs());
            if (voiced && !inSpeech)
            {
                inSpeech = true;
                utteranceCounter++;
                pendingUtterance = $"u{utteranceCounter}";
                _asr?.StartSession();
            }
            if (inSpeech)
            {
                _asr?.FeedPcm(pcm16k);
                if (!voiced)
                {
                    _asr?.EndSession();
                    inSpeech = false;
                }
            }
        }
        if (inSpeech) _asr?.EndSession();
    }

    private int utteranceCounter;
    private string pendingUtterance = "u0";
    private string pendingSegmentText = "";
    private const int SegmentMaxWords = 10;

    /// <summary>Splits the growing ASR partial at a word boundary when
    /// it exceeds the short-line cap. Returns (textForCurrentUtterance,
    /// overflowForNextUtterance-or-null).</summary>
    private static (string?, string?) SplitSegment(string prev, string full)
    {
        var words = full.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (words.Length <= SegmentMaxWords)
        {
            return (full, null);
        }
        var kept = string.Join(' ', words[..SegmentMaxWords]);
        var overflow = string.Join(' ', words[SegmentMaxWords..]);
        // Only split ONCE per partial; the overflow becomes the new
        // growing segment (it may itself split on a later partial).
        return (kept, overflow.Length == 0 ? null : overflow);
    }

    private async Task TranslateSegment(
        PendingTranslation pending,
        SubtitleStateMachine sm,
        ISubtitleOverlay overlay,
        CancellationToken ct)
    {
        // Uses the CURRENT _translator field (not a captured one) so
        // the recovery path's fresh connection serves later segments.
        var translator = _translator
            ?? throw new InvalidOperationException("translator disposed");
        try
        {
            var chinese = await translator.TranslateAsync(pending.Text, ct);
            var (line, accepted) = sm.FeedTranslation(
                pending.UtteranceId, chinese, isRefined: true, NowMs());
            if (!accepted) return;
            ChinesePartial?.Invoke(chinese);
            overlay.ShowLine(chinese, pending.Text, line.IsFinal);
            FinalSubtitle?.Invoke(pending.Text, chinese);
        }
        catch (Exception ex) when (ex is not OperationCanceledException)
        {
            Exception? ex2 = null;
            // One automatic recovery attempt (P0 policy: broker crash
            // auto-recovers ONCE; a second failure surfaces to the
            // error state — never a silent retry loop). The broker
            // may have DIED, not just dropped the connection: re-run
            // EnsureRunning (reuse if alive, respawn if not) before
            // building the fresh client. EnsureRunning spawns at most
            // one process itself, and _recoveryAttempts caps the whole
            // path at one attempt per run.
            if (Interlocked.Increment(ref _recoveryAttempts) == 1)
            {
                try
                {
                    _translator?.Dispose();
                    if (_ensureBroker)
                    {
                        try { await _brokerManager.EnsureRunningAsync(TimeSpan.FromSeconds(20), ct); }
                        catch { /* respawn failed: the fresh client below surfaces it */ }
                    }
                    var fresh = _translatorFactory();
                    _translator = fresh;
                    var chinese = await fresh.TranslateAsync(pending.Text, ct);
                    var (line2, ok2) = sm.FeedTranslation(
                        pending.UtteranceId, chinese, isRefined: true, NowMs());
                    if (ok2)
                    {
                        ChinesePartial?.Invoke(chinese);
                        overlay.ShowLine(chinese, pending.Text, line2.IsFinal);
                        FinalSubtitle?.Invoke(pending.Text, chinese);
                    }
                    return;
                }
                catch (Exception exInner) when (exInner is not OperationCanceledException)
                {
                    ex2 = exInner;
                    _translator?.Dispose();
                    _translator = null;
                }
            }
            else
            {
                _translator?.Dispose();
                _translator = null;
            }
            LastErrorDetail = $"first: {ex.GetType().Name}: {ex.Message}" +
                (ex2 is null ? "" : $" | retry: {ex2.GetType().Name}: {ex2.Message}");
            System.Diagnostics.Debug.WriteLine($"[subtitle] translation failed: {LastErrorDetail}");
            StateChanged?.Invoke(RunState.Error,
                "翻译服务暂时无法连接，请点击“开始字幕”重试");
        }
    }

    private static long NowMs() => Environment.TickCount64;

    public void Dispose() => StopInternal();
}
