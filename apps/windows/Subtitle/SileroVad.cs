// Silero VAD (P6 DEFAULT per the VAD matrix decision, docs/evidence
// p6/p6-vad-matrix-2026-09-21.json): ONNX inference via the same
// Microsoft.ML.OnnxRuntime dependency as the OCR path. Model:
// silero-vad.onnx (MIT, license matrix line 32; pip artifact).
//
// Interface matches EnergyVad (drop-in): Process(samples, rate, nowMs)
// -> voiced?. The model is stateful (LSTM state carried between
// chunks); Reset() restores the initial state on device changes.

using Microsoft.ML.OnnxRuntime;
using Microsoft.ML.OnnxRuntime.Tensors;

namespace AmbientTranslate.Windows.Subtitle;

public sealed class SileroVad : IVad, IDisposable
{
    private readonly InferenceSession _session;
    private readonly float[] _state = new float[2 * 1 * 128];
    private readonly long[] _srScalar = new long[1];
    private double _threshold;
    private readonly int _hangoverMs;
    private long _lastVoiceMs;
    private bool _everVoiced;
    private bool _disposed;

    // Silero expects 512 NEW samples per inference at 16kHz, but the
    // model input is 576 = 64 context + 512 audio (the reference
    // wrapper prepends the trailing 64 samples of the previous input
    // as context; without it probabilities collapse to ~0.002).
    private const int NewSamples = 512;
    private const int ContextSamples = 64;
    private readonly float[] _pending = new float[NewSamples];
    private int _pendingCount;
    private readonly float[] _context = new float[ContextSamples];

    public SileroVad(string modelPath, double threshold = 0.5, int hangoverMs = 300,
        int sampleRate = 16000)
    {
        _session = new InferenceSession(modelPath);
        _srScalar[0] = sampleRate;
        _threshold = threshold;
        _hangoverMs = hangoverMs;
    }

    public double Threshold
    {
        get => _threshold;
        set => _threshold = value;
    }

    /// <summary>Reset the LSTM state and context (device change /
    /// stream restart).</summary>
    public void Reset()
    {
        Array.Clear(_state, 0, _state.Length);
        _pendingCount = 0;
        Array.Clear(_context, 0, _context.Length);
        _everVoiced = false;
        _lastVoiceMs = 0;
    }

    /// <summary>Last inference probability (diagnostics; also lets
    /// tests calibrate the threshold against real speech).</summary>
    public double LastProbability { get; private set; }

    public bool Process(ReadOnlySpan<short> samples, uint sampleRate, long nowMs)
    {
        // Accumulate into 512-sample chunks; trailing samples carry to
        // the next call (the ring buffer upstream feeds continuous PCM).
        var maxProb = 0.0;
        foreach (var s in samples)
        {
            _pending[_pendingCount++] = s / 32768f;
            if (_pendingCount == NewSamples)
            {
                maxProb = Math.Max(maxProb, Infer());
                _pendingCount = 0;
            }
        }
        LastProbability = maxProb;

        var voiced = maxProb >= _threshold;
        if (voiced)
        {
            _lastVoiceMs = nowMs;
            _everVoiced = true;
            return true;
        }
        // Hangover: keep the segment open briefly after the last
        // voiced chunk so word-final energy dips don't fragment.
        // Before any voice was ever seen, silence stays silent.
        return _everVoiced && nowMs - _lastVoiceMs < _hangoverMs;
    }

    private double Infer()
    {
        // Build the 576-sample input: 64 context + 512 new.
        var input = new DenseTensor<float>(new[] { 1, ContextSamples + NewSamples });
        for (var i = 0; i < ContextSamples; i++)
        {
            input[0, i] = _context[i];
        }
        for (var i = 0; i < NewSamples; i++)
        {
            input[0, ContextSamples + i] = _pending[i];
        }
        var state = new DenseTensor<float>(new[] { 2, 1, 128 });
        for (var i = 0; i < _state.Length; i++)
        {
            // flat [2,1,128] -> strided
            state[i / 128, (i % 128) / 128, i % 128] = _state[i];
        }
        // sr is a RANK-0 INT64 SCALAR in the v5 graph. Passing a [1]
        // tensor silently corrupts the model (probabilities stay ~0.03
        // on loud speech — found via the P0F E2E pump bisect,
        // 2026-09-29). DenseTensor with empty dimensions = scalar.
        var sr = new DenseTensor<long>(
            new[] { _srScalar[0] }, Array.Empty<int>());
        var inputs = new List<NamedOnnxValue>
        {
            NamedOnnxValue.CreateFromTensor("input", input),
            NamedOnnxValue.CreateFromTensor("state", state),
            NamedOnnxValue.CreateFromTensor("sr", sr),
        };
        using var results = _session.Run(inputs);
        var output = results.First(r => r.Name == "output").AsTensor<float>();
        var stateN = results.First(r => r.Name == "stateN").AsTensor<float>();
        // Carry the new LSTM state (shape [2,1,128]) into the flat array.
        for (var i = 0; i < 2; i++)
        for (var j = 0; j < 1; j++)
        for (var k = 0; k < 128; k++)
        {
            _state[i * 128 + j * 128 + k] = stateN[i, j, k];
        }
        // Update the context: trailing ContextSamples of the input.
        for (var i = 0; i < ContextSamples; i++)
        {
            _context[i] = _pending[NewSamples - ContextSamples + i];
        }
        return output[0, 0];
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _session.Dispose();
    }
}
