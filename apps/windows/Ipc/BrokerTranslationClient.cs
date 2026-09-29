using System.Text.Json;

namespace AmbientTranslate.Windows.Ipc;

/// <summary>Translation seam for the subtitle path.</summary>
public interface ISubtitleTranslator : IDisposable
{
    Task<string> TranslateAsync(string text, CancellationToken ct = default);
}

/// <summary>
/// Subtitle-path translation client: one pipe connection per run,
/// one-segment requests, human-mappable failures.
/// </summary>
public sealed class BrokerTranslationClient : ISubtitleTranslator
{
    private readonly BrokerPipeClient _client = new();
    private readonly string _sessionId = $"subtitle-{Guid.NewGuid():N}";
    private uint _epoch;

    public bool IsConnected => _client.IsConnected;

    /// <summary>Translate one segment; returns the rendered Chinese
    /// text (protected spans already spliced by the broker).</summary>
    public async Task<string> TranslateAsync(
        string text, CancellationToken ct = default)
    {
        var reply = await _client.TranslateAsync(
            _sessionId, _epoch,
            new[] { ("s0", text) }, ct);
        string chinese = "";
        try
        {
            foreach (var r in reply.RootElement.GetProperty("results").EnumerateArray())
            {
                if (r.TryGetProperty("plan", out var plan))
                {
                    foreach (var run in plan.GetProperty("runs").EnumerateArray())
                    {
                        chinese += run.GetProperty("text").GetString() ?? "";
                    }
                }
            }
        }
        catch (KeyNotFoundException)
        {
            throw new BrokerProtocolException("BAD_REPLY", "翻译结果格式异常");
        }
        return chinese;
    }

    /// <summary>Kept for the orchestrator's recovery policy: marks a
    /// new epoch so late broker replies are rejected by the server
    /// session semantics.</summary>
    public void AdvanceEpoch() => _epoch++;

    public void Dispose() => _client.Dispose();
}
