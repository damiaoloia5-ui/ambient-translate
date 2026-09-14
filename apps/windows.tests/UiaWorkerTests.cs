using AmbientTranslate.Windows.Screen;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

public class UiaWorkerTests
{
    [Fact]
    public void Extract_desktop_returns_within_deadline()
    {
        // Extract from the desktop with a short deadline: proves MTA
        // thread spawn, COM init, traversal with timeout, and password
        // filtering path execute without hanging.
        var result = UiaWorker.Extract(IntPtr.Zero, timeoutMs: 1000);
        Assert.True(result.ElapsedMs < 3000, $"took {result.ElapsedMs}ms");
        // Desktop always has some text (taskbar, windows, etc.).
        // On a headless CI there may be zero items; the important part
        // is that it returns.
        Assert.NotNull(result);
    }

    [Fact]
    public void Extract_text_items_respect_size_bound()
    {
        var result = UiaWorker.Extract(IntPtr.Zero, timeoutMs: 500);
        foreach (var item in result.Items)
        {
            Assert.True(System.Text.Encoding.UTF8.GetByteCount(item.Text) <= 16 * 1024 + 1024,
                $"item {item.Id} exceeds 16KiB bound");
        }
    }

    [Fact]
    public void All_items_have_geometry()
    {
        var result = UiaWorker.Extract(IntPtr.Zero, timeoutMs: 500);
        foreach (var item in result.Items)
        {
            Assert.True(item.Width >= 0 && item.Height >= 0, $"negative size for {item.Id}");
        }
    }

    [Fact]
    public void Uia_text_item_record_equality()
    {
        var a = new UiaTextItem("i1", "Hello", "Text", "BODY", 1, 2, 3, 4);
        var b = new UiaTextItem("i1", "Hello", "Text", "BODY", 1, 2, 3, 4);
        Assert.Equal(a, b);
    }
}
