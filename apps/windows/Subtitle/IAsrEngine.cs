namespace AmbientTranslate.Windows.Subtitle;

/// <summary>
/// Streaming ASR contract for the live-subtitle golden path.
/// The engine receives 16 kHz mono PCM while speech is active
/// (gated by the VAD) and emits incremental partial transcripts and
/// a final transcript per utterance. P0B provides the native
/// implementation (sherpa-onnx); test fakes live ONLY in the test
/// project — production never has a fake mode.
/// </summary>
public interface IAsrEngine : IDisposable
{
    /// <summary>A new utterance started (VAD rising edge).</summary>
    void StartSession();

    /// <summary>Feed 16 kHz mono PCM for the current utterance.</summary>
    void FeedPcm(ReadOnlySpan<short> pcm16k);

    /// <summary>Utterance ended (VAD falling edge): emit the final.</summary>
    void EndSession();

    /// <summary>Incremental hypothesis for the current utterance.</summary>
    event Action<string>? PartialTranscript;

    /// <summary>Finalized transcript for the ended utterance.</summary>
    event Action<string>? FinalTranscript;
}

/// <summary>Creates per-run ASR engines (wired in DI at app start).</summary>
public interface IAsrEngineFactory
{
    IAsrEngine Create();
}
