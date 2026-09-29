using System.Text.Json;

namespace AmbientTranslate.Windows.Ipc;

/// <summary>Translation seam for the subtitle path.</summary>
public interface ISubtitleTranslator : IDisposable
{
    Task<string> TranslateAsync(string text, CancellationToken ct = default);
}

/// <summary>
/// Subtitle-path translation client: one pipe connection per run,
/// one-segment requests, human-mappable failures. Lazily connects
/// (hello handshake) before the first request and transparently
/// reconnects once if the connection dropped mid-run (broker
/// restart); a second loss in one run propagates to the caller.
/// </summary>
public sealed class BrokerTranslationClient : ISubtitleTranslator
{
    private readonly BrokerPipeClient _client = new();
    private readonly string _sessionId = $"subtitle-{Guid.NewGuid():N}";
    // Pipe protocol: documentEpoch must EQUAL the server session's
    // current epoch; fresh sessions start at 1 (epoch 0 is silently
    // stale -> results come back EMPTY).
    private uint _epoch = 1;
    private bool _helloDone;
    private bool _reconnectedOnce;

    public bool IsConnected => _client.IsConnected;

    /// <summary>Translate one segment; returns the rendered Chinese
    /// text (protected spans already spliced by the broker).</summary>
    public async Task<string> TranslateAsync(
        string text, CancellationToken ct = default)
    {
        if (!_helloDone || !_client.IsConnected)
        {
            if (_reconnectedOnce && _helloDone && !_client.IsConnected)
            {
                throw new BrokerProtocolException(
                    "PIPE_CLOSED", "翻译服务连接已断开");
            }
            await _client.ConnectAsync(TimeSpan.FromSeconds(5), ct);
            if (!_helloDone)
            {
                _helloDone = true;
            }
            else
            {
                _reconnectedOnce = true;
                // A reconnected broker has a FRESH session registry:
                // the epoch restarts at 1, it does not advance.
                _epoch = 1;
            }
        }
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

    /// <summary>Epoch bump so late broker replies are rejected by the
    /// server session semantics after a reconnect.</summary>
    public void AdvanceEpoch() => _epoch++;

    public void Dispose() => _client.Dispose();
}
