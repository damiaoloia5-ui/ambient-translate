// VAD selection for the Windows subtitle runtime. Silero is the
// DEFAULT (VAD-matrix decision 2026-09-21: fragmentation 1.0 vs
// energy 11.4 intervals/utterance); EnergyVad is the FALLBACK when
// the Silero model file is absent (zero-dependency path).

namespace AmbientTranslate.Windows.Subtitle;

/// <summary>
/// VAD interface shared by SileroVad (DEFAULT) and EnergyVad
/// (FALLBACK). Both implement the same streaming contract.
/// </summary>
public interface IVad
{
    /// <summary>Feed PCM samples; returns true while speech is
    /// detected (including the hangover window).</summary>
    bool Process(ReadOnlySpan<short> samples, uint sampleRate, long nowMs);

    /// <summary>Reset internal state (device change / restart).</summary>
    void Reset();
}

/// <summary>
/// Creates the runtime VAD: Silero when the model exists, EnergyVad
/// otherwise. The DEFAULT path never silently degrades - callers can
/// check which engine is active.
/// </summary>
public static class VadFactory
{
    public static string SileroModelPath(string repoRoot) =>
        System.IO.Path.Combine(repoRoot, "runtime-data", "models", "silero-vad", "silero_vad.onnx");

    /// Installed-layout model location (MSI / staged release): the
    /// model ships next to the exe under models\silero-vad\.
    public static string InstalledSileroModelPath() =>
        System.IO.Path.Combine(AppContext.BaseDirectory, "models", "silero-vad", "silero_vad.onnx");

    public sealed record VadSelection(IVad Vad, string EngineName, bool IsDefault);

    public static VadSelection Create(string? repoRoot = null)
    {
        // Installed layout first (exe-relative), then the repo layout.
        var installed = InstalledSileroModelPath();
        var model = System.IO.File.Exists(installed)
            ? installed
            : SileroModelPath(repoRoot ?? DefaultRepoRoot());
        if (System.IO.File.Exists(model))
        {
            try
            {
                return new VadSelection(new SileroVad(model), "silero-vad", true);
            }
            catch
            {
                // Model present but failed to load: fall through to energy.
            }
        }
        return new VadSelection(new EnergyVad(), "energy-vad", false);
    }

    private static string DefaultRepoRoot()
    {
        var dir = new System.IO.DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !dir.Name.Equals("apps", StringComparison.OrdinalIgnoreCase))
            dir = dir.Parent;
        return dir?.Parent?.FullName ?? ".";
    }
}
