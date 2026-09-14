using AmbientTranslate.Windows.Shell;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

// SingleInstance tests share a global mutex; run sequentially.
[Collection("SingleInstance")]
public class SingleInstanceTests
{
    [Fact]
    public void First_instance_acquires()
    {
        using var guard = new SingleInstanceGuard();
        var acquired = guard.TryAcquire();
        Assert.True(acquired, "first TryAcquire must succeed");
        Assert.True(guard.IsPrimary);
    }

    [Fact]
    public void Second_instance_rejected_while_first_alive()
    {
        using var first = new SingleInstanceGuard();
        first.TryAcquire();
        using var second = new SingleInstanceGuard();
        var acquired = second.TryAcquire();
        Assert.False(acquired, "second instance must be rejected while primary holds the mutex");
        Assert.False(second.IsPrimary);
    }

    [Fact]
    public void Release_allows_next_instance()
    {
        var first = new SingleInstanceGuard();
        first.TryAcquire();
        first.Dispose();
        using var second = new SingleInstanceGuard();
        Assert.True(second.TryAcquire(), "after primary releases, next instance must acquire");
    }
}

[Collection("SingleInstance")]
public class AutoStartTests
{
    [Fact]
    public void Enable_then_disable_roundtrip()
    {
        var testExe = @"C:\test\ambient.exe";
        AutoStartManager.Enable(testExe);
        Assert.True(AutoStartManager.IsEnabled());
        AutoStartManager.Disable();
        Assert.False(AutoStartManager.IsEnabled());
    }
}

public class HotkeyTests
{
    [Fact]
    public void Conflict_error_code_1409_maps_to_message()
    {
        var err = new GlobalHotkeyManager.HotkeyError(1409,
            "Hotkey already registered by another application");
        Assert.Equal(1409, err.ErrorCode);
        Assert.Contains("already registered", err.Message);
    }
}
