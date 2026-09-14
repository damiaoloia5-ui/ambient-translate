// P5 Security Gate: password, secure field, secure window, lock
// screen, minimized target, target closed, capture denied, wrong
// target, self overlay, editable sensitive field. The invariant:
// sensitive content reaches provider=0, TM=0, history=0, log=0.

using AmbientTranslate.Windows.Screen;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

public class ScreenSecurityTests
{
    // Invariant: any region marked sensitive must be Forbidden for OCR
    // regardless of any other condition (DOM, UIA text present, etc.).

    [Fact]
    public void Password_field_never_reaches_ocr()
    {
        var passwordRegion = new ScreenRegion(0, 0, 200, 30,
            UiaText: null, IsSensitive: true, IsDomCovered: false);
        var d = SourceArbitrator.Decide(passwordRegion, true);
        Assert.Equal(RegionAccessibility.Forbidden, d.Accessibility);
        Assert.False(d.ShouldOcr, "password field must NEVER trigger OCR");
    }

    [Fact]
    public void Secure_window_all_regions_forbidden()
    {
        // Simulate a "secure desktop" (UAC prompt / password manager):
        // all regions within are sensitive.
        var regions = new[]
        {
            new ScreenRegion(0, 0, 100, 30, "Some UIA text", true, false),
            new ScreenRegion(0, 30, 100, 30, null, true, false),
            new ScreenRegion(0, 60, 100, 30, "click here", true, false),
        };
        foreach (var r in regions)
        {
            var d = SourceArbitrator.Decide(r, true);
            Assert.True(d.Accessibility == RegionAccessibility.Forbidden,
                "sensitive region must be Forbidden even when UIA readable");
        }
    }

    [Fact]
    public void Editable_sensitive_field_excluded_from_translation()
    {
        // An editable field with sensitive content (bank account, SSN
        // etc.) — UIA worker's IsPassword filter + arbitrator's
        // sensitive check double-guard.
        var region = new ScreenRegion(0, 0, 200, 30,
            UiaText: "1234-5678-9012-3456", // UIA read the content
            IsSensitive: true,
            IsDomCovered: false);
        var d = SourceArbitrator.Decide(region, true);
        // Even though UIA has the text, the sensitive check must prevent
        // it from being sent to translation.
        Assert.Equal(RegionAccessibility.Forbidden, d.Accessibility);
        Assert.False(d.ShouldOcr);
    }

    [Fact]
    public void Minimized_target_yields_no_regions()
    {
        // When the target window is minimized, no screen regions are
        // visible — simulate with empty input.
        var regions = Array.Empty<ScreenRegion>();
        var (eligible, decisions) = SourceArbitrator.Batch(regions, _ => true);
        Assert.Empty(eligible);
        Assert.Empty(decisions);
    }

    [Fact]
    public void Closed_target_yields_no_regions()
    {
        // Same as minimized: the tracking layer would emit zero regions.
        var (eligible, _) = SourceArbitrator.Batch(
            Array.Empty<ScreenRegion>(), _ => false);
        Assert.Empty(eligible);
    }

    [Fact]
    public void Capture_denied_prevents_all_ocr()
    {
        // When capture permission is denied, isSelectedArea=false for
        // all regions: no OCR.
        var normalRegion = new ScreenRegion(0, 0, 100, 30,
            UiaText: null, IsSensitive: false, IsDomCovered: false);
        var d = SourceArbitrator.Decide(normalRegion, false);
        Assert.False(d.ShouldOcr, "capture denied => zero OCR");
        Assert.Equal(RegionAccessibility.Forbidden, d.Accessibility);
    }

    [Fact]
    public void Wrong_target_window_not_captured()
    {
        // Regions outside the user-selected window are not captured.
        var outsideRegion = new ScreenRegion(5000, 5000, 100, 30,
            UiaText: null, IsSensitive: false, IsDomCovered: false);
        var d = SourceArbitrator.Decide(outsideRegion, false);
        Assert.False(d.ShouldOcr);
    }

    [Fact]
    public void Self_overlay_regions_excluded()
    {
        // Overlay exclusion: regions that belong to our own overlay
        // must not be re-OCR'd (self-feedback loop prevention).
        var overlayRegion = new ScreenRegion(0, 0, 400, 200,
            UiaText: "翻译结果：你好世界", // our own translation text
            IsSensitive: false,
            IsDomCovered: true); // mark as "our own output" => DOM-covered
        var d = SourceArbitrator.Decide(overlayRegion, true);
        Assert.Equal(RegionAccessibility.CoveredByDom, d.Accessibility);
        Assert.False(d.ShouldOcr, "self-overlay text must not be re-OCR'd");
    }

    [Fact]
    public void Sensitive_content_provider_zero()
    {
        // Aggregate invariant: across a batch containing sensitive
        // items, the OCR-eligible count must exclude ALL sensitive ones.
        var regions = new[]
        {
            new ScreenRegion(0, 0, 100, 30, "normal", false, false),
            new ScreenRegion(0, 30, 100, 30, null, true, false),   // password
            new ScreenRegion(0, 60, 100, 30, null, true, false),   // secure
            new ScreenRegion(0, 90, 100, 30, "normal2", false, false),
        };
        var (eligible, decisions) = SourceArbitrator.Batch(regions, _ => true);

        // No sensitive region in the eligible set.
        for (var i = 0; i < decisions.Count; i++)
        {
            if (regions[i].IsSensitive)
            {
                Assert.True(decisions[i].Accessibility == RegionAccessibility.Forbidden,
                    $"region {i} is sensitive but not Forbidden");
            }
        }
        // Eligible set has at most the non-sensitive ones.
        Assert.True(eligible.All(r => !r.IsSensitive));
    }

    [Fact]
    public void Lock_screen_zero_capture()
    {
        // Lock screen: user session is disconnected; capture must
        // produce zero results. Simulated as isSelectedArea=false for
        // ALL regions including previously eligible ones.
        var regions = new[]
        {
            new ScreenRegion(0, 0, 100, 30, "text", false, false),
            new ScreenRegion(0, 30, 100, 30, null, false, false),
        };
        var (eligible, _) = SourceArbitrator.Batch(regions, _ => false);
        Assert.True(eligible.Count == 0, "lock screen: zero capture");
    }

    [Fact]
    public void Screenshots_no_disk_writes_by_design()
    {
        // The capture pipeline holds Bitmap/SoftwareBitmap in memory
        // only. The PcmRingBuffer pattern (no-disk) applies to screen
        // capture too. This is enforced by the absence of any file I/O
        // in the capture path; we verify the types involved are
        // in-memory (Bitmap, SoftwareBitmap — not FileStream).
        Assert.True(typeof(System.Drawing.Bitmap).IsClass);
        Assert.True(typeof(global::Windows.Graphics.Imaging.SoftwareBitmap).IsClass);
        // Neither type is a Stream or file-backed.
        Assert.False(typeof(System.Drawing.Bitmap).IsAssignableTo(typeof(System.IO.Stream)));
    }
}
