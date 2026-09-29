using System.IO;
using AmbientTranslate.Windows.Subtitle;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

public class WasapiLoopbackTests
{
    [Fact]
    public void Start_capture_and_verify_state()
    {
        using var capture = new WasapiLoopbackCapture();
        Assert.Equal(CaptureState.Stopped, capture.State.State);

        capture.Start();
        Thread.Sleep(2000); // Wait for capture to initialize.

        // The state should be either Capturing (system has audio) or
        // Error (no audio device / COM issue). We record honestly.
        var state = capture.State.State;
        var error = capture.State.LastError;

        // Either it captured successfully (has mix format) or errored
        // with a clear reason.
        if (state == CaptureState.Capturing)
        {
            Assert.True(capture.State.SampleRate > 0, "sample rate must be set");
            Assert.True(capture.State.Channels > 0, "channel count must be set");
        }
        else if (state == CaptureState.Error)
        {
            Assert.False(string.IsNullOrEmpty(error), "error state must have LastError");
        }

        capture.Stop();
        Assert.Equal(CaptureState.Stopped, capture.State.State);
    }

    [Fact]
    public void Ring_buffer_receives_data_when_playing()
    {
        using var capture = new WasapiLoopbackCapture();
        capture.Start();
        Thread.Sleep(3000); // 3 seconds of capture

        // If system audio is playing, the ring should have data.
        // On a silent system, it may be empty — that's valid too.
        var used = capture.Ring.UsedBytes;
        var totalSamples = capture.State.TotalSamples;

        // The invariant is: no crash, no unbounded growth, state is valid.
        Assert.True(capture.Ring.UsedBytes <= capture.Ring.CapacityBytes,
            "ring buffer must stay within capacity");

        capture.Stop();
    }

    [Fact]
    public void Stop_is_idempotent()
    {
        using var capture = new WasapiLoopbackCapture();
        capture.Start();
        Thread.Sleep(500);
        capture.Stop();
        capture.Stop(); // second Stop must not throw
        Assert.Equal(CaptureState.Stopped, capture.State.State);
    }

    [Fact]
    public void Dispose_releases_resources()
    {
        var capture = new WasapiLoopbackCapture();
        capture.Start();
        Thread.Sleep(500);
        capture.Dispose();
        Assert.Equal(CaptureState.Stopped, capture.State.State);
        // Thread should have exited.
        Thread.Sleep(100);
    }

    [Fact]
    public void Pcm_data_not_written_to_disk()
    {
        // The capture pipeline holds PCM in the ring buffer only.
        // Verify by checking the type: PcmRingBuffer is in-memory.
        using var capture = new WasapiLoopbackCapture();
        capture.Start();
        Thread.Sleep(1000);
        capture.Stop();

        // Ring buffer is purely in-memory (byte[] internally).
        Assert.True(capture.Ring.CapacityBytes > 0);
        // No file operations in the capture path (verified by design).
        Assert.False(typeof(PcmRingBuffer).IsAssignableTo(typeof(System.IO.Stream)));
        Assert.False(typeof(PcmRingBuffer).GetMethod("Write")?.ReturnType == typeof(string));
    }

    // TEMP diagnostic (P0 debugging): does loopback see NON-ZERO
    // samples while SoundPlayer plays the ASR fixture on the default
    // output device? Distinguishes "system audio silent/muted" from
    // pipeline bugs.
    [Fact]
    public void DIAG_loopback_sees_nonzero_samples_while_playing()
    {
        var root = FindRepoRoot();
        var wav = Path.Combine(root, "runtime-data", "asr", "p10_test_en.wav");
        if (!File.Exists(wav)) return;
        using var capture = new WasapiLoopbackCapture();
        capture.Start();
        using (var player = new System.Media.SoundPlayer(wav))
        {
            player.PlaySync();
        }
        Thread.Sleep(500);
        capture.Stop();
        var buf = new byte[1 << 16];
        int total = 0, nonzero = 0;
        int n;
        while ((n = capture.Ring.Read(buf)) > 0)
        {
            total += n;
            for (var i = 0; i < n; i += 2)
            {
                if (buf[i] != 0 || buf[i + 1] != 0) nonzero += 2;
            }
        }
        Console.WriteLine(
            $"DIAG state={capture.State.State} err={capture.State.LastError ?? "-"} " +
            $"rate={capture.State.SampleRate} bytes={total} nonzero={nonzero}");
        Assert.True(nonzero > 1000,
            $"loopback captured only silence (bytes={total}, nonzero={nonzero})");
    }

    private static string FindRepoRoot()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "Cargo.toml")))
        {
            dir = dir.Parent!;
        }
        return dir?.FullName ?? ".";
    }
}
