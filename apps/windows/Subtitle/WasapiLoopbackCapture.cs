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

    [ComImport, Guid("C8ADBD64-E71E-48a0-A4DE-185C395CD317"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IAudioCaptureClient
    {
        int GetBuffer(out IntPtr data, out uint frames, out uint flags,
            out long devicePosition, out long qpcPosition);
        int ReleaseBuffer(uint frames);
        int GetNextPacketSize(out uint frames);
    }

    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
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

    // mmreg.h WAVEFORMATEX uses MIDL pack(2): the struct is 18 bytes
    // and EXTENSIBLE's SubFormat sits at offset 24. C# default
    // packing rounds the nested WAVEFORMATEX to 20 bytes and shifts
    // SubFormat to 28 — every SubFormat read was garbage (found via
    // the P0F capture-format bisect, 2026-09-29).
    [StructLayout(LayoutKind.Sequential, Pack = 2)]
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

    [StructLayout(LayoutKind.Sequential, Pack = 2)]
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
    private static Guid IID_IAudioCaptureClient => new("C8ADBD64-E71E-48a0-A4DE-185C395CD317");
    private static Guid CLSID_MMDeviceEnumerator => new("BCDE0395-E52F-467C-8E3D-C4579291692E");

    private const int REFTIMES_PER_SEC = 10000000;

    /// KSDATAFORMAT_SUBTYPE_IEEE_FLOAT and SUBTYPE_PCM.
    private static readonly Guid FloatSubFormat = new("00000003-0000-0010-8000-00aa00389b71");
    private static readonly Guid PcmSubFormat = new("00000001-0000-0010-8000-00aa00389b71");

    /// Sample encoding of the loopback mix format. This host reports
    /// WAVE_FORMAT_EXTENSIBLE + PCM subformat, 32 bits per sample
    /// (48kHz stereo, blockAlign 8) — NOT float and NOT 16-bit.
    private enum SampleFormat
    {
        Pcm16,
        Pcm32,
        Float32,
        Unsupported,
    }

    private static SampleFormat ClassifyFormat(IntPtr formatPtr)
    {
        var wfx = Marshal.PtrToStructure<WAVEFORMATEXTENSIBLE>(formatPtr);
        switch (wfx.Format.wFormatTag)
        {
            case 0x0001: // WAVE_FORMAT_PCM
                return wfx.Format.wBitsPerSample switch
                {
                    16 => SampleFormat.Pcm16,
                    32 => SampleFormat.Pcm32,
                    _ => SampleFormat.Unsupported,
                };
            case 0x0003: // WAVE_FORMAT_IEEE_FLOAT
                return wfx.Format.wBitsPerSample == 32
                    ? SampleFormat.Float32
                    : SampleFormat.Unsupported;
            case 0xFFFE: // WAVE_FORMAT_EXTENSIBLE
                if (wfx.Format.cbSize >= 22)
                {
                    if (wfx.SubFormat == PcmSubFormat)
                    {
                        return wfx.Format.wBitsPerSample switch
                        {
                            16 => SampleFormat.Pcm16,
                            32 => SampleFormat.Pcm32,
                            _ => SampleFormat.Unsupported,
                        };
                    }
                    if (wfx.SubFormat == FloatSubFormat && wfx.Format.wBitsPerSample == 32)
                    {
                        return SampleFormat.Float32;
                    }
                }
                return SampleFormat.Unsupported;
            default:
                return SampleFormat.Unsupported;
        }
    }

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
        var sampleFormat = SampleFormat.Unsupported;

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
            // The loopback mix format decides the per-packet
            // conversion (this host: EXTENSIBLE+PCM 32-bit; others
            // may report float32 or plain 16-bit). The ring's
            // consumers expect 16-bit PCM stereo.
            sampleFormat = ClassifyFormat(formatPtr);
            if (sampleFormat == SampleFormat.Unsupported)
            {
                var dbg = Marshal.PtrToStructure<WAVEFORMATEXTENSIBLE>(formatPtr);
                var detail = $"tag=0x{dbg.Format.wFormatTag:X4} bits={dbg.Format.wBitsPerSample} " +
                             $"cbSize={dbg.Format.cbSize} sub={dbg.SubFormat}";
                Marshal.FreeCoTaskMem(formatPtr);
                throw new Exception($"unsupported loopback mix format ({detail})");
            }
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
                        var channels = (int)mixFormat.Format.nChannels;
                        var sampleCount = (int)(frames * channels);
                        byte[] pcmBytes;
                        switch (sampleFormat)
                        {
                            case SampleFormat.Pcm16:
                            {
                                pcmBytes = new byte[sampleCount * 2];
                                Marshal.Copy(data, pcmBytes, 0, pcmBytes.Length);
                                break;
                            }
                            case SampleFormat.Pcm32:
                            {
                                // int32 interleaved -> int16 (arithmetic
                                // shift keeps sign + the top bits).
                                var ints = new int[sampleCount];
                                Marshal.Copy(data, ints, 0, sampleCount);
                                var pcm16 = new short[sampleCount];
                                for (var i = 0; i < sampleCount; i++)
                                {
                                    pcm16[i] = (short)(ints[i] >> 16);
                                }
                                pcmBytes = new byte[pcm16.Length * 2];
                                Buffer.BlockCopy(pcm16, 0, pcmBytes, 0, pcmBytes.Length);
                                break;
                            }
                            case SampleFormat.Float32:
                            {
                                var floats = new float[sampleCount];
                                Marshal.Copy(data, floats, 0, sampleCount);
                                var pcm16 = new short[sampleCount];
                                for (var i = 0; i < sampleCount; i++)
                                {
                                    pcm16[i] = (short)Math.Clamp(
                                        floats[i] * 32768f, short.MinValue, short.MaxValue);
                                }
                                pcmBytes = new byte[pcm16.Length * 2];
                                Buffer.BlockCopy(pcm16, 0, pcmBytes, 0, pcmBytes.Length);
                                break;
                            }
                            default:
                                pcmBytes = Array.Empty<byte>();
                                break;
                        }
                        Ring.Write(pcmBytes);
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
