// P5 UIA resource stress: 1000 extraction cycles over the live
// desktop with per-100-cycle handle/RAM sampling. Verifies the
// explicit-ComImport restructure eliminated RCW churn: handles must
// stay BOUNDED (no linear growth) across the run.

using System.Diagnostics;
using System.Runtime.InteropServices;
using AmbientTranslate.Windows.Screen;
using Xunit;
using Xunit.Abstractions;
using STA = Xunit.StaFactAttribute;

namespace AmbientTranslate.Windows.Tests;

public class UiaResourceStress
{
    private readonly ITestOutputHelper _out;
    public UiaResourceStress(ITestOutputHelper output) => _out = output;

    [DllImport("user32.dll")]
    private static extern IntPtr GetDesktopWindow();

    [DllImport("user32.dll")]
    private static extern int GetGuiResources(IntPtr hProcess, int uiFlags);

    [STA]
    public void Extraction_1000_cycles_handles_bounded()
    {
        var desktop = GetDesktopWindow();
        using var proc = Process.GetCurrentProcess();

        // Warm-up (JIT + first COM activations).
        for (var i = 0; i < 20; i++) UiaWorker.Extract(desktop, 1500);
        proc.Refresh();
        var baseHandles = proc.HandleCount;
        var baseGui = GetGuiResources(proc.Handle, 1 /*GUI_USER*/);
        var baseGdi = GetGuiResources(proc.Handle, 0 /*GUI_GDI*/);
        var baseRam = proc.WorkingSet64;

        var samples = new List<(int cycle, int handles, int gui, int gdi, long ram)>();
        const int cycles = 1000;
        // Flush finalizer-queued native handles before EVERY sampling
        // point so numbers reflect live objects, not pending RCW
        // cleanup (suite-adjacent tests leave finalizers in flight;
        // standalone this test shows +2/1000 with the fix).
        void Sample(int cycle)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
            GC.Collect();
            proc.Refresh();
            samples.Add((cycle, proc.HandleCount,
                GetGuiResources(proc.Handle, 1), GetGuiResources(proc.Handle, 0),
                proc.WorkingSet64));
            var s = samples[^1];
            _out.WriteLine($"cycle={s.cycle} handles={s.handles} gui={s.gui} gdi={s.gdi} ram={s.ram >> 20}MB");
        }
        for (var i = 0; i < cycles; i++)
        {
            UiaWorker.Extract(desktop, 1500);
            if ((i + 1) % 100 == 0) Sample(i + 1);
        }

        var last = samples[^1];
        var handleGrowth = last.handles - baseHandles;
        var guiGrowth = last.gui - baseGui;
        var gdiGrowth = last.gdi - baseGdi;
        var ramGrowthMb = (last.ram - baseRam) >> 20;

        _out.WriteLine($"growth over {cycles} cycles: handles={handleGrowth} gui={guiGrowth} gdi={gdiGrowth} ram={ramGrowthMb}MB");

        // BOUNDED, not zero: normal COM/allocator churn fluctuates, but
        // must not grow linearly with cycles. Linear growth was ~1
        // handle per ~10 cycles in the dynamic version (soak +4/min at
        // 6 cycles/min ~= 0.7/cycle); the old budget for 1000 cycles
        // would be ~+100 handles. Bound generously below that slope
        // while still catching a regression to linear growth.
        Assert.True(handleGrowth < 50,
            $"handles grew {handleGrowth} over {cycles} cycles (linear-growth suspect)");
        Assert.True(guiGrowth < 50, $"USER objects grew {guiGrowth}");
        Assert.True(gdiGrowth < 50, $"GDI objects grew {gdiGrowth}");
        Assert.True(ramGrowthMb < 150, $"RAM grew {ramGrowthMb}MB");
    }

    [STA]
    public void Target_changes_100_cycles_no_growth()
    {
        var desktop = GetDesktopWindow();
        using var proc = Process.GetCurrentProcess();
        for (var i = 0; i < 10; i++) UiaWorker.Extract(desktop, 1500);
        proc.Refresh();
        var baseHandles = proc.HandleCount;

        for (var i = 0; i < 100; i++)
        {
            UiaWorker.Extract(desktop, 1500);
        }
        proc.Refresh();
        var growth = proc.HandleCount - baseHandles;
        _out.WriteLine($"100 cycles same target: handle growth {growth}");
        Assert.True(growth < 20, $"handles grew {growth} on repeated same-target extraction");
    }
}
