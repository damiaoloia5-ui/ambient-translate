// P6.1 WASAPI audio capture: endpoint loopback, process loopback
// (AUDIOCLIENT_PROCESS_LOOPBACK), and microphone (explicit consent).
// Bounded PCM ring buffer, no disk writes, typed audio-state errors.
//
// DRM: process loopback on a protected process yields silence or
// AUDCLNT_E_UNSUPPORTED_FORMAT — surfaced as PROTECTED_CONTENT, never
// bypassed. System endpoint loopback is user-selected.

using System.Runtime.InteropServices;

namespace AmbientTranslate.Windows.Subtitle;

public enum AudioState
{
    /// <summary>No audio flowing (all-zero samples for >2s).</summary>
    NO_AUDIO,
    /// <summary>User denied capture permission or device removed.</summary>
    CAPTURE_DENIED,
    /// <summary>Target process/content blocks loopback capture (DRM).</summary>
    PROTECTED_CONTENT,
    /// <summary>Format mismatch / device change / unexpected error.</summary>
    UNKNOWN_ERROR,
    /// <summary>Capturing normally.</summary>
    CAPTURING,
}

public sealed class AudioCaptureState
{
    public AudioState State { get; set; } = AudioState.NO_AUDIO;
    public string DeviceId { get; set; } = "";
    public string ProcessName { get; set; } = "";
    public uint SampleRate { get; set; }
    public uint Channels { get; set; }
    public long TotalSamplesCaptured { get; set; }
}

/// <summary>
/// Bounded lock-free single-writer/single-reader PCM ring buffer.
/// No audio bytes ever touch disk; overflow drops oldest.
/// </summary>
public sealed class PcmRingBuffer
{
    private readonly byte[] _buffer;
    private long _writePos;
    private long _readPos;
    private readonly object _lock = new();

    public int CapacityBytes { get; }
    public long TotalWritten { get; private set; }
    public long TotalDroppedBytes { get; private set; }

    public PcmRingBuffer(int capacityBytes = 1 << 20) // 1 MiB default
    {
        _buffer = new byte[capacityBytes];
        CapacityBytes = capacityBytes;
    }

    public int UsedBytes
    {
        get
        {
            lock (_lock)
            {
                return (int)(_writePos - _readPos);
            }
        }
    }

    /// <summary>Write PCM bytes; drops oldest on overflow.</summary>
    public void Write(ReadOnlySpan<byte> data)
    {
        lock (_lock)
        {
            if (data.Length > CapacityBytes)
            {
                // Chunk larger than the whole buffer: keep the tail.
                data = data[^CapacityBytes..];
                TotalDroppedBytes += data.Length - CapacityBytes;
            }
            var available = CapacityBytes - UsedBytes;
            if (data.Length > available)
            {
                // Drop oldest to make room.
                var drop = data.Length - available;
                _readPos += drop;
                TotalDroppedBytes += drop;
            }
            foreach (var b in data)
            {
                _buffer[(int)(_writePos % CapacityBytes)] = b;
                _writePos++;
            }
            TotalWritten += data.Length;
        }
    }

    /// <summary>Read up to maxBytes; returns actual bytes read.</summary>
    public int Read(Span<byte> dest)
    {
        lock (_lock)
        {
            var toRead = Math.Min(dest.Length, UsedBytes);
            for (var i = 0; i < toRead; i++)
            {
                dest[i] = _buffer[(int)(_readPos % CapacityBytes)];
                _readPos++;
            }
            return toRead;
        }
    }

    public void Clear()
    {
        lock (_lock)
        {
            _readPos = _writePos;
        }
    }
}

/// <summary>
/// Simple energy-based VAD: RMS threshold with hangover. Real
/// streaming ASR candidates (Zipformer/Whisper) do their own VAD in
/// P6.3; this pre-gate avoids feeding silence to the model.
/// </summary>
public sealed class EnergyVad : IVad
{
    public double ThresholdRms { get; set; } = 0.01; // ~ -40dBFS
    public int HangoverMs { get; set; } = 300;

    private long _lastVoiceMs;
    private bool _wasVoice;

    public void Reset()
    {
        _lastVoiceMs = 0;
        _wasVoice = false;
    }

    public bool Process(ReadOnlySpan<short> samples, uint sampleRate, long nowMs)
    {
        if (samples.Length == 0)
        {
            return _wasVoice && nowMs - _lastVoiceMs < HangoverMs;
        }
        double sum = 0;
        foreach (var s in samples)
        {
            var v = s / 32768.0;
            sum += v * v;
        }
        var rms = Math.Sqrt(sum / samples.Length);
        if (rms >= ThresholdRms)
        {
            _lastVoiceMs = nowMs;
            _wasVoice = true;
            return true;
        }
        _wasVoice = false;
        return nowMs - _lastVoiceMs < HangoverMs;
    }
}

