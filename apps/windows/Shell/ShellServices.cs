using MenuItem = System.Windows.Controls.MenuItem;
// P4.2 completion: single-instance guard, tray icon lifecycle, global
// hotkey register/unregister/conflict, and explicit (opt-in)
// auto-start. Per plan: "单实例/托盘/显式开机自启，热键冲突/释放可观察".

using System.IO;
using System.IO.Pipes;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using Hardcodet.Wpf.TaskbarNotification;
using TaskbarNotification = Hardcodet.Wpf.TaskbarNotification.TaskbarIcon;

namespace AmbientTranslate.Windows.Shell;

public sealed class SingleInstanceGuard : IDisposable
{
    private Mutex? _mutex;
    public bool IsPrimary { get; private set; }
    public const string MutexName = "AmbientTranslate-SingleInstance-3f7a9b";

    /// <summary>Try to become the primary instance.</summary>
    public bool TryAcquire()
    {
        _mutex = new Mutex(initiallyOwned: true, MutexName, out var createdNew);
        IsPrimary = createdNew;
        return createdNew;
    }

    /// <summary>Notify the primary instance that a second launch was attempted.</summary>
    public static void SignalExisting()
    {
        try
        {
            using var client = new NamedPipeClientStream(".", "ambient-translate-single-instance",
                PipeDirection.Out);
            client.Connect(500);
            using var writer = new StreamWriter(client) { AutoFlush = true };
            writer.WriteLine("activate");
        }
        catch
        {
            // Primary not listening (not started yet or crashed): ignore.
        }
    }

    /// <summary>Listen for second-instance signals (primary only).</summary>
    public static async Task ListenForSignals(Action onActivate, CancellationToken ct)
    {
        while (!ct.IsCancellationRequested)
        {
            try
            {
                using var server = new NamedPipeServerStream("ambient-translate-single-instance",
                    PipeDirection.In);
                await server.WaitForConnectionAsync(ct);
                using var reader = new StreamReader(server);
                var line = await reader.ReadLineAsync(ct);
                if (line == "activate")
                {
                    onActivate();
                }
            }
            catch (OperationCanceledException)
            {
                break;
            }
            catch
            {
                // Pipe errors: retry after brief pause.
                await Task.Delay(200, ct);
            }
        }
    }

    public void Dispose()
    {
        if (IsPrimary)
        {
            try { _mutex?.ReleaseMutex(); } catch (ApplicationException) { /* not owner */ }
        }
        _mutex?.Dispose();
    }
}

/// <summary>
/// Global hotkey registration via RegisterHotKey with observable
/// conflict detection and clean release.
/// </summary>
public sealed class GlobalHotkeyManager : IDisposable
{
    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool RegisterHotKey(IntPtr hWnd, int id, uint fsModifiers, uint vk);

    [DllImport("user32.dll")]
    private static extern bool UnregisterHotKey(IntPtr hWnd, int id);

    public const uint MOD_ALT = 0x1;
    public const uint MOD_CONTROL = 0x2;
    public const uint MOD_SHIFT = 0x4;
    public const uint MOD_WIN = 0x8;
    public const uint MOD_NOREPEAT = 0x4000;

    private readonly IntPtr _hwnd;
    private readonly Dictionary<int, Action> _handlers = new();
    private int _nextId = 0xA000;

    public sealed record HotkeyError(int ErrorCode, string Message);

    public GlobalHotkeyManager(Window window)
    {
        _hwnd = new System.Windows.Interop.WindowInteropHelper(window).Handle;
    }

    /// <summary>
    /// Register a hotkey. Returns (id, null) on success or (0, error)
    /// when the combination is already taken.
    /// </summary>
    public (int id, HotkeyError? error) Register(uint modifiers, uint vk, Action handler)
    {
        var id = _nextId++;
        if (!RegisterHotKey(_hwnd, id, modifiers | MOD_NOREPEAT, vk))
        {
            var gle = Marshal.GetLastWin32Error();
            var msg = gle switch
            {
                1409 => "Hotkey already registered by another application",
                _ => $"RegisterHotKey failed (GLE={gle})"
            };
            return (0, new HotkeyError(gle, msg));
        }
        _handlers[id] = handler;
        return (id, null);
    }

    /// <summary>Unregister and release one hotkey.</summary>
    public bool Unregister(int id)
    {
        _handlers.Remove(id);
        return UnregisterHotKey(_hwnd, id);
    }

    /// <summary>Called from the window's WndProc hook.</summary>
    public void HandleWndProc(int wParam)
    {
        if (_handlers.TryGetValue(wParam, out var handler))
        {
            handler();
        }
    }

    public int ActiveCount => _handlers.Count;

    public void Dispose()
    {
        foreach (var id in _handlers.Keys.ToList())
        {
            UnregisterHotKey(_hwnd, id);
        }
        _handlers.Clear();
    }
}

/// <summary>Explicit (opt-in) auto-start via Run registry key.</summary>
public static class AutoStartManager
{
    private const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string ValueName = "AmbientTranslate";

    public static bool IsEnabled()
    {
        using var key = Microsoft.Win32.Registry.CurrentUser.OpenSubKey(RunKey);
        return key?.GetValue(ValueName) is not null;
    }

    /// <summary>Explicitly enable auto-start (user action required).</summary>
    public static void Enable(string exePath)
    {
        using var key = Microsoft.Win32.Registry.CurrentUser.CreateSubKey(RunKey);
        key?.SetValue(ValueName, $"\"{exePath}\"");
    }

    public static void Disable()
    {
        using var key = Microsoft.Win32.Registry.CurrentUser.OpenSubKey(RunKey, writable: true);
        key?.DeleteValue(ValueName, throwOnMissingValue: false);
    }
}

/// <summary>Tray icon lifecycle (requires Hardcodet.Wpf.TaskbarNotification NuGet).</summary>
public sealed class TrayIconManager : IDisposable
{
    private TaskbarNotification? _tray;

    public bool IsVisible => _tray is not null;

    public void Show(Window owner, Action onShowWindow, Action onExit)
    {
        if (_tray is not null)
        {
            return;
        }
        var menu = new System.Windows.Controls.ContextMenu();

        var showItem = new MenuItem { Header = "显示主窗口" };
        showItem.Click += (_, _) => onShowWindow();
        menu.Items.Add(showItem);

        var exitItem = new MenuItem { Header = "退出" };
        exitItem.Click += (_, _) => onExit();
        menu.Items.Add(exitItem);

        _tray = new TaskbarNotification
        {
            ToolTipText = "Ambient Translate",
            ContextMenu = menu,
        };
        _tray.TrayLeftMouseUp += (_, _) => onShowWindow();
    }

    public void Hide()
    {
        _tray?.Dispose();
        _tray = null;
    }

    public void Dispose() => Hide();
}
