// Windows.Graphics.Capture adapter (P5): real window pixel capture via
// Direct3D11CaptureFramePool. Frames are copied GPU->CPU with
// SoftwareBitmap.CreateCopyFromSurfaceAsync (WinRT-managed copy — no
// raw ID3D11DeviceContext vtable calls) and returned as GDI+ Bitmaps
// for the OCR fallback path.
//
// Lifecycle contract (docs/08 P5): Stop() invalidates the epoch so
// stale frames/replies are rejected downstream, and releases session,
// frame pool, and the D3D device. ItemClosed (window closed) triggers
// the same teardown so a closed window's old translation can never
// reappear.

using System.Runtime.InteropServices;
using Windows.Graphics.Capture;
using Windows.Graphics.DirectX;
using Windows.Graphics.DirectX.Direct3D11;
using Windows.Graphics.Imaging;

namespace AmbientTranslate.Windows.Screen;

public sealed class GraphicsCaptureAdapter : IDisposable
{
    // ------------------------------------------------------------------
    // Interop (minimal, stable surface)
    // ------------------------------------------------------------------

    [DllImport("d3d11.dll", ExactSpelling = true)]
    private static extern int D3D11CreateDevice(
        IntPtr pAdapter, int driverType, IntPtr software, uint flags,
        IntPtr pFeatureLevels, uint featureLevelsCount, uint sdkVersion,
        out IntPtr device, out int featureLevel, out IntPtr context);

    [DllImport("d3d11.dll", ExactSpelling = true,
        EntryPoint = "CreateDirect3D11DeviceFromDXGIDevice")]
    private static extern int CreateDirect3D11DeviceFromDXGIDevice(
        IntPtr dxgiDevice, out IntPtr graphicsDevice);