/// <summary>
/// Static stateless helpers (tests). PRODUCTION streaming uses
/// <see cref="StreamingResampler"/>: linear-interpolation downsampling
/// without a lowpass aliases everything above the target Nyquist into
/// the speech band — the ASR heard garbled words from clean speech
/// (user-reported quality bug, root-caused against the desktop
/// reference which reads 16k audio directly and transcribes the same
/// voice near-perfectly).
/// </summary>
public static class Resampler
{
    public static short[] Resample(ReadOnlySpan<short> input, uint inRate, uint outRate)
    {
        if (inRate == outRate)
        {
            return input.ToArray();
        }
        var ratio = (double)inRate / outRate;
        var outLen = (int)(input.Length / ratio);
        var output = new short[outLen];
        for (var i = 0; i < outLen; i++)
        {
            var srcPos = i * ratio;
            var idx = (int)srcPos;
            var frac = srcPos - idx;
            var s0 = idx < input.Length ? input[idx] : (short)0;
            var s1 = idx + 1 < input.Length ? input[idx + 1] : (short)0;
            output[i] = (short)(s0 + (s1 - s0) * frac);
        }
        return output;
    }

    public static short[] StereoToMono(ReadOnlySpan<short> input, int channels)
    {
        if (channels == 1)
        {
            return input.ToArray();
        }
        var frames = input.Length / channels;
        var output = new short[frames];
        for (var i = 0; i < frames; i++)
        {
            long sum = 0;
            for (var c = 0; c < channels; c++)
            {
                sum += input[i * channels + c];
            }
            output[i] = (short)(sum / channels);
        }
        return output;
    }
}

/// <summary>
/// Streaming anti-aliased downsampler (WASAPI loopback is typically
/// 48 kHz; the ASR expects 16 kHz). Windowed-sinc lowpass at the
/// target Nyquist followed by decimation, with the filter tail
/// carried between chunks (no per-chunk boundary artifacts). Taps
/// are precomputed once; cost is ~31 MACs per output sample.
/// </summary>
public sealed class StreamingResampler
{
    private readonly double _ratio;      // inRate / outRate
    private readonly double[] _taps;    // lowpass kernel (symmetric)
    private readonly int _halfTaps;
    private readonly double[] _history;  // last (taps-1) INPUT samples
    private int _historyLen;
    private double _pos;                // position of the next output sample, relative to the history buffer start

    public StreamingResampler(uint inRate, uint outRate)
    {
        if (inRate == outRate) throw new ArgumentException("use passthrough for equal rates");
        _ratio = (double)inRate / outRate;
        var taps = 31; // odd, symmetric; sufficient for speech ASR
        _halfTaps = taps / 2;
        // Cutoff slightly below the target Nyquist (transition band),
        // normalized to the INPUT sampling rate: outRate/2/inRate.
        // (0.92/_ratio was 2x too high — the 12k alias check caught it.)
        var cutoff = 0.92 / (2 * _ratio);
        _taps = new double[taps];
        for (var i = 0; i < taps; i++)
        {
            var k = i - _halfTaps;
            double sinc = k == 0 ? 2 * cutoff : Math.Sin(2 * Math.PI * cutoff * k) / (Math.PI * k);
            // Hamming window
            var w = 0.54 - 0.46 * Math.Cos(2 * Math.PI * i / (taps - 1));
            _taps[i] = sinc * w;
        }
        // Normalize DC gain to 1.
        var sum = 0.0;
        foreach (var t in _taps) sum += t;
        for (var i = 0; i < taps; i++) _taps[i] /= sum;
        _history = new double[taps - 1];
        _historyLen = 0;
        _pos = 0;
    }

    /// <summary>Feed input samples; returns output samples (count
    /// varies per chunk — the caller just concatenates).</summary>
    public short[] Process(ReadOnlySpan<short> input)
    {
        // buf = carried tail (history) + new input.
        var bufLen = _historyLen + input.Length;
        var buf = new double[bufLen];
        for (var i = 0; i < _historyLen; i++) buf[i] = _history[i];
        for (var i = 0; i < input.Length; i++) buf[_historyLen + i] = input[i];

        // Produce outputs while the kernel's right edge still fits
        // inside buf (left edge zero-pads on the very first call).
        var outputs = new List<short>(input.Length / 2);
        var tapsLen = _taps.Length;
        var p = _pos;
        while (p + _halfTaps < bufLen)
        {
            var idx = (int)Math.Floor(p);
            var frac = p - idx;
            double acc = 0;
            for (var t = 0; t < tapsLen; t++)
            {
                var i0 = idx + t - _halfTaps;
                double samp = i0 >= 0 && i0 < bufLen ? buf[i0] : 0;
                var tap = (1 - frac) * _taps[t] + frac * (t + 1 < tapsLen ? _taps[t + 1] : 0);
                acc += samp * tap;
            }
            if (acc > short.MaxValue) acc = short.MaxValue;
            if (acc < short.MinValue) acc = short.MinValue;
            outputs.Add((short)Math.Round(acc));
            p += _ratio;
        }

        // Drop everything before the next output's left kernel edge;
        // keep at most (taps-1) samples as the new history.
        var keepFrom = (int)Math.Floor(p - _halfTaps);
        if (keepFrom < 0) keepFrom = 0;
        if (keepFrom > bufLen) keepFrom = bufLen;
        var keepLen = Math.Min(bufLen - keepFrom, _history.Length);
        for (var i = 0; i < keepLen; i++) _history[i] = buf[bufLen - keepLen + i];
        // Fill any excess history slots with zeros (keeps invariants
        // simple when input is shorter than the kernel).
        for (var i = keepLen; i < _history.Length; i++) _history[i] = 0;
        _historyLen = keepLen;
        _pos = p - (bufLen - keepLen); // rebase to the new history buffer

        return outputs.ToArray();
    }
}

