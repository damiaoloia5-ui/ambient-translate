using System.IO;
using System.Runtime.InteropServices;

namespace AmbientTranslate.Windows.Ipc;

/// <summary>
/// Ensures the translation broker is running for the GUI's subtitle
/// path. Ownership rules (P0): the manager ENSURES a broker exists —
/// it reuses an already-running one (e.g. started by another client)
/// and NEVER kills the broker on GUI exit, because other consumers
/// (browser extension native-host) may share the machine's broker.
/// Crash policy: on a lost connection the caller may attempt ONE
/// automatic recovery (re-Ensure); a second failure surfaces as an
/// error state. No infinite restart loops.
///
/// The spawn uses CreateProcessW with a VERIFIED FIXED PATH and no
/// command line at all: the broker's no-args default is to serve the
/// standard pipe (runtime/broker main.rs). Nothing user-controlled
/// ever reaches the process creation (same P/Invoke style as the
/// WASAPI/UIA layers in this project).
/// </summary>
public sealed class BrokerProcessManager : IDisposable
{
    private readonly object _lock = new();
    private IntPtr _processHandle = IntPtr.Zero;

    public bool SpawnedByUs { get; private set; }

    /// <summary>True when a broker answers a health probe on the
    /// default pipe.</summary>
    public static async Task<bool> IsBrokerRespondingAsync(int timeoutMs = 900)
    {
        try
        {
            using var client = new BrokerPipeClient();
            await client.ConnectAsync(TimeSpan.FromMilliseconds(timeoutMs));
            await client.HealthAsync();
            return true;
        }
        catch
        {
            return false;
        }
    }

    /// <summary>
    /// Reuse the running broker if it answers; otherwise spawn one
    /// from the install (exe-relative) or repo (target/release)
    /// layout and wait until it answers. Throws on failure — callers
    /// map the message to human-readable text.
    /// </summary>
    public async Task EnsureRunningAsync(TimeSpan timeout, CancellationToken ct = default)
    {
        if (await IsBrokerRespondingAsync())
        {
            SpawnedByUs = false;
            return;
        }
        var exe = FindBrokerExecutable()
            ?? throw new IOException("翻译服务程序未找到（请重新安装）");
        lock (_lock)
        {
            if (_processHandle != IntPtr.Zero) return; // someone raced us
            _processHandle = StartProcessZeroArgs(exe);
            if (_processHandle == IntPtr.Zero)
            {
                throw new IOException("翻译服务启动失败，请重试");
            }
            SpawnedByUs = true;
        }
        var deadline = DateTime.UtcNow + timeout;
        while (DateTime.UtcNow < deadline)
        {
            ct.ThrowIfCancellationRequested();
            if (await IsBrokerRespondingAsync()) return;
            await Task.Delay(250, ct);
        }
        throw new TimeoutException("翻译服务启动超时，请重试");
    }

    /// <summary>Locate ambient-broker.exe: install layout first
    /// (exe-relative), then repo layout (target/release).</summary>
    public static string? FindBrokerExecutable()
    {
        var baseDir = AppContext.BaseDirectory;
        var local = Path.Combine(baseDir, "ambient-broker.exe");
        if (File.Exists(local)) return local;
        var dir = new DirectoryInfo(baseDir);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "Cargo.toml")))
        {
            dir = dir.Parent!;
        }
        var repo = dir?.FullName;
        if (repo is null) return null;
        var release = Path.Combine(repo, "target", "release", "ambient-broker.exe");
        return File.Exists(release) ? release : null;
    }

    /// <summary>
    /// P0 policy: disconnect our client but LEAVE the broker process
    /// alone (shared with other consumers). No kill — only release
    /// the tracking handle.
    /// </summary>
    public void Dispose()
    {
        lock (_lock)
        {
            if (_processHandle != IntPtr.Zero)
            {
                CloseHandle(_processHandle);
                _processHandle = IntPtr.Zero;
            }
        }
    }

    // ---- native process creation (fixed path, no command line) ----

    private static IntPtr StartProcessZeroArgs(string exePath)
    {
        var si = new STARTUPINFOW { cb = (uint)Marshal.SizeOf<STARTUPINFOW>() };
        // lpApplicationName = full path; lpCommandLine = null. The
        // child receives zero argv beyond its own image name.
        var ok = CreateProcessW(
            exePath,
            null,
            IntPtr.Zero, IntPtr.Zero,
            false,
            CREATE_NO_WINDOW,
            IntPtr.Zero,
            Path.GetDirectoryName(exePath),
            ref si,
            out var pi);
        if (!ok) return IntPtr.Zero;
        // Keep the process handle (for future lifecycle needs); the
        // thread handle is not needed.
        CloseHandle(pi.hThread);
        return pi.hProcess;
    }

    private const uint CREATE_NO_WINDOW = 0x08000000;

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct STARTUPINFOW
    {
        public uint cb;
        public string? lpReserved;
        public string? lpDesktop;
        public string? lpTitle;
        public uint dwX, dwY, dwXSize, dwYSize;
        public uint dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags;
        public short wShowWindow, cbReserved2;
        public IntPtr lpReserved2;
        public IntPtr hStdInput, hStdOutput, hStdError;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct PROCESS_INFORMATION
    {
        public IntPtr hProcess;
        public IntPtr hThread;
        public uint dwProcessId;
        public uint dwThreadId;
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CreateProcessW(
        string? lpApplicationName,
        string? lpCommandLine,
        IntPtr lpProcessAttributes,
        IntPtr lpThreadAttributes,
        bool bInheritHandles,
        uint dwCreationFlags,
        IntPtr lpEnvironment,
        string? lpCurrentDirectory,
        ref STARTUPINFOW lpStartupInfo,
        out PROCESS_INFORMATION lpProcessInformation);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool CloseHandle(IntPtr hObject);
}
