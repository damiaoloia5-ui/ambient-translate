using System.Windows;
using AmbientTranslate.Windows.Screen;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

public class SourceArbitratorTests
{
    [Fact]
    public void Dom_covered_region_needs_no_extraction()
    {
        var r = new ScreenRegion(0, 0, 100, 50, UiaText: "some text", IsSensitive: false, IsDomCovered: true);
        var d = SourceArbitrator.Decide(r, true);
        Assert.Equal(SourceTier.DomAuthorized, d.Tier);
        Assert.Equal(RegionAccessibility.CoveredByDom, d.Accessibility);
        Assert.False(d.ShouldOcr);
    }

    [Fact]
    public void Uia_readable_region_zero_ocr_calls()
    {
        var r = new ScreenRegion(0, 0, 100, 50, UiaText: "Hello world", IsSensitive: false, IsDomCovered: false);
        var d = SourceArbitrator.Decide(r, true);
        Assert.Equal(SourceTier.Uia, d.Tier);
        Assert.Equal(RegionAccessibility.Readable, d.Accessibility);
        Assert.False(d.ShouldOcr);
        Assert.Equal("Hello world", d.Text);
    }

    [Fact]
    public void Uia_failed_sensitive_region_ocr_forbidden()
    {
        // UIA refused to read (password), text is null: OCR must NOT be
        // triggered as a bypass.
        var r = new ScreenRegion(0, 0, 100, 50, UiaText: null, IsSensitive: true, IsDomCovered: false);
        var d = SourceArbitrator.Decide(r, true);
        Assert.Equal(RegionAccessibility.Forbidden, d.Accessibility);
        Assert.False(d.ShouldOcr, "OCR must NEVER be triggered for sensitive regions");
    }

    [Fact]
    public void Unreadable_non_sensitive_within_area_ocr_allowed()
    {
        var r = new ScreenRegion(0, 0, 100, 50, UiaText: null, IsSensitive: false, IsDomCovered: false);
        var d = SourceArbitrator.Decide(r, true);
        Assert.Equal(SourceTier.Ocr, d.Tier);
        Assert.Equal(RegionAccessibility.UnreadableNonSensitive, d.Accessibility);
        Assert.True(d.ShouldOcr);
    }

    [Fact]
    public void Unreadable_outside_selected_area_ocr_denied()
    {
        var r = new ScreenRegion(0, 0, 100, 50, UiaText: null, IsSensitive: false, IsDomCovered: false);
        var d = SourceArbitrator.Decide(r, false);
        Assert.False(d.ShouldOcr);
    }

    [Fact]
    public void Batch_produces_ocr_eligible_subset()
    {
        var regions = new[]
        {
            new ScreenRegion(0, 0, 100, 50, "UIA text", false, false),   // UIA -> no OCR
            new ScreenRegion(0, 50, 100, 50, null, false, false),        // OCR eligible
            new ScreenRegion(0, 100, 100, 50, null, true, false),        // sensitive -> forbidden
            new ScreenRegion(0, 150, 100, 50, "dom text", false, true),  // DOM -> no OCR
        };
        var (eligible, decisions) = SourceArbitrator.Batch(regions, _ => true);
        Assert.Single(eligible);
        Assert.Equal(4, decisions.Count);
        Assert.Contains(decisions, d => d.ShouldOcr);
    }

    [Fact]
    public void Subtract_covered_leaves_remaining_area()
    {
        var capture = new Rect(0, 0, 200, 100);
        var covered = new[] { new Rect(50, 25, 100, 50) };
        var remaining = SourceArbitrator.SubtractCovered(capture, covered);
        // Total remaining area = original - intersection.
        var totalArea = remaining.Sum(r => r.Width * r.Height);
        var originalArea = capture.Width * capture.Height;
        var coveredArea = 100.0 * 50.0;
        Assert.Equal(originalArea - coveredArea, totalArea, 0);
    }

    [Fact]
    public void Subtract_fully_covered_returns_empty()
    {
        var capture = new Rect(0, 0, 100, 100);
        var covered = new[] { new Rect(0, 0, 100, 100) };
        var remaining = SourceArbitrator.SubtractCovered(capture, covered);
        Assert.Empty(remaining);
    }

    [Fact]
    public void Security_denial_never_triggers_ocr()
    {
        // The critical invariant: UIA returning null for a sensitive
        // field does NOT become "let's try OCR instead".
        var r = new ScreenRegion(0, 0, 100, 50, UiaText: null, IsSensitive: true, IsDomCovered: false);
        var d = SourceArbitrator.Decide(r, true);
        Assert.Equal(RegionAccessibility.Forbidden, d.Accessibility);
        Assert.Contains("forbidden", d.Reason, StringComparison.OrdinalIgnoreCase);
    }
}
