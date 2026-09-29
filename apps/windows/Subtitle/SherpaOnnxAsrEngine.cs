using System.Diagnostics;
using System.IO;

namespace AmbientTranslate.Windows.Subtitle;

/// <summary>
/// Native streaming ASR via the OFFICIAL sherpa-onnx C# API
/// (NuGet org.k2fsa.sherpa.onnx 1.13.8 + runtime.win-x64). Locked by
/// the ASR-A-SMOKE gate (2026-09-28): the project's streaming
/// zipformer model recognizes the English fixture at >=70% word
/// overlap with the sherpa-1.13.8 gold reference, repeat runs
/// stable, load < 15 s. Model resolution mirrors VadFactory:
/// install layout (models\ next to the exe) first, repo layout
/// second.
/// </summary>
public sealed class SherpaOnnxAsrEngine : IAsrEngine
{
    private readonly SherpaOnnx.OnlineRecognizer _recognizer;
    private SherpaOnnx.OnlineStream? _stream;
    private string _lastPartial = "";

    public event Action<string>? PartialTranscript;
    public event Action<string>? FinalTranscript;

    public long ModelLoadMs { get; }

    public SherpaOnnxAsrEngine()
    {
        var modelDir = FindModelDir()
            ?? throw new IOException("语音识别模型未找到（请重新安装）");
        var sw = Stopwatch.StartNew();
        _recognizer = new SherpaOnnx.OnlineRecognizer(BuildConfig(modelDir));
        ModelLoadMs = sw.ElapsedMilliseconds;
    }

    private static SherpaOnnx.OnlineRecognizerConfig BuildConfig(string modelDir) => new()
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

    public static string? FindModelDir()
    {
        // Install layout: models\asr\ (zipformer + tokens, as staged
        // for the MSI); repo layout under runtime-data.
        var baseDir = AppContext.BaseDirectory;
        var installed = Path.Combine(baseDir, "models", "asr");
        if (File.Exists(Path.Combine(installed, "tokens.txt"))) return installed;
        var dir = new DirectoryInfo(baseDir);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "Cargo.toml")))
        {
            dir = dir.Parent!;
        }
        var repo = dir?.FullName;
        if (repo is null) return null;
        var repoModel = Path.Combine(repo, "runtime-data", "models", "sherpa-zipformer-en-2023-06-26");
        return File.Exists(Path.Combine(repoModel, "tokens.txt")) ? repoModel : null;
    }

    public void StartSession()
    {
        _stream?.Dispose();
        _stream = _recognizer.CreateStream();
        _lastPartial = "";
    }

    public void FeedPcm(ReadOnlySpan<short> pcm16k)
    {
        var stream = _stream;
        if (stream is null) return;
        var floats = new float[pcm16k.Length];
        for (var i = 0; i < pcm16k.Length; i++)
        {
            floats[i] = pcm16k[i] / 32768f;
        }
        stream.AcceptWaveform(16000, floats);
        while (_recognizer.IsReady(stream))
        {
            _recognizer.Decode(stream);
        }
        var text = _recognizer.GetResult(stream).Text;
        if (!string.IsNullOrWhiteSpace(text) && text != _lastPartial)
        {
            _lastPartial = text;
            PartialTranscript?.Invoke(text);
        }
    }

    public void EndSession()
    {
        var stream = _stream;
        if (stream is null) return;
        stream.InputFinished();
        while (_recognizer.IsReady(stream))
        {
            _recognizer.Decode(stream);
        }
        var text = _recognizer.GetResult(stream).Text;
        FinalTranscript?.Invoke(text);
        _recognizer.Reset(stream);
        _stream = null;
        stream.Dispose();
        _lastPartial = "";
    }

    public void Dispose()
    {
        _stream?.Dispose();
        _stream = null;
        _recognizer.Dispose();
    }
}

/// <summary>Production factory (DI seam; no fake modes exist).</summary>
public sealed class SherpaOnnxAsrEngineFactory : IAsrEngineFactory
{
    public IAsrEngine Create() => new SherpaOnnxAsrEngine();
}
