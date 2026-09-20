// P6 Partial Translation Scheduler: latest-wins, revision-aware,
// bounded queue for real-time subtitle partial translation. Prevents
// translation backlog that would accumulate latency.

namespace AmbientTranslate.Windows.Subtitle;

/// <summary>
/// A pending translation request for a subtitle partial. Only the
/// latest revision per utterance is kept; older revisions are
/// discarded when superseded.
/// </summary>
public sealed record PendingTranslation(
    string UtteranceId,
    uint Revision,
    string Text,
    long EnqueuedAtMs,
    CancellationTokenSource? Cancellation);

/// <summary>
/// Latest-wins translation scheduler: for each utterance, only the
/// most recent partial revision is queued for translation. When a new
/// revision arrives, the previous pending (not yet started) request
/// is dropped. In-flight requests are cancelled via token.
/// </summary>
public sealed class PartialTranslationScheduler : IDisposable
{
    private readonly Dictionary<string, PendingTranslation> _pending = new();
    private readonly object _lock = new();
    private readonly Func<PendingTranslation, CancellationToken, Task> _translate;
    private readonly int _minIntervalMs;
    private readonly int _minDeltaChars;
    private readonly double _minLcpRatio;
    private long _lastTranslationAtMs;
    private string _lastTranslatedText = "";

    public int DroppedCount { get; private set; }
    public int SupersededCount { get; private set; }
    public int TranslatedCount { get; private set; }
    public int ThrottledCount { get; private set; }

    public PartialTranslationScheduler(
        Func<PendingTranslation, CancellationToken, Task> translate,
        int minIntervalMs = 200,
        int minDeltaChars = 4,
        double minLcpRatio = 0.7)
    {
        _translate = translate;
        _minIntervalMs = minIntervalMs;
        _minDeltaChars = minDeltaChars;
        _minLcpRatio = minLcpRatio;
    }

    /// <summary>
    /// Offer a new ASR partial for translation. Returns true if this
    /// partial was accepted for translation (or is now pending),
    /// false if it was throttled or superseded.
    /// </summary>
    public bool Offer(string utteranceId, uint revision, string text, long nowMs)
    {
        lock (_lock)
        {
            // 1. Check minimum interval since last translation.
            if (nowMs - _lastTranslationAtMs < _minIntervalMs)
            {
                ThrottledCount++;
                return false;
            }

            // 2. Check minimum text delta (skip tiny changes).
            var delta = Math.Abs(text.Length - _lastTranslatedText.Length);
            if (delta < _minDeltaChars && _lastTranslatedText.Length > 0)
            {
                // Also check if it's just a prefix extension (LCP high).
                var (lcpRatio, _) = SubtitleStateMachine.ComputeLcp(_lastTranslatedText, text);
                if (lcpRatio >= _minLcpRatio)
                {
                    ThrottledCount++;
                    return false;
                }
            }

            // 3. Latest-wins: drop any pending request for this utterance.
            if (_pending.TryGetValue(utteranceId, out var existing))
            {
                existing.Cancellation?.Cancel();
                _pending.Remove(utteranceId);
                SupersededCount++;
            }

            // 4. Queue the new request (update throttle timestamp at
            //    accept time, not completion, for deterministic behavior).
            var pending = new PendingTranslation(
                utteranceId, revision, text, nowMs,
                new CancellationTokenSource());
            _pending[utteranceId] = pending;
            _lastTranslationAtMs = nowMs;
            _lastTranslatedText = text;
        }

        // 5. Fire-and-forget the translation (latest-wins means only
        // the most recent one survives).
        _ = Task.Run(async () =>
        {
            PendingTranslation? toTranslate;
            lock (_lock)
            {
                if (!_pending.TryGetValue(utteranceId, out toTranslate))
                {
                    return; // Already superseded.
                }
                _pending.Remove(utteranceId);
            }

            try
            {
                await _translate(toTranslate, toTranslate.Cancellation?.Token ?? CancellationToken.None);
                lock (_lock)
                {
                    TranslatedCount++;
                }
            }
            catch (OperationCanceledException)
            {
                lock (_lock)
                {
                    DroppedCount++;
                }
            }
        });

        return true;
    }

    /// <summary>Number of items currently pending (should stay 0-1).</summary>
    public int PendingCount
    {
        get
        {
            lock (_lock)
            {
                return _pending.Count;
            }
        }
    }

    public void Dispose()
    {
        lock (_lock)
        {
            foreach (var p in _pending.Values)
            {
                p.Cancellation?.Cancel();
            }
            _pending.Clear();
        }
    }
}