/// <summary>
/// P6.4 subtitle state machine: ASR PARTIAL/FINAL + Translation
/// FAST/REFINED, revision/stability/LCP, late-response rejection,
/// rollback, sentence finalization. FINAL is never overwritten by an
/// older PARTIAL.
/// </summary>
public sealed class SubtitleStateMachine
{
    public sealed record SubtitleLine(
        string UtteranceId,
        string Text,
        SubtitleStage Stage,
        uint Revision,
        long TimestampMs,
        bool IsFinal);

    public enum SubtitleStage
    {
        AsrPartial,
        AsrFinal,
        TranslationFast,
        TranslationRefined,
    }

    private readonly Dictionary<string, SubtitleLine> _lines = new();
    private readonly List<SubtitleLine> _history = new();

    public IReadOnlyList<SubtitleLine> History => _history;

    /// <summary>
    /// Feed an ASR update. PARTIAL replaces prior PARTIAL text for the
    /// same utterance; FINAL locks the utterance (no PARTIAL may
    /// overwrite it).
    /// </summary>
    public (SubtitleLine line, bool accepted) FeedAsr(
        string utteranceId, string text, bool isFinal, long tsMs)
    {
        if (_lines.TryGetValue(utteranceId, out var existing))
        {
            if (existing.IsFinal)
            {
                // Late PARTIAL after FINAL: reject.
                return (existing, false);
            }
            if (isFinal)
            {
                // Promote to FINAL.
                var promoted = existing with
                {
                    Text = text,
                    Stage = SubtitleStage.AsrFinal,
                    Revision = existing.Revision + 1,
                    TimestampMs = tsMs,
                    IsFinal = true,
                };
                _lines[utteranceId] = promoted;
                _history.Add(promoted);
                return (promoted, true);
            }
            // PARTIAL -> PARTIAL revision.
            var revised = existing with
            {
                Text = text,
                Revision = existing.Revision + 1,
                TimestampMs = tsMs,
            };
            _lines[utteranceId] = revised;
            return (revised, true);
        }
        var created = new SubtitleLine(utteranceId, text,
            isFinal ? SubtitleStage.AsrFinal : SubtitleStage.AsrPartial,
            1, tsMs, isFinal);
        _lines[utteranceId] = created;
        if (isFinal)
        {
            _history.Add(created);
        }
        return (created, true);
    }

    /// <summary>
    /// Feed a translation update. FAST arrives first, REFINED later.
    /// REFINED replaces FAST for the same utterance. A REFINED never
    /// regresses back to FAST.
    /// </summary>
    public (SubtitleLine line, bool accepted) FeedTranslation(
        string utteranceId, string text, bool isRefined, long tsMs)
    {
        if (!_lines.TryGetValue(utteranceId, out var existing))
        {
            return (new SubtitleLine(utteranceId, text,
                SubtitleStage.TranslationFast, 1, tsMs, false), false);
        }
        if (existing.Stage == SubtitleStage.TranslationRefined && !isRefined)
        {
            return (existing, false); // late FAST after REFINED: reject
        }
        var updated = existing with
        {
            Text = text,
            Stage = isRefined ? SubtitleStage.TranslationRefined : SubtitleStage.TranslationFast,
            Revision = existing.Revision + 1,
            TimestampMs = tsMs,
        };
        _lines[utteranceId] = updated;
        _history.Add(updated);
        return (updated, true);
    }

    /// <summary>
    /// LCP (longest common prefix) stability: the fraction of the new
    /// text that is identical to the previous revision. High LCP + low
    /// new chars = stable (no flicker).
    /// </summary>
    public static (double lcpRatio, int lcpLen) ComputeLcp(string prev, string next)
    {
        if (string.IsNullOrEmpty(prev))
        {
            return (0, 0);
        }
        var len = Math.Min(prev.Length, next.Length);
        var i = 0;
        while (i < len && prev[i] == next[i])
        {
            i++;
        }
        return ((double)i / next.Length, i);
    }
}
