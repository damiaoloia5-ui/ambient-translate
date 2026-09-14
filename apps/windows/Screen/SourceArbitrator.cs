// P5.2 Source arbitration: DOM (authorized browser session) > UIA >
// OCR. The priority is absolute: OCR runs ONLY on regions that are
// (a) not covered by DOM-authorized text, (b) not readable by UIA,
// (c) classified UNREADABLE_NON_SENSITIVE, (d) within the user's
// selected capture area. Security/permission denial NEVER triggers
// OCR bypass (docs/03).

using System.Windows;

namespace AmbientTranslate.Windows.Screen;

public enum SourceTier
{
    /// <summary>Authorized browser session provided the text.</summary>
    DomAuthorized,
    /// <summary>UI Automation read the text.</summary>
    Uia,
    /// <summary>OCR fallback (only after DOM+UIA both missed).</summary>
    Ocr,
}

public enum RegionAccessibility
{
    /// <summary>Text readable by UIA: OCR call count = 0 for this region.</summary>
    Readable,
    /// <summary>DOM session already covers this region: no UIA, no OCR.</summary>
    CoveredByDom,
    /// <summary>Not readable structurally, not sensitive: OCR allowed.</summary>
    UnreadableNonSensitive,
    /// <summary>Secure/password/policy-denied: OCR FORBIDDEN.</summary>
    Forbidden,
}

public sealed record ScreenRegion(
    double X, double Y, double Width, double Height,
    string? UiaText,
    bool IsSensitive,
    bool IsDomCovered);

public sealed record ArbitrationDecision(
    SourceTier Tier,
    RegionAccessibility Accessibility,
    string? Text,
    string Reason)
{
    public bool ShouldOcr => Tier == SourceTier.Ocr && Accessibility == RegionAccessibility.UnreadableNonSensitive;
}

public static class SourceArbitrator
{
    /// <summary>
    /// Decide how to obtain text for a region. The decision is:
    /// 1. DOM-covered => no extraction needed (return CoveredByDom)
    /// 2. UIA-readable => use UIA text (no OCR call)
    /// 3. UIA failed + sensitive => Forbidden (OCR NEVER triggered)
    /// 4. UIA failed + non-sensitive + within selected area => OCR allowed
    /// </summary>
    public static ArbitrationDecision Decide(ScreenRegion region, bool isWithinSelectedArea)
    {
        // 1. DOM priority: browser session already knows this text.
        if (region.IsDomCovered)
        {
            return new ArbitrationDecision(SourceTier.DomAuthorized,
                RegionAccessibility.CoveredByDom, null,
                "DOM session covers this region; no extraction needed");
        }

        // 2. Sensitive/secure: FORBIDDEN before ANY extraction — even
        // when UIA returned text, it must never reach the provider.
        // Security outranks availability (docs/06 step 1).
        if (region.IsSensitive)
        {
            return new ArbitrationDecision(SourceTier.Ocr,
                RegionAccessibility.Forbidden, null,
                "sensitive/secure region: extraction forbidden (never bypassed)");
        }

        // 3. UIA text available (sensitive already excluded above).
        if (!string.IsNullOrWhiteSpace(region.UiaText))
        {
            return new ArbitrationDecision(SourceTier.Uia,
                RegionAccessibility.Readable, region.UiaText,
                "UIA text available; OCR call count = 0");
        }

        // 4. Unreadable + non-sensitive + user-selected area: OCR allowed.
        if (isWithinSelectedArea)
        {
            return new ArbitrationDecision(SourceTier.Ocr,
                RegionAccessibility.UnreadableNonSensitive, null,
                "unreadable non-sensitive within selected capture: OCR allowed");
        }

        // Outside the user's selected area: don't capture.
        return new ArbitrationDecision(SourceTier.Ocr,
            RegionAccessibility.Forbidden, null,
            "outside user-selected capture area: no extraction");
    }

    /// <summary>
    /// Batch-arbitrate all regions; returns the OCR-eligible subset
    /// plus per-region decisions for observability.
    /// </summary>
    public static (List<ScreenRegion> ocrEligible, List<ArbitrationDecision> decisions) Batch(
        IEnumerable<ScreenRegion> regions, Func<ScreenRegion, bool> isSelectedArea)
    {
        var eligible = new List<ScreenRegion>();
        var decisions = new List<ArbitrationDecision>();
        foreach (var r in regions)
        {
            var d = Decide(r, isSelectedArea(r));
            decisions.Add(d);
            if (d.ShouldOcr)
            {
                eligible.Add(r);
            }
        }
        return (eligible, decisions);
    }

    /// <summary>
    /// Subtract UIA-covered rectangles from the capture area: only
    /// remaining sub-regions are OCR-eligible.
    /// </summary>
    public static List<Rect> SubtractCovered(Rect captureArea, IEnumerable<Rect> covered)
    {
        var remaining = new List<Rect> { captureArea };
        foreach (var c in covered)
        {
            var next = new List<Rect>();
            foreach (var r in remaining)
            {
                if (!r.IntersectsWith(c))
                {
                    next.Add(r);
                    continue;
                }
                // Split r into up to 4 rectangles around c.
                var intersection = Rect.Intersect(r, c);
                // Top strip.
                if (intersection.Top > r.Top)
                {
                    next.Add(new Rect(r.X, r.Y, r.Width, intersection.Top - r.Top));
                }
                // Bottom strip.
                if (intersection.Bottom < r.Bottom)
                {
                    next.Add(new Rect(r.X, intersection.Bottom, r.Width, r.Bottom - intersection.Bottom));
                }
                // Left strip.
                if (intersection.Left > r.Left)
                {
                    next.Add(new Rect(r.X, intersection.Top, intersection.Left - r.X, intersection.Height));
                }
                // Right strip.
                if (intersection.Right < r.Right)
                {
                    next.Add(new Rect(intersection.Right, intersection.Top, r.Right - intersection.Right, intersection.Height));
                }
            }
            remaining = next;
        }
        return remaining;
    }
}