    [ComImport]
    [Guid("3628E81B-3CAC-4C60-B7F4-23CE0E0C3356")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IGraphicsCaptureItemInterop
    {
        IntPtr CreateForWindow(IntPtr window, ref Guid iid);
        IntPtr CreateForMonitor(IntPtr monitor, ref Guid iid);
    }

    // ------------------------------------------------------------------
    // State
    // ------------------------------------------------------------------

    /// <summary>Monotonic epoch; incremented on Stop/window-close so
    /// frames and downstream replies from a dead capture are rejected.</summary>
    public int Epoch { get; private set; }
    public bool IsRunning { get; private set; }

    /// <summary>Fired (off the lock) when capture ends: "stopped",
    /// "item-closed", "frame-pool-error".</summary>
    public event Action<string>? Closed;

    private readonly IntPtr _hwnd;
    private IntPtr _d3dDevice;
    private IntPtr _d3dContext;
    private IDirect3DDevice? _winrtDevice;
    private GraphicsCaptureItem? _item;
    private Direct3D11CaptureFramePool? _framePool;
    private GraphicsCaptureSession? _session;
    private readonly object _sync = new();
    private bool _framesPending;
    private bool _disposed;

    [DllImport("user32.dll")]
    private static extern IntPtr MonitorFromWindow(IntPtr hwnd, uint flags);

    private readonly bool _monitorMode;

    private GraphicsCaptureAdapter(IntPtr handle, bool monitorMode)
    {
        _hwnd = handle;
        _monitorMode = monitorMode;
    }

    public GraphicsCaptureAdapter(IntPtr hwnd) : this(hwnd, false)
    {
    }

    /// <summary>Monitor capture (whole screen, DWM-composited): frames
    /// cover the monitor containing the given window.</summary>
    public static GraphicsCaptureAdapter CreateForMonitorOfWindow(IntPtr hwnd) =>
        new(MonitorFromWindow(hwnd, 1 /*MONITOR_DEFAULTTONEAREST*/), true);

    // ------------------------------------------------------------------
    // Start / stop
    // ------------------------------------------------------------------

    public bool Start()
    {
        lock (_sync)
        {
            if (IsRunning) return true;

            var hr = D3D11CreateDevice(
                IntPtr.Zero, 1 /*HARDWARE*/, IntPtr.Zero, 0,
                IntPtr.Zero, 0, 7 /*D3D11_SDK_VERSION*/,
                out _d3dDevice, out _, out _d3dContext);
            if (hr != 0)
            {
                hr = D3D11CreateDevice(
                    IntPtr.Zero, 2 /*WARP*/, IntPtr.Zero, 0,
                    IntPtr.Zero, 0, 7,
                    out _d3dDevice, out _, out _d3dContext);
                if (hr != 0) return false;
            }

            hr = CreateDirect3D11DeviceFromDXGIDevice(_d3dDevice, out var devAbi);
            if (hr != 0) return false;
            try
            {
                _winrtDevice = WinRT.MarshalInterface<IDirect3DDevice>.FromAbi(devAbi);
            }
            finally
            {
                Marshal.Release(devAbi);
            }

            var interop = GraphicsCaptureItem.As<IGraphicsCaptureItemInterop>();
            var iid = new Guid("79C3F95B-31F7-4EC2-A464-632EF5D30760");
            var itemAbi = _monitorMode
                ? interop.CreateForMonitor(_hwnd, ref iid)
                : interop.CreateForWindow(_hwnd, ref iid);
            if (itemAbi == IntPtr.Zero) return false;
            try
            {
                _item = GraphicsCaptureItem.FromAbi(itemAbi);
            }
            finally
            {
                Marshal.Release(itemAbi);
            }
            _item.Closed += (sender, args) => Teardown("item-closed");

            // CreateFreeThreaded: FrameArrived fires on a threadpool
            // thread, no DispatcherQueue needed on the caller (the
            // non-free-threaded pool silently never delivers events on
            // threads without one).
            _framePool = Direct3D11CaptureFramePool.CreateFreeThreaded(
                _winrtDevice,
                DirectXPixelFormat.B8G8R8A8UIntNormalized,
                2, _item.Size);
            _framePool.FrameArrived += OnFrameArrived;
            _session = _framePool.CreateCaptureSession(_item);
            _session.StartCapture();

            IsRunning = true;
            return true;
        }
    }

    private void OnFrameArrived(Direct3D11CaptureFramePool sender, object? args)
    {
        Volatile.Write(ref _framesPending, true);
    }

    /// <summary>Stop capture: epoch++ (stale rejection downstream) and
    /// release session, frame pool, device. Idempotent.</summary>
    public void Stop()
    {
        lock (_sync)
        {
            if (!IsRunning && _framePool is null && _item is null) return;
            Teardown("stopped");
        }
    }

    private void Teardown(string reason)
    {
        IsRunning = false;
        Epoch++;
        Volatile.Write(ref _framesPending, false);
        if (_session is not null)
        {
            _session.Dispose();
            _session = null;
        }
        if (_framePool is not null)
        {
            _framePool.FrameArrived -= OnFrameArrived;
            _framePool.Dispose();
            _framePool = null;
        }
        _item = null;
        _winrtDevice = null;
        if (_d3dContext != IntPtr.Zero)
        {
            Marshal.Release(_d3dContext);
            _d3dContext = IntPtr.Zero;
        }
        if (_d3dDevice != IntPtr.Zero)
        {
            Marshal.Release(_d3dDevice);
            _d3dDevice = IntPtr.Zero;
        }
        Closed?.Invoke(reason);
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        Stop();
        GC.SuppressFinalize(this);
    }

    // ------------------------------------------------------------------
    // Frame extraction
    // ------------------------------------------------------------------

    /// <summary>
    /// Extract the latest pending frame as a GDI+ Bitmap (physical
    /// pixels, BGRA). Returns null when no new frame is pending or
    /// capture is not running. Caller owns the Bitmap. Throws nothing:
    /// GPU-copy failures return null and stop the adapter.
    /// </summary>
    public async Task<Bitmap?> TryGetFrameAsync()
    {
        Direct3D11CaptureFramePool? pool;
        lock (_sync)
        {
            if (!IsRunning || _framePool is null || !Volatile.Read(ref _framesPending))
                return null;
            Volatile.Write(ref _framesPending, false);
            pool = _framePool;
        }

        try
        {
            using var frame = pool.TryGetNextFrame();
            if (frame is null) return null;
            var w = (int)frame.ContentSize.Width;
            var h = (int)frame.ContentSize.Height;
            if (w <= 0 || h <= 0) return null;

            // GPU -> CPU copy managed entirely by WinRT.
            var software = await SoftwareBitmap.CreateCopyFromSurfaceAsync(frame.Surface);
            if (software.BitmapPixelFormat != BitmapPixelFormat.Bgra8)
            {
                software = SoftwareBitmap.Convert(software, BitmapPixelFormat.Bgra8);
            }

            var rowBytes = 4 * w;
            var managed = new byte[rowBytes * h];
            software.CopyToBuffer(
                global::System.Runtime.InteropServices.WindowsRuntime
                    .WindowsRuntimeBufferExtensions.AsBuffer(managed));

            var bmp = new Bitmap(w, h, System.Drawing.Imaging.PixelFormat.Format32bppArgb);
            var data = bmp.LockBits(
                new System.Drawing.Rectangle(0, 0, w, h),
                System.Drawing.Imaging.ImageLockMode.WriteOnly,
                System.Drawing.Imaging.PixelFormat.Format32bppArgb);
            try
            {
                for (var y = 0; y < h; y++)
                {
                    Marshal.Copy(managed, y * rowBytes, data.Scan0 + y * data.Stride, rowBytes);
                }
            }
            finally
            {
                bmp.UnlockBits(data);
            }
            return bmp;
        }
        catch
        {
            Teardown("frame-pool-error");
            return null;
        }
    }

    /// <summary>True when at least one frame is pending extraction.</summary>
    public bool HasPendingFrame => Volatile.Read(ref _framesPending) && IsRunning;
}
