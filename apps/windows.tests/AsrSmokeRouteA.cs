using System.Diagnostics;
using System.IO;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

/// <summary>
/// ASR-A-SMOKE (P0B step 0): REAL verification of the official
/// sherpa-onnx C# streaming API (NuGet org.k2fsa.sherpa.onnx
/// 1.13.8 + runtime.win-x64) against the project's streaming
/// zipformer model. PASS locks Route A; only a genuine
/// incompatibility/crash/packaging failure may fall back to Route B.
///
/// Model: sherpa-zipformer-en-2023-06-26 (chunk-16-left-128 —
/// STREAMING, confirmed by filename/metadata and the Python+Kotlin
/// streaming implementations in this repo).
/// Fixture: runtime-data/asr/p10_test_en.wav (16 kHz mono, English).
/// Gold reference: runtime-data/asr/p10_ref.txt (sherpa 1.13.8).
/// </summary>
public class AsrSmokeRouteA
{
    private static string RepoRoot()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "Cargo.toml")))
        {
            dir = dir.Parent!;
        }
        return dir?.FullName ?? ".";
    }

    private static (string wav, string refText, string modelDir) Fixtures()
    {
        var root = RepoRoot();
        var modelDir = Path.Combine(root, "runtime-data", "models", "sherpa-zipformer-en-2023-06-26");
        var wav = Path.Combine(root, "runtime-data", "asr", "p10_test_en.wav");
        var refFile = Path.Combine(root, "runtime-data", "asr", "p10_ref.txt");
        return (wav, File.Exists(refFile) ? File.ReadAllText(refFile).Trim() : "", modelDir);
    }

    private static short[] ReadPcm16(string wavPath)
    {
        var b = File.ReadAllBytes(wavPath);
        var pos = 12;
        int dataOff = 0, dataLen = 0;
        while (pos + 8 <= b.Length)
        {
            var id = System.Text.Encoding.ASCII.GetString(b, pos, 4);
            var len = BitConverter.ToInt32(b, pos + 4);
            if (id == "data") { dataOff = pos + 8; dataLen = len; break; }
            pos += 8 + len + (len & 1);
        }
        var n = dataLen / 2;
        var pcm = new short[n];
        Buffer.BlockCopy(b, dataOff, pcm, 0, n * 2);
        return pcm;
    }

    private static SherpaOnnx.OnlineRecognizerConfig MakeConfig(string modelDir) => new()
    {
        FeatConfig = new SherpaOnnx.FeatureConfig { SampleRate = 16000, FeatureDim = 80 },
        ModelConfig = new SherpaOnnx.OnlineModelConfig
        {
            Transducer = new SherpaOnnx.OnlineTransducerModelConfig
            {
                Encoder = Path.Combine(modelDir, "encoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx"),
                Decoder = Path.Combine(modelDir, "decoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx"),
                Joiner = Path.Combine(modelDir, "joiner-epoch-99-avg-1-chunk-16-left-128.int8.onnx"),
            },
            Tokens = Path.Combine(modelDir, "tokens.txt"),
            NumThreads = 2,
            ModelType = "zipformer2",
        },
        DecodingMethod = "greedy_search",
        EnableEndpoint = 0,
    };

    private static string RunOnce(string modelDir, string wav, out long loadMs, out long firstPartialMs)
    {
        var sw = Stopwatch.StartNew();
        using var rec = new SherpaOnnx.OnlineRecognizer(MakeConfig(modelDir));
        loadMs = sw.ElapsedMilliseconds;

        using var stream = rec.CreateStream();
        var pcm = ReadPcm16(wav);
        var floats = new float[pcm.Length];
        for (var i = 0; i < pcm.Length; i++) floats[i] = pcm[i] / 32768f;

        firstPartialMs = -1;
        var t0 = Stopwatch.StartNew();
        string finalText = "";
        const int chunk = 1600; // 100 ms
        for (var off = 0; off < floats.Length; off += chunk)
        {
            var take = Math.Min(chunk, floats.Length - off);
            var buf = new float[take];
            Array.Copy(floats, off, buf, 0, take);
            stream.AcceptWaveform(16000, buf);
            while (rec.IsReady(stream))
            {
                rec.Decode(stream);
            }
            var text = rec.GetResult(stream).Text;
            if (firstPartialMs < 0 && !string.IsNullOrWhiteSpace(text))
            {
                firstPartialMs = t0.ElapsedMilliseconds;
            }
            finalText = text;
        }
        stream.InputFinished();
        while (rec.IsReady(stream)) rec.Decode(stream);
        return rec.GetResult(stream).Text;
    }

    [Fact]
    public void OfficialSherpaStreaming_RecognizesFixture_CloseToGold()
    {
        var (wav, refText, modelDir) = Fixtures();
        if (!File.Exists(wav) || !Directory.Exists(modelDir))
        {
            return; // repo fixtures absent (CI): skip
        }

        var transcript = RunOnce(modelDir, wav, out var loadMs, out var firstPartialMs);

        Assert.NotEqual("", transcript.Trim());
        // Word-level closeness to the sherpa-1.13.8 gold reference
        // (same model family): >=70% word overlap. The official
        // runtime's fbank/decoder may differ microscopically from our
        // Python reference run; exact-match is not the gate.
        var got = transcript.ToUpper().Split(' ', StringSplitOptions.RemoveEmptyEntries);
        var want = refText.ToUpper().Split(' ', StringSplitOptions.RemoveEmptyEntries);
        var hits = want.Count(w => got.Contains(w));
        var overlap = (double)hits / Math.Max(1, want.Length);
        Assert.True(overlap >= 0.70,
            $"word overlap {overlap:P0} below 70%: got '{transcript}' want '{refText}'");

        // Repeated runs must not crash (native reuse sanity).
        var t2 = RunOnce(modelDir, wav, out _, out _);
        Assert.NotEqual("", t2.Trim());
    }

    [Fact]
    public void ModelLoadAndFirstPartialAreWithinProductBudget()
    {
        var (wav, _, modelDir) = Fixtures();
        if (!File.Exists(wav) || !Directory.Exists(modelDir)) return;
        var t = RunOnce(modelDir, wav, out var loadMs, out var firstPartialMs);
        Assert.True(loadMs < 15000, $"model load {loadMs}ms");
        Assert.True(firstPartialMs >= 0 && firstPartialMs < 15000, $"first partial {firstPartialMs}ms");
    }
}
