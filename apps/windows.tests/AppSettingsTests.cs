using System.IO;
using AmbientTranslate.Windows.Settings;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

/// <summary>
/// A11 quality-profile settings contract: the file the broker reads
/// via --settings-file. Round-trip persistence, default-on-missing,
/// corrupt-file fallback, and the exact JSON shape the Rust side
/// resolves (settings::resolve_profile).
/// </summary>
public class AppSettingsTests : IDisposable
{
    private readonly string _backup;
    private readonly bool _hadOriginal;

    public AppSettingsTests()
    {
        var path = AppSettings.SettingsPath;
        _backup = path + ".test-backup";
        _hadOriginal = File.Exists(path);
        if (_hadOriginal)
        {
            File.Copy(path, _backup, overwrite: true);
        }
    }

    public void Dispose()
    {
        var path = AppSettings.SettingsPath;
        if (_hadOriginal)
        {
            File.Copy(_backup, path, overwrite: true);
            File.Delete(_backup);
        }
        else if (File.Exists(path))
        {
            File.Delete(path);
        }
    }

    private void Reset(string? initialContent)
    {
        var path = AppSettings.SettingsPath;
        if (initialContent is null)
        {
            if (File.Exists(path))
            {
                File.Delete(path);
            }
        }
        else
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, initialContent);
        }
    }

    [Fact]
    public void MissingFileLoadsDefaultProfile()
    {
        Reset(null);
        Assert.Equal(AppSettings.DefaultProfile, AppSettings.Load().QualityProfile);
    }

    [Fact]
    public void SavePersistsQualitySelectionByteExact()
    {
        Reset(null);
        new AppSettings { QualityProfile = AppSettings.QualityProfileValue }.Save();
        var json = File.ReadAllText(AppSettings.SettingsPath);
        Assert.Contains("\"qualityProfile\": \"quality\"", json);
        // Re-load sees the same selection (restart persistence).
        Assert.Equal(AppSettings.QualityProfileValue, AppSettings.Load().QualityProfile);
    }

    [Fact]
    public void SavePersistsDefaultSelection()
    {
        Reset(null);
        new AppSettings { QualityProfile = AppSettings.DefaultProfile }.Save();
        Assert.Contains("\"default\"", File.ReadAllText(AppSettings.SettingsPath));
        Assert.Equal(AppSettings.DefaultProfile, AppSettings.Load().QualityProfile);
    }

    [Fact]
    public void UnknownValuesFallBackToDefault()
    {
        Reset("{\"qualityProfile\":\"ultra\"}");
        Assert.Equal(AppSettings.DefaultProfile, AppSettings.Load().QualityProfile);
    }

    [Fact]
    public void CorruptFileNeverBlocksStartup()
    {
        Reset("{not json at all");
        Assert.Equal(AppSettings.DefaultProfile, AppSettings.Load().QualityProfile);
    }

    [Fact]
    public void ModelDirOverrideRoundTrips()
    {
        Reset(null);
        new AppSettings
        {
            QualityProfile = AppSettings.QualityProfileValue,
            QualityModelDir = "D:/models/madlad",
        }.Save();
        var s = AppSettings.Load();
        Assert.Equal(AppSettings.QualityProfileValue, s.QualityProfile);
        Assert.Equal("D:/models/madlad", s.QualityModelDir);
    }

    [Fact]
    public void BrokerSettingsArgNamesTheContractFile()
    {
        var arg = AppSettings.BrokerSettingsArg();
        Assert.Contains("--settings-file", arg);
        Assert.Contains(AppSettings.SettingsPath, arg);
    }
}
