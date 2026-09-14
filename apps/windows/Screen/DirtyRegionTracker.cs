// P5.3 Dirty region tracker: frame/tile difference, stable/dirty
// region merging, text fingerprint/geometry separation, OCR cache.
//
// Core guarantee: static content triggers ZERO re-translation; moving
// a window updates geometry only (no provider call); changed text
// creates a new revision.

using System.Collections.Concurrent;
using System.Security.Cryptography;

namespace AmbientTranslate.Windows.Screen;

public sealed record TileKey(int Tx, int Ty);

public sealed record TrackedRegion(
    string RegionId,
    string TextFingerprint,
    int X,
    int Y,
    int Width,
    int Height,
    uint Revision,
    long LastChangedMs,
    long LastStableMs)
{
    public bool IsStable(long nowMs, long stableMs = 500) => nowMs - LastChangedMs > stableMs;
}

public sealed class DirtyRegionTracker
{
    private readonly ConcurrentDictionary<TileKey, byte[]> _tileHashes = new();
    private readonly ConcurrentDictionary<string, TrackedRegion> _regions = new();
    private readonly ConcurrentDictionary<string, string> _ocrCache = new();
    private uint _revisionCounter;
    private long _lastFrameMs;

    public int TileGridSize { get; set; } = 64;

    // Frame diff --------------------------------------------------------

    /// <summary>
    /// Feed one frame's tile hashes; returns tiles that changed vs the
    /// previous frame. Callers only OCR the dirty tiles.
    /// </summary>
    public List<TileKey> FeedFrame(byte[,] tileHashes, long frameMs)
    {
        var dirty = new List<TileKey>();
        var height = tileHashes.GetLength(0);
        var tileCols = tileHashes.GetLength(1) / 32; // 32B SHA-256 per tile

        for (var y = 0; y < height; y++)
        {
            for (var x = 0; x < tileCols; x++)
            {
                var key = new TileKey(x, y);
                var hash = new byte[32];
                for (var i = 0; i < 32; i++)
                {
                    hash[i] = tileHashes[y, x * 32 + i];
                }
                if (_tileHashes.TryGetValue(key, out var prev) && !prev.SequenceEqual(hash))
                {
                    dirty.Add(key);
                    _tileHashes[key] = hash;
                }
                else if (!_tileHashes.ContainsKey(key))
                {
                    dirty.Add(key);
                    _tileHashes[key] = hash;
                }
            }
        }
        _lastFrameMs = frameMs;
        return dirty;
    }

    // Stable/dirty region merging ----------------------------------------

    /// <summary>
    /// Merge dirty tiles into contiguous dirty rectangles (row-run
    /// expansion). Returns rectangles in screen coordinates.
    /// </summary>
    public List<(int x, int y, int w, int h)> MergeDirtyTiles(IEnumerable<TileKey> dirty)
    {
        // Simple approach: bounding-box per row-run, then vertical merge.
        var byRow = dirty.GroupBy(t => t.Ty).OrderBy(g => g.Key).ToList();
        var runs = new List<(int x, int y, int w, int h)>();
        foreach (var row in byRow)
        {
            var cols = row.Select(t => t.Tx).Distinct().OrderBy(c => c).ToList();
            var runStart = cols[0];
            var runLen = 1;
            for (var i = 1; i <= cols.Count; i++)
            {
                if (i < cols.Count && cols[i] == cols[i - 1] + 1)
                {
                    runLen++;
                }
                else
                {
                    runs.Add((runStart * TileGridSize, row.Key * TileGridSize,
                        runLen * TileGridSize, TileGridSize));
                    if (i < cols.Count)
                    {
                        runStart = cols[i];
                        runLen = 1;
                    }
                }
            }
        }
        // Vertical merge: merge vertically adjacent identical-x runs.
        var merged = new List<(int x, int y, int w, int h)>();
        foreach (var run in runs)
        {
            var absorbed = false;
            for (var i = 0; i < merged.Count; i++)
            {
                var m = merged[i];
                if (m.x == run.x && m.w == run.w && m.y + m.h == run.y)
                {
                    merged[i] = (m.x, m.y, m.w, m.h + run.h);
                    absorbed = true;
                    break;
                }
            }
            if (!absorbed)
            {
                merged.Add(run);
            }
        }
        return merged;
    }

    // Text tracking with fingerprint/geometry separation ---------------

    /// <summary>
    /// Update a tracked text region. Same text at a new position =
    /// geometry-only update (NO new revision, NO re-translation).
    /// Changed text = new revision (re-translate).
    /// </summary>
    public (TrackedRegion region, bool textChanged) TrackRegion(
        string regionId, string text, int x, int y, int w, int h, long nowMs)
    {
        var fingerprint = Fingerprint(text);
        var existing = _regions.GetValueOrDefault(regionId);
        if (existing is not null)
        {
            if (existing.TextFingerprint == fingerprint)
            {
                // Same text: geometry-only update.
                var updated = existing with { X = x, Y = y, Width = w, Height = h, LastStableMs = nowMs };
                _regions[regionId] = updated;
                return (updated, false);
            }
            // Changed text: new revision.
            var revised = existing with
            {
                TextFingerprint = fingerprint,
                X = x, Y = y, Width = w, Height = h,
                Revision = ++_revisionCounter,
                LastChangedMs = nowMs,
            };
            _regions[regionId] = revised;
            return (revised, true);
        }
        var created = new TrackedRegion(regionId, fingerprint, x, y, w, h,
            ++_revisionCounter, nowMs, nowMs);
        _regions[regionId] = created;
        return (created, true);
    }

    // OCR cache ----------------------------------------------------------

    public string? GetCachedOcr(byte[] imageHash)
    {
        return _ocrCache.GetValueOrDefault(Convert.ToHexString(imageHash));
    }

    public void PutCachedOcr(byte[] imageHash, string text)
    {
        _ocrCache[Convert.ToHexString(imageHash)] = text;
    }

    public int CacheSize => _ocrCache.Count;

    public void ClearCache() => _ocrCache.Clear();

    public IReadOnlyDictionary<string, TrackedRegion> Regions => _regions;

    public static string Fingerprint(string text)
    {
        var hash = SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(text));
        return Convert.ToHexString(hash)[..16];
    }
}
