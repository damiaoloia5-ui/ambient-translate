using AmbientTranslate.Windows.Screen;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

public class DirtyRegionTrackerTests
{
    private static byte[] MakeTileHash(byte seed)
    {
        var hash = new byte[32];
        for (var i = 0; i < 32; i++)
        {
            hash[i] = (byte)(seed + i);
        }
        return hash;
    }

    [Fact]
    public void Static_page_produces_zero_dirty_tiles_on_second_frame()
    {
        var tracker = new DirtyRegionTracker { TileGridSize = 64 };
        var frame = new byte[2, 64]; // 2 rows, 2 tiles per row (32B each)
        for (var y = 0; y < 2; y++)
        {
            for (var x = 0; x < 2; x++)
            {
                var hash = MakeTileHash((byte)(y * 10 + x));
                for (var i = 0; i < 32; i++)
                {
                    frame[y, x * 32 + i] = hash[i];
                }
            }
        }

        var first = tracker.FeedFrame(frame, 1000);
        Assert.Equal(4, first.Count); // all new

        var second = tracker.FeedFrame(frame, 2000);
        Assert.Empty(second); // static: ZERO dirty tiles
    }

    [Fact]
    public void Changed_text_creates_new_revision()
    {
        var tracker = new DirtyRegionTracker();
        var (r1, changed1) = tracker.TrackRegion("r1", "Hello world", 10, 20, 100, 30, 1000);
        Assert.True(changed1);
        Assert.Equal((uint)1, r1.Revision);

        var (r2, changed2) = tracker.TrackRegion("r1", "Goodbye world", 10, 20, 100, 30, 2000);
        Assert.True(changed2, "different text must create new revision");
        Assert.Equal(r1.Revision + 1, r2.Revision);
    }

    [Fact]
    public void Moved_window_geometry_only_no_revision()
    {
        var tracker = new DirtyRegionTracker();
        var (_, _) = tracker.TrackRegion("r1", "Hello", 10, 20, 100, 30, 1000);
        var (moved, changed) = tracker.TrackRegion("r1", "Hello", 50, 80, 100, 30, 2000);

        Assert.False(changed, "same text at new position: geometry only");
        Assert.Equal(50, moved.X);
        Assert.Equal(80, moved.Y);
        // Revision unchanged — NO re-translation triggered.
        Assert.Equal((uint)1, moved.Revision);
    }

    [Fact]
    public void Same_text_new_position_is_not_lost()
    {
        var tracker = new DirtyRegionTracker();
        tracker.TrackRegion("r1", "Same text", 0, 0, 100, 30, 1000);
        var (r, _) = tracker.TrackRegion("r1", "Same text", 500, 500, 100, 30, 2000);
        Assert.Equal(500, r.X);
        Assert.Equal(500, r.Y);
    }

    [Fact]
    public void Ocr_cache_roundtrip()
    {
        var tracker = new DirtyRegionTracker();
        var hash = new byte[] { 1, 2, 3, 4 };
        tracker.PutCachedOcr(hash, "cached text");
        Assert.Equal("cached text", tracker.GetCachedOcr(hash));
        Assert.Null(tracker.GetCachedOcr(new byte[] { 9, 9, 9, 9 }));
        Assert.Equal(1, tracker.CacheSize);
        tracker.ClearCache();
        Assert.Equal(0, tracker.CacheSize);
    }

    [Fact]
    public void Merge_dirty_tiles_row_runs()
    {
        var tracker = new DirtyRegionTracker { TileGridSize = 64 };
        var dirty = new[]
        {
            new TileKey(0, 0), new TileKey(1, 0), new TileKey(2, 0), // row 0: cols 0-2
            new TileKey(0, 1), new TileKey(1, 1),                     // row 1: cols 0-1
        };
        var merged = tracker.MergeDirtyTiles(dirty);
        // Row 0 run (0,0,192,64) and row 1 run (0,64,128,64) don't merge
        // (different widths) — both present.
        Assert.Contains(merged, r => r == (0, 0, 192, 64));
        Assert.Contains(merged, r => r == (0, 64, 128, 64));
    }

    [Fact]
    public void Merge_dirty_tiles_vertical_merge()
    {
        var tracker = new DirtyRegionTracker { TileGridSize = 64 };
        var dirty = new[]
        {
            new TileKey(0, 0), new TileKey(1, 0), // row 0: cols 0-1
            new TileKey(0, 1), new TileKey(1, 1), // row 1: cols 0-1 (same x/w)
        };
        var merged = tracker.MergeDirtyTiles(dirty);
        // Identical x/w vertically adjacent: merge into 2-tile-tall rect.
        Assert.Single(merged);
        Assert.Equal((0, 0, 128, 128), merged[0]);
    }

    [Fact]
    public void Fingerprint_is_deterministic_and_sensitive()
    {
        Assert.Equal(DirtyRegionTracker.Fingerprint("abc"), DirtyRegionTracker.Fingerprint("abc"));
        Assert.NotEqual(DirtyRegionTracker.Fingerprint("abc"), DirtyRegionTracker.Fingerprint("abd"));
        Assert.NotEqual(DirtyRegionTracker.Fingerprint("a"), DirtyRegionTracker.Fingerprint("ab"));
    }

    [Fact]
    public void Stability_requires_elapsed_time()
    {
        var tracker = new DirtyRegionTracker();
        var (r, _) = tracker.TrackRegion("r1", "text", 0, 0, 10, 10, 1000);
        Assert.False(r.IsStable(1200, 500)); // only 200ms elapsed
        Assert.True(r.IsStable(2000, 500));  // 1000ms elapsed
    }
}
