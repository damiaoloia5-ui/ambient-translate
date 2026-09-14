using AmbientTranslate.Windows.Subtitle;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

public class PcmRingBufferTests
{
    [Fact]
    public void Write_read_roundtrip()
    {
        var ring = new PcmRingBuffer(1024);
        var data = new byte[] { 1, 2, 3, 4, 5 };
        ring.Write(data);
        var dest = new byte[5];
        var read = ring.Read(dest);
        Assert.Equal(5, read);
        Assert.Equal(data, dest);
        Assert.Equal(0, ring.UsedBytes);
    }

    [Fact]
    public void Overflow_drops_oldest()
    {
        var ring = new PcmRingBuffer(100);
        ring.Write(new byte[80]);
        ring.Write(new byte[50]); // 80+50 > 100 => drop 30 oldest
        Assert.Equal(100, ring.UsedBytes);
        Assert.True(ring.TotalDroppedBytes >= 30);
        // Read all: first bytes should be from the second write's start.
        var dest = new byte[100];
        ring.Read(dest);
        // The second write started at offset 80-30=50 of the total;
        // the first 20 bytes of dest are the last 20 of write-1.
        Assert.Equal(0, ring.UsedBytes);
    }

    [Fact]
    public void Chunk_larger_than_buffer_keeps_tail()
    {
        var ring = new PcmRingBuffer(10);
        var data = new byte[50];
        for (var i = 0; i < 50; i++) { data[i] = (byte)i; }
        ring.Write(data);
        Assert.Equal(10, ring.UsedBytes);
        var dest = new byte[10];
        ring.Read(dest);
        // Should contain the LAST 10 bytes (40..49).
        Assert.Equal(40, dest[0]);
        Assert.Equal(49, dest[9]);
    }

    [Fact]
    public void Clear_resets()
    {
        var ring = new PcmRingBuffer(100);
        ring.Write(new byte[50]);
        ring.Clear();
        Assert.Equal(0, ring.UsedBytes);
        var dest = new byte[10];
        Assert.Equal(0, ring.Read(dest));
    }
}

public class EnergyVadTests
{
    [Fact]
    public void Silence_below_threshold()
    {
        var vad = new EnergyVad { ThresholdRms = 0.01 };
        var silence = new short[1600]; // all zeros
        Assert.False(vad.Process(silence, 16000, 1000));
    }

    [Fact]
    public void Loud_speech_detected()
    {
        var vad = new EnergyVad { ThresholdRms = 0.01 };
        var speech = new short[1600];
        for (var i = 0; i < speech.Length; i++)
        {
            speech[i] = (short)(8000 * Math.Sin(i * 0.1));
        }
        Assert.True(vad.Process(speech, 16000, 1000));
    }

    [Fact]
    public void Hangover_keeps_voice_active_briefly()
    {
        var vad = new EnergyVad { ThresholdRms = 0.01, HangoverMs = 300 };
        var speech = new short[160];
        for (var i = 0; i < speech.Length; i++) { speech[i] = 16000; }
        vad.Process(speech, 16000, 1000);
        // Silence arrives 200ms later: hangover keeps active.
        Assert.True(vad.Process(new short[160], 16000, 1200));
        // 400ms later: hangover expired.
        Assert.False(vad.Process(new short[160], 16000, 1400));
    }
}

public class ResamplerTests
{
    [Fact]
    public void Same_rate_identity()
    {
        var input = new short[] { 100, 200, 300 };
        var output = Resampler.Resample(input, 16000, 16000);
        Assert.Equal(input, output);
    }

    [Fact]
    public void Downsample_44100_to_16000()
    {
        var input = new short[44100];
        for (var i = 0; i < input.Length; i++) { input[i] = (short)(1000 * Math.Sin(i * 0.01)); }
        var output = Resampler.Resample(input, 44100, 16000);
        Assert.True(output.Length > 15000 && output.Length < 17000,
            $"expected ~16000 samples, got {output.Length}");
    }

    [Fact]
    public void Stereo_to_mono_averages()
    {
        var stereo = new short[] { 100, 200, 300, 400 }; // 2 frames x 2 ch
        var mono = Resampler.StereoToMono(stereo, 2);
        Assert.Equal(2, mono.Length);
        Assert.Equal(150, mono[0]); // (100+200)/2
        Assert.Equal(350, mono[1]); // (300+400)/2
    }
}

public class SubtitleStateMachineTests
{
    [Fact]
    public void Partial_replaces_prior_partial()
    {
        var sm = new SubtitleStateMachine();
        var (p1, _) = sm.FeedAsr("u1", "Hello worl", false, 1000);
        var (p2, _) = sm.FeedAsr("u1", "Hello world", false, 1200);
        Assert.Equal("Hello world", p2.Text);
        Assert.True(p2.Revision > p1.Revision);
    }

    [Fact]
    public void Final_locks_utterance()
    {
        var sm = new SubtitleStateMachine();
        sm.FeedAsr("u1", "Hello world", false, 1000);
        var (final, _) = sm.FeedAsr("u1", "Hello world.", true, 1500);
        Assert.True(final.IsFinal);
        // Late PARTIAL after FINAL: rejected.
        var (late, accepted) = sm.FeedAsr("u1", "Hello world! Changed", false, 2000);
        Assert.False(accepted);
        Assert.Equal("Hello world.", late.Text); // unchanged
    }

    [Fact]
    public void Translation_refined_replaces_fast()
    {
        var sm = new SubtitleStateMachine();
        sm.FeedAsr("u1", "Hello world.", true, 1000);
        var (fast, ok1) = sm.FeedTranslation("u1", "你好，世界。", false, 1100);
        Assert.True(ok1);
        Assert.Equal(SubtitleStateMachine.SubtitleStage.TranslationFast, fast.Stage);

        var (refined, ok2) = sm.FeedTranslation("u1", "你好，世界。（精修）", true, 2000);
        Assert.True(ok2);
        Assert.Equal(SubtitleStateMachine.SubtitleStage.TranslationRefined, refined.Stage);
        Assert.Equal("你好，世界。（精修）", refined.Text);
    }

    [Fact]
    public void Late_fast_after_refined_rejected()
    {
        var sm = new SubtitleStateMachine();
        sm.FeedAsr("u1", "text", true, 1000);
        sm.FeedTranslation("u1", "译文精修", true, 2000);
        var (late, accepted) = sm.FeedTranslation("u1", "译文快速", false, 3000);
        Assert.False(accepted);
        Assert.Equal("译文精修", late.Text); // unchanged
    }

    [Fact]
    public void Lcp_computation()
    {
        var (ratio, len) = SubtitleStateMachine.ComputeLcp("你好世界", "你好世界额外");
        Assert.Equal(4, len);
        Assert.Equal(4.0 / 6.0, ratio, 3);
    }

    [Fact]
    public void Empty_previous_lcp_zero()
    {
        var (ratio, _) = SubtitleStateMachine.ComputeLcp("", "anything");
        Assert.Equal(0, ratio);
    }

    [Fact]
    public void History_grows_with_finals()
    {
        var sm = new SubtitleStateMachine();
        sm.FeedAsr("u1", "first", true, 1000);
        sm.FeedAsr("u2", "second", true, 2000);
        Assert.Equal(2, sm.History.Count(l => l.IsFinal));
    }
}
