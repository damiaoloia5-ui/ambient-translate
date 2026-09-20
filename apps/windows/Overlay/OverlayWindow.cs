using Brush = System.Windows.Media.Brush;
using Brushes = System.Windows.Media.Brushes;
using Color = System.Windows.Media.Color;
// P4.3 Native overlay window: HWND topmost, no-activate, click-through
// (togglable), transparent, DPI-aware, multi-monitor with negative
// coordinates. The overlay NEVER steals focus from the window beneath
// (docs/04); control-bar mode enables interaction temporarily.
//
// Synthetic RenderPlan rendering only in P4 (real capture in P5/P6).

using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;

namespace AmbientTranslate.Windows.Overlay;

public enum OverlayMode
{
    ClickThrough,
    Interactive,
}

public sealed class OverlayWindow : Window, IDisposable
{
    // WS_EX_LAYERED: enables per-window alpha.
    private const int GWL_EXSTYLE = -20;
    private const int WS_EX_LAYERED = 0x00080000;
    private const int WS_EX_TRANSPARENT = 0x00000020; // click-through
    private const int WS_EX_NOACTIVATE = 0x08000000;
    private const int WS_EX_TOPMOST = 0x00000008;
    private const int WS_EX_TOOLWINDOW = 0x00000080; // no taskbar entry

    [DllImport("user32.dll")]
    private static extern int GetWindowLong(IntPtr hwnd, int index);

    [DllImport("user32.dll")]
    private static extern int SetWindowLong(IntPtr hwnd, int index, int newStyle);

    [DllImport("user32.dll")]
    private static extern bool SetLayeredWindowAttributes(IntPtr hwnd, uint crKey, byte bAlpha, uint dwFlags);

    [DllImport("user32.dll")]
    private static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int x, int y, int cx, int cy, uint uFlags);

    private const uint LWA_ALPHA = 0x2;
    private static readonly IntPtr HWND_TOPMOST = new(-1);
    private const uint SWP_NOACTIVATE = 0x0010;
    private const uint SWP_SHOWWINDOW = 0x0040;

    private IntPtr _hwnd;
    private OverlayMode _mode = OverlayMode.ClickThrough;

    public OverlayMode Mode
    {
        get => _mode;
        set
        {
            _mode = value;
            ApplyExtendedStyles();
        }
    }

    public OverlayWindow()
    {
        // WPF window: borderless, transparent background, no taskbar.
        WindowStyle = WindowStyle.None;
        AllowsTransparency = true;
        Background = Brushes.Transparent;
        ShowInTaskbar = false;
        ShowActivated = false;
        Topmost = true;
        ResizeMode = ResizeMode.NoResize;
        Focusable = false;
        IsHitTestVisible = true; // toggled via EX_TRANSPARENT
    }

    protected override void OnSourceInitialized(EventArgs e)
    {
        base.OnSourceInitialized(e);
        _hwnd = new WindowInteropHelper(this).Handle;
        ApplyExtendedStyles();
        // NOTE: do NOT call SetLayeredWindowAttributes here. WPF
        // AllowsTransparency windows drive their own layered surface;
        // switching the window into LWA_ALPHA mode makes WPF stop
        // painting it (blank overlay). Alpha is controlled via WPF
        // (Background/Opacity) instead. Found via the P5 OCR E2E pixel
        // evidence (marker color missing from the DWM-composited
        // monitor capture while the window was visible and uncloaked).
    }

    private void ApplyExtendedStyles()
    {
        if (_hwnd == IntPtr.Zero)
        {
            return;
        }
        int ex = GetWindowLong(_hwnd, GWL_EXSTYLE);
        ex |= WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        if (_mode == OverlayMode.ClickThrough)
        {
            ex |= WS_EX_TRANSPARENT;
        }
        else
        {
            ex &= ~WS_EX_TRANSPARENT;
        }
        SetWindowLong(_hwnd, GWL_EXSTYLE, ex);
    }

    /// <summary>
    /// Position in PHYSICAL screen pixels (supports negative coordinates
    /// for monitors to the left of the primary).
    /// </summary>
    public void PlaceAtPhysical(double x, double y, double width, double height)
    {
        // Window.Left/Top are in DIPs; convert via the source.
        if (PresentationSource.FromVisual(this) is HwndSource source)
        {
            var m = source.CompositionTarget.TransformToDevice;
            WindowStartupLocation = WindowStartupLocation.Manual;
            WindowState = WindowState.Normal;
            // DIP = physical / scale.
            Left = x / m.M11;
            Top = y / m.M22;
            Width = width / m.M11;
            Height = height / m.M22;
        }
        if (_hwnd != IntPtr.Zero)
        {
            SetWindowPos(_hwnd, HWND_TOPMOST,
                (int)x, (int)y, (int)width, (int)height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }

    /// <summary>Overlay did not steal focus (test hook).</summary>
    public bool IsNoActivateSet()
    {
        if (_hwnd == IntPtr.Zero)
        {
            return false;
        }
        return (GetWindowLong(_hwnd, GWL_EXSTYLE) & WS_EX_NOACTIVATE) != 0;
    }

    public bool IsClickThroughSet()
    {
        if (_hwnd == IntPtr.Zero)
        {
            return false;
        }
        return (GetWindowLong(_hwnd, GWL_EXSTYLE) & WS_EX_TRANSPARENT) != 0;
    }

    public bool IsTopmostSet()
    {
        if (_hwnd == IntPtr.Zero)
        {
            return false;
        }
        return (GetWindowLong(_hwnd, GWL_EXSTYLE) & WS_EX_TOPMOST) != 0;
    }

    public void Dispose()
    {
        if (IsLoaded)
        {
            Close();
        }
        _hwnd = IntPtr.Zero;
    }
}

/// <summary>
/// Renders synthetic RenderPlans (P4 stage; P5/P6 swap real plans in).
/// Each plan becomes a TextBlock row with protected runs highlighted.
/// </summary>
public static class SyntheticRenderer
{
    public static FrameworkElement Render(SyntheticPlan plan)
    {
        var panel = new System.Windows.Controls.StackPanel
        {
            Background = new SolidColorBrush(Color.FromArgb(200, 30, 30, 46)),
        };
        foreach (var run in plan.Runs)
        {
            var tb = new System.Windows.Controls.TextBlock
            {
                Text = run.Text,
                Foreground = run.IsProtected
                    ? new SolidColorBrush(Color.FromRgb(0xA5, 0xD6, 0xFF))
                    : new SolidColorBrush(Color.FromRgb(0xEC, 0xEC, 0xF1)),
                FontSize = 13,
                Margin = new Thickness(4, 1, 4, 1),
            };
            panel.Children.Add(tb);
        }
        return panel;
    }
}

public sealed record SyntheticPlan(string SegmentId, IReadOnlyList<SyntheticRun> Runs);
public sealed record SyntheticRun(string Text, bool IsProtected);
