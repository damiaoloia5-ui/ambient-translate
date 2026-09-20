// P6.1 WASAPI endpoint loopback capture: real audio from the Windows
// playback endpoint into the bounded PCM ring buffer. No disk writes.
// The capture runs on a dedicated thread and stops cleanly on Dispose.

using System.Runtime.InteropServices;

namespace AmbientTranslate.Windows.Subtitle;

public enum CaptureState
{
    Stopped,
    Starting,
    Capturing,
    Stopping,
    Error,
}

public sealed class WasapiCaptureState
{
    public CaptureState State { get; set; } = CaptureState.Stopped;
    public uint SampleRate { get; set; }
    public uint Channels { get; set; }
    public long TotalSamples { get; set; }
    public string? LastError { get; set; }
    public string DeviceId { get; set; } = "";
}

public sealed class WasapiLoopbackCapture : IDisposable
{
    // IAudioClient COM interfaces (minimal declarations for loopback).
    [ComImport, Guid("1CB9AD4C-DBFA-4c32-B178-C2F568A703B2"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IAudioClient
    {
        int Initialize(int shareMode, int streamFlags, long bufferDuration, long periodicity,
            [In] IntPtr format, [In] IntPtr audioSessionGuid);
        int GetBufferSize(out uint bufferFrameCount);
        int GetStreamLatency(out long latency);
        int GetCurrentPadding(out uint padding);
        int IsFormatSupported(int shareMode, [In] IntPtr format, [In, Out] IntPtr closestMatch);
        int GetMixFormat(out IntPtr format);
        int GetDevicePeriod(out long defaultPeriod, out long minPeriod);
        int Start();
        int Stop();
        int Reset();
        int SetEventHandle([In] IntPtr handle);
        int GetService(ref Guid iid, [MarshalAs(UnmanagedType.IUnknown)] out object service);
    }

    [ComImport, Guid("F294ACFC-3146-4483-A7BF-ADDCA7C260E2"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IAudioCaptureClient
    {
        int GetBuffer(out IntPtr data, out uint frames, out uint flags,
            out long devicePosition, out long qpcPosition);
        int ReleaseBuffer(uint frames);
        int GetNextPacketSize(out uint frames);
    }

    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IMMDevice
    {
        int Activate(ref Guid iid, int clsCtx, IntPtr activationParams,
            [MarshalAs(UnmanagedType.IUnknown)] out object iface);
        int OpenPropertyStore(int stgmAccess, [MarshalAs(UnmanagedType.IUnknown)] out object propStore);
        int GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
        int GetState(out int state);
    }

    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IMMDeviceEnumerator
    {
        int EnumAudioEndpoints(int dataFlow, int stateMask, out IntPtr devices);
        int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice endpoint);
        int GetDevice([MarshalAs(UnmanagedType.LPWStr)] string id, out IMMDevice device);
        int RegisterEndpointNotificationCallback(IntPtr callback);
        int UnregisterEndpointNotificationCallback(IntPtr callback);
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct WAVEFORMATEX
    {
        public ushort wFormatTag;
        public ushort nChannels;
        public uint nSamplesPerSec;
        public uint nAvgBytesPerSec;
        public ushort nBlockAlign;
        public ushort wBitsPerSample;
        public ushort cbSize;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct WAVEFORMATEXTENSIBLE
    {
        public WAVEFORMATEX Format;
        public ushort wValidBitsPerSample;
        public uint dwChannelMask;
        public Guid SubFormat;
    }

    [DllImport("ole32.dll")]
    private static extern int CoInitializeEx(IntPtr reserved, int coInit);

    [DllImport("ole32.dll")]
    private static extern void CoUninitialize();

    [DllImport("ole32.dll")]
    private static extern int PropVariantClear(ref IntPtr propvariant);

    [DllImport("MMDevAPI.dll", EntryPoint = "#1")]
    private static extern int DllGetClassObject(ref Guid clsid, ref Guid iid, out IntPtr classFactory);

    private const int AUDCLNT_STREAMFLAGS_LOOPBACK = 0x00020000;
    private const int AUDCLNT_SHAREMODE_SHARED = 0;
    private const int CLSCTX_ALL = 23;
    private const int eRender = 0;
    private const int eConsole = 0;
    private static Guid IID_IAudioClient => new("1CB9AD4C-DBFA-4c32-B178-C2F568A703B2");
    private static Guid IID_IAudioCaptureClient => new("F294ACFC-3146-4483-A7BF-ADDCA7C260E2");
    private static Guid CLSID_MMDeviceEnumerator => new("BCDE0395-E52F-467C-8E3D-C4579291692E");

    private const int REFTIMES_PER_SEC = 10000000;

    public PcmRingBuffer Ring { get; }
    public WasapiCaptureState State { get; } = new();
    private Thread? _captureThread;
    private volatile bool _running;

    public WasapiLoopbackCapture(int ringCapacityBytes = 1 << 21) // 2 MiB
    {
        Ring = new PcmRingBuffer(ringCapacityBytes);
    }

    /// <summary>
    /// Start capturing from the default playback endpoint (loopback).
    /// Returns true when the capture thread is running.
    /// </summary>
    public bool Start()
    {
        if (_running) return true;
        _running = true;
        State.State = CaptureState.Starting;
        _captureThread = new Thread(CaptureLoop)
        {
            IsBackground = true,
            Name = "WASAPI-Loopback",
        };
        _captureThread.SetApartmentState(ApartmentState.MTA);
        _captureThread.Start();
        return true;
    }

    public void Stop()
    {
        _running = false;
        State.State = CaptureState.Stopping;
        _captureThread?.Join(3000);
        State.State = CaptureState.Stopped;
    }

    private void CaptureLoop()
    {
        CoInitializeEx(IntPtr.Zero, 0); // MTA

        IAudioClient? audioClient = null;
        object? captureClientObj = null;

        try
        {
            // 1. Get the default render endpoint.
            var enumeratorType = Type.GetTypeFromCLSID(CLSID_MMDeviceEnumerator);
            if (enumeratorType is null) throw new Exception("MMDeviceEnumerator COM not available");
            var enumeratorObj = Activator.CreateInstance(enumeratorType);
            if (enumeratorObj is not IMMDeviceEnumerator enumerator)
                throw new Exception("Failed to create IMMDeviceEnumerator");

            enumerator.GetDefaultAudioEndpoint(eRender, eConsole, out var device);
            if (device is null) throw new Exception("No default render endpoint");

            // 2. Activate IAudioClient.
            var iidAudioClient = IID_IAudioClient;
            device.Activate(ref iidAudioClient, CLSCTX_ALL, IntPtr.Zero, out var clientObj);
            audioClient = clientObj as IAudioClient ?? throw new Exception("IAudioClient activation failed");

            // 3. Get the mix format.
            audioClient.GetMixFormat(out var formatPtr);
            var mixFormat = Marshal.PtrToStructure<WAVEFORMATEXTENSIBLE>(formatPtr);
            State.SampleRate = mixFormat.Format.nSamplesPerSec;
            State.Channels = mixFormat.Format.nChannels;

            // 4. Initialize for loopback capture.
            var bufferDuration = REFTIMES_PER_SEC; // 1 second buffer
            var hr = audioClient.Initialize(
                AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
                bufferDuration, 0, formatPtr, IntPtr.Zero);
            Marshal.FreeCoTaskMem(formatPtr);
            if (hr != 0) throw new Exception($"IAudioClient.Initialize hr=0x{hr:X8}");

            // 5. Get the capture client.
            var captureIid = IID_IAudioCaptureClient;
            audioClient.GetService(ref captureIid, out captureClientObj);
            if (captureClientObj is not IAudioCaptureClient capture)
                throw new Exception("IAudioCaptureClient.GetService failed");

            // 6. Start capturing.
            audioClient.Start();
            State.State = CaptureState.Capturing;

            // 7. Capture loop.
            while (_running)
            {
                Thread.Sleep(10); // ~100 Hz polling

                uint nextPacket;
                capture.GetNextPacketSize(out nextPacket);
                while (nextPacket > 0)
                {
                    IntPtr data;
                    uint frames, flags;
                    long devPos, qpcPos;
                    capture.GetBuffer(out data, out frames, out flags, out devPos, out qpcPos);

                    if (frames > 0 && (flags & 0x2) == 0) // not SILENT
                    {
                        var bytes = (int)(frames * mixFormat.Format.nBlockAlign);
                        var buffer = new byte[bytes];
                        Marshal.Copy(data, buffer, 0, bytes);
                        Ring.Write(buffer);
                        State.TotalSamples += frames;
                    }

                    capture.ReleaseBuffer(frames);
                    capture.GetNextPacketSize(out nextPacket);
                }
            }

            audioClient.Stop();
        }
        catch (Exception ex)
        {
            State.State = CaptureState.Error;
            State.LastError = ex.Message;
        }
        finally
        {
            if (captureClientObj is not null) Marshal.ReleaseComObject(captureClientObj);
            if (audioClient is not null) Marshal.ReleaseComObject(audioClient);
            CoUninitialize();
        }
    }

    public void Dispose() => Stop();
}
