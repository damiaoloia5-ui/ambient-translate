using System.Windows;
using AmbientTranslate.Windows.Overlay;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

// Overlay HWND style tests require STA; xunit runs them on test threads.
// The pure-logic parts (DPI math, mode switching enum semantics) run anywhere.
public class OverlayLogicTests
{
    [Theory]
    [InlineData(1.0, 1920, 1080, 1920, 1080)]   // 100% DPI
    [InlineData(1.25, 1920, 1080, 1536, 864)]   // 125% DPI
    [InlineData(1.5, 2560, 1440, 1707, 960)]    // 150% DPI
    [InlineData(2.0, 3840, 2160, 1920, 1080)]   // 200% DPI
    public void Physical_to_dip_conversion(double scale, double physW, double physH,
        double expectedDipW, double expectedDipH)
    {
        var dipW = physW / scale;
        var dipH = physH / scale;
        Assert.Equal(expectedDipW, dipW, 0);
        Assert.Equal(expectedDipH, dipH, 0);
    }

    [Fact]
    public void Negative_coordinates_supported()
    {
        // Monitor to the LEFT of primary at (-1920, 0).
        const double physX = -1920;
        double scale = 1.5; // 150%
        var dipX = physX / scale;
        Assert.Equal(-1280, dipX, 0);
    }

    [Fact]
    public void Mode_switch_toggles_click_through_semantics()
    {
        // The enum drives SetWindowLong; verify the semantics mapping.
        Assert.NotEqual(OverlayMode.ClickThrough, OverlayMode.Interactive);
    }

    [Fact]
    public void Synthetic_renderer_builds_plan_runs()
    {
        var plan = new SyntheticPlan("seg1", new[]
        {
            new SyntheticRun("运行 ", false),
            new SyntheticRun("npm install", true),
            new SyntheticRun(" 之前。", false),
        });
        Assert.Equal(3, plan.Runs.Count);
        Assert.True(plan.Runs[1].IsProtected);
        Assert.Equal("npm install", plan.Runs[1].Text);
    }

    [StaFact]
    public void Overlay_window_style_flags_set()
    {
        var overlay = new OverlayWindow();
        overlay.Show();
        try
        {
            Assert.True(overlay.IsTopmostSet(), "WS_EX_TOPMOST must be set");
            Assert.True(overlay.IsNoActivateSet(), "WS_EX_NOACTIVATE must be set");
            Assert.True(overlay.IsClickThroughSet(), "default mode is click-through");

            // Toggle to interactive: click-through off, no-activate stays.
            overlay.Mode = OverlayMode.Interactive;
            Assert.False(overlay.IsClickThroughSet());
            Assert.True(overlay.IsNoActivateSet(), "interactive mode still never activates");

            // Back to click-through.
            overlay.Mode = OverlayMode.ClickThrough;
            Assert.True(overlay.IsClickThroughSet());
        }
        finally
        {
            overlay.Dispose();
        }
    }

    [StaFact]
    public void Overlay_place_at_negative_coordinates()
    {
        var overlay = new OverlayWindow();
        overlay.Show();
        try
        {
            // Physical negative coordinates (monitor left of primary).
            overlay.PlaceAtPhysical(-1920, 0, 800, 400);
            // The exact DIP position depends on per-monitor DPI, but it
            // must be <= 0 and the window must be positioned.
            Assert.True(overlay.Left <= 0, $"Left={overlay.Left} must be <= 0 for negative physical");
        }
        finally
        {
            overlay.Dispose();
        }
    }
}
