using Xunit;

namespace AmbientTranslate.Windows.Tests;

public class ResamplerCheck
{
    [Fact]
    public void SineSweeps()
    {
        var res = new AmbientTranslate.Windows.Subtitle.StreamingResampler(48000, 16000);

        // 1) 48k mono 440Hz sine (well below 8k) → energy at 440 after resample.
        int n480 = 48000; // 1s
        var sine = new short[n480];
        for (int i = 0; i < n480; i++) sine[i] = (short)(8000 * Math.Sin(2 * Math.PI * 440 * i / 48000.0));
        var out1 = new List<short>();
        for (int c = 0; c < sine.Length; c += 960)
            out1.AddRange(res.Process(sine.AsSpan(c, Math.Min(960, sine.Length - c))));
        Assert.InRange(out1.Count, 15800, 16200);
        double rms440 = 0; foreach (var v in out1) rms440 += (double)v * v; rms440 = Math.Sqrt(rms440 / out1.Count);

        // 2) 48k mono 12kHz sine (ABOVE target Nyquist) → must be
        // attenuated to near zero (anti-aliasing), not folded to 4k.
        var res2 = new AmbientTranslate.Windows.Subtitle.StreamingResampler(48000, 16000);
        var hi = new short[n480];
        for (int i = 0; i < n480; i++) hi[i] = (short)(8000 * Math.Sin(2 * Math.PI * 12000 * i / 48000.0));
        var out2 = new List<short>();
        for (int c = 0; c < hi.Length; c += 960)
        {
            var take = Math.Min(960, hi.Length - c);
            var chunk2 = new short[take];
            Array.Copy(hi, c, chunk2, 0, take);
            out2.AddRange(res2.Process(chunk2));
        }
        double rms12k = 0; foreach (var v in out2) rms12k += (double)v * v; rms12k = Math.Sqrt(rms12k / out2.Count);

        // Input sine PEAK is 8000 → its RMS is 8000/√2 ≈ 5657.
        // The resampler must preserve that (linear-interp + aliasing
        // would either distort in-band or leak the 12k tone in).
        Assert.True(rms440 > 5000, $"440Hz rms too low: {rms440}");
        Assert.True(rms12k < 2000, $"12kHz rms too high (aliasing): {rms12k}");
    }
}
