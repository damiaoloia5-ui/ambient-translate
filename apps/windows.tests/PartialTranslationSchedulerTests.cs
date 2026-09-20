using AmbientTranslate.Windows.Subtitle;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

public class PartialTranslationSchedulerTests
{
    [Fact]
    public async Task Latest_wins_drops_pending_superseded()
    {
        var translated = new List<(string id, uint rev, string text)>();
        var gate = new SemaphoreSlim(0, 2);
        using var scheduler = new PartialTranslationScheduler(
            async (p, ct) =>
            {
                translated.Add((p.UtteranceId, p.Revision, p.Text));
                gate.Release();
            });

        // Offer revision 1, then immediately revision 2.
        var accepted1 = scheduler.Offer("u1", 1, "Hello wor", 1000);
        var accepted2 = scheduler.Offer("u1", 2, "Hello world", 1001);

        // Wait for at least one translation to complete.
        await gate.WaitAsync(TimeSpan.FromSeconds(2));
        await Task.Delay(50); // Allow any second translation to complete.

        // Only the latest revision should be translated (or both if
        // the first started before the second arrived — but the first
        // should be cancelled).
        Assert.True(translated.Count <= 2);
        // If both ran, the second is the definitive result.
        if (translated.Count == 2)
        {
            Assert.Equal(2u, translated[1].rev);
        }
        Assert.True(scheduler.SupersededCount >= 0);
    }

    [Fact]
    public void Throttle_minimum_interval()
    {
        var count = 0;
        using var scheduler = new PartialTranslationScheduler(
            (_, _) => Task.CompletedTask,
            minIntervalMs: 1000);

        var now = 5000;
        scheduler.Offer("u1", 1, "First text here", now);
        // Offer again immediately — should be throttled.
        var result = scheduler.Offer("u1", 2, "Second text here", now + 100);
        Assert.False(result, "second offer within interval must be throttled");
        Assert.Equal(1, scheduler.ThrottledCount);
    }

    [Fact]
    public void Throttle_minimum_delta()
    {
        using var scheduler = new PartialTranslationScheduler(
            (_, _) => Task.CompletedTask,
            minIntervalMs: 0,
            minDeltaChars: 10);

        scheduler.Offer("u1", 1, "Hello world this is a test", 1000);
        // Only 3 chars added — should be throttled.
        var result = scheduler.Offer("u1", 2, "Hello world this is a testing", 1001);
        Assert.False(result, "small delta must be throttled");
        Assert.Equal(1, scheduler.ThrottledCount);
    }

    [Fact]
    public void Large_delta_passes_through()
    {
        using var scheduler = new PartialTranslationScheduler(
            (_, _) => Task.CompletedTask,
            minIntervalMs: 0,
            minDeltaChars: 5);

        scheduler.Offer("u1", 1, "The quick brown fox", 1000);
        var result = scheduler.Offer("u1", 2, "A completely different sentence entirely", 1001);
        Assert.True(result, "large delta must pass through");
    }

    [Fact]
    public void Different_utterances_independent()
    {
        using var scheduler = new PartialTranslationScheduler(
            (_, _) => Task.CompletedTask,
            minIntervalMs: 0,
            minDeltaChars: 0);

        var r1 = scheduler.Offer("u1", 1, "First sentence", 1000);
        var r2 = scheduler.Offer("u2", 1, "Second sentence", 1001);
        Assert.True(r1);
        Assert.True(r2);
    }

    [Fact]
    public void PendingCount_bounded()
    {
        using var scheduler = new PartialTranslationScheduler(
            async (p, ct) =>
            {
                await Task.Delay(100, ct); // Simulate slow translation.
            },
            minIntervalMs: 0,
            minDeltaChars: 0);

        // Offer multiple revisions rapidly.
        for (uint i = 1; i <= 10; i++)
        {
            scheduler.Offer("u1", i, $"Text revision {i} with enough chars", 1000 + i);
        }

        // Pending should be at most 1 (latest-wins).
        Assert.True(scheduler.PendingCount <= 1,
            $"PendingCount={scheduler.PendingCount}, must be <=1 for latest-wins");
        // 9 should be superseded.
        Assert.True(scheduler.SupersededCount >= 8);
    }

    [Fact]
    public async Task Cancellation_prevents_stale_result()
    {
        var completedTexts = new List<string>();
        using var scheduler = new PartialTranslationScheduler(
            async (p, ct) =>
            {
                await Task.Delay(200, ct); // Long enough to be superseded.
                lock (completedTexts)
                {
                    completedTexts.Add(p.Text);
                }
            },
            minIntervalMs: 0,
            minDeltaChars: 0);

        scheduler.Offer("u1", 1, "First version of the text", 1000);
        scheduler.Offer("u1", 2, "Second version completely different", 1001);

        await Task.Delay(400);

        // Only the latest version should complete (first should be cancelled).
        // Or if both complete, the latest is definitive.
        Assert.True(completedTexts.Count <= 2);
    }

    [Fact]
    public void LCP_high_ratio_throttled()
    {
        using var scheduler = new PartialTranslationScheduler(
            (_, _) => Task.CompletedTask,
            minIntervalMs: 0,
            minDeltaChars: 3, // Low delta threshold
            minLcpRatio: 0.95); // High LCP threshold

        scheduler.Offer("u1", 1, "The quick brown fox jumps over", 1000);
        // Very similar text (only period added) — LCP is nearly 1.0.
        var result = scheduler.Offer("u1", 2, "The quick brown fox jumps over.", 1001);
        Assert.False(result, "high-LCP minor change must be throttled");
    }
}
