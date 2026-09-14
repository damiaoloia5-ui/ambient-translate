using System.Windows;
using AmbientTranslate.Windows.Overlay;
using AmbientTranslate.Windows.Shell;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

public class HotkeyStaTests
{
    [StaFact]
    public void Register_unregister_lifecycle()
    {
        var window = new Window();
        window.Show();
        try
        {
            using var hotkeys = new GlobalHotkeyManager(window);
            Assert.Equal(0, hotkeys.ActiveCount);

            // Ctrl+Alt+T (0x54 = 'T').
            var (id, err) = hotkeys.Register(
                GlobalHotkeyManager.MOD_CONTROL | GlobalHotkeyManager.MOD_ALT, 0x54,
                () => { });
            if (err is not null)
            {
                // Another app may own it; verify conflict is observable.
                Assert.Equal(1409, err.ErrorCode);
                return;
            }
            Assert.True(id > 0);
            Assert.Equal(1, hotkeys.ActiveCount);

            // Same combo again: our own id differs but OS rejects if
            // another instance took it — in the same process, RegisterHotKey
            // with the same hwnd+combo creates a separate id (different id
            // slot). What we verify: release works.
            Assert.True(hotkeys.Unregister(id));
            Assert.Equal(0, hotkeys.ActiveCount);
        }
        finally
        {
            window.Close();
        }
    }

    [StaFact]
    public void Dispose_releases_all()
    {
        var window = new Window();
        window.Show();
        try
        {
            var hotkeys = new GlobalHotkeyManager(window);
            var (id, _) = hotkeys.Register(GlobalHotkeyManager.MOD_ALT, 0x74, () => { });
            if (id > 0)
            {
                Assert.Equal(1, hotkeys.ActiveCount);
                hotkeys.Dispose();
                Assert.Equal(0, hotkeys.ActiveCount);
            }
        }
        finally
        {
            window.Close();
        }
    }

    [StaFact]
    public void Tray_show_hide_lifecycle()
    {
        var window = new Window();
        window.Show();
        try
        {
            using var tray = new TrayIconManager();
            Assert.False(tray.IsVisible);
            tray.Show(window, () => { }, () => { });
            Assert.True(tray.IsVisible);
            tray.Hide();
            Assert.False(tray.IsVisible);
        }
        finally
        {
            window.Close();
        }
    }
}
