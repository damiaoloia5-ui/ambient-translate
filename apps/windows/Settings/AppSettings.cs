using System.IO;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace AmbientTranslate.Windows.Settings;

/// <summary>
/// Persisted desktop settings (A11 quality-profile closure). The file
/// is the CONTRACT with the Rust broker: launching the broker with
/// {@code --settings-file <path>} makes it activate the QUALITY
/// profile (MADLAD-400-3B: model + tokenizer + protected-span codec)
/// when {@code qualityProfile} is "quality". Default is the OPUS-MT
/// interactive profile. Persistence is plain JSON under %APPDATA% so
/// it survives app and broker restarts.
/// </summary>
public sealed class AppSettings
{
    public const string DefaultProfile = "default";
    public const string QualityProfileValue = "quality";

    private static readonly JsonSerializerOptions Options = new()
    {
        WriteIndented = true,
    };

    /// <summary>"default" (OPUS, fast) or "quality" (MADLAD-400, slower).</summary>
    public string QualityProfile { get; set; } = DefaultProfile;

    /// <summary>Optional absolute MADLAD model dir override; empty = repo default.</summary>
    public string QualityModelDir { get; set; } = "";

    public static string SettingsDirectory =>
        Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
            "ambient-translate");

    public static string SettingsPath => Path.Combine(SettingsDirectory, "settings.json");

    public static AppSettings Load()
    {
        try
        {
            if (!File.Exists(SettingsPath))
            {
                return new AppSettings();
            }
            var node = JsonNode.Parse(File.ReadAllText(SettingsPath));
            return new AppSettings
            {
                QualityProfile = node?["qualityProfile"]?.GetValue<string>() is { } p
                    && p == QualityProfileValue ? QualityProfileValue : DefaultProfile,
                QualityModelDir = node?["qualityModelDir"]?.GetValue<string>() ?? "",
            };
        }
        catch (Exception ex) when (ex is IOException or JsonException or UnauthorizedAccessException)
        {
            // Unreadable settings never block startup: DEFAULT profile.
            return new AppSettings();
        }
    }

    public void Save()
    {
        Directory.CreateDirectory(SettingsDirectory);
        var node = new JsonObject
        {
            ["qualityProfile"] = QualityProfile,
        };
        if (!string.IsNullOrWhiteSpace(QualityModelDir))
        {
            node["qualityModelDir"] = QualityModelDir;
        }
        File.WriteAllText(SettingsPath, node.ToJsonString(Options));
    }

    /// <summary>The broker launch argument that consumes this file.</summary>
    public static string BrokerSettingsArg() => $"--settings-file \"{SettingsPath}\"";
}
