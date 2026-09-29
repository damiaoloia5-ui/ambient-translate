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
    // The scheduler fire-and-forgets translation requests as ASR
    // partials arrive (~300ms apart). The pipe framing is strictly
    // request/response: two concurrent requests on one stream
    // interleave frames (garbage on the broker) and a second
    // ConnectAsync disposes the first's connection mid-handshake.
    // Serialize the whole connect+request critical section; callers
    // that are superseded while waiting cancel on their token.
    private readonly SemaphoreSlim _inFlight = new(1, 1);

    public bool IsConnected => _client.IsConnected;

    /// <summary>Translate one segment; returns the rendered Chinese
    /// text (protected spans already spliced by the broker).</summary>
    public async Task<string> TranslateAsync(
        string text, CancellationToken ct = default)
    {
        text = NormalizeAsrCasing(text);
        await _inFlight.WaitAsync(ct);
        try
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
                    // KEEP / DEFER / BLOCK are legitimate engine decisions
                    // ("no translation needed / not stable / blocked"),
                    // NOT failures — the segment renders as its source
                    // (docs/06 decision engine; e.g. all-caps fragments
                    // like "INSTALL" come back as KEEP with plan:null).
                    // Only TRANSLATE carries a plan; a missing/null plan
                    // WITH a translate action is a malformed reply.
                    var action = r.TryGetProperty("action", out var a)
                        ? a.GetString() : null;
                    if (action != "TRANSLATE" && action != "PARTIAL_TRANSLATE")
                    {
                        chinese += text;
                        continue;
                    }
                    if (!r.TryGetProperty("plan", out var plan)
                        || plan.ValueKind != JsonValueKind.Object)
                    {
                        throw new BrokerProtocolException("BAD_REPLY", "翻译结果格式异常");
                    }
                    foreach (var run in plan.GetProperty("runs").EnumerateArray())
                    {
                        chinese += run.GetProperty("text").GetString() ?? "";
                    }
                }
            }
            catch (KeyNotFoundException)
            {
                throw new BrokerProtocolException("BAD_REPLY", "翻译结果格式异常");
            }
            return chinese;
        }
        finally
        {
            _inFlight.Release();
        }
    }

    /// <summary>Epoch bump so late broker replies are rejected by the
    /// server session semantics after a reconnect.</summary>
    public void AdvanceEpoch() => _epoch++;

    /// <summary>
    /// The streaming ASR model emits ALL-CAPS hypotheses, and the
    /// decision engine's acronym rule word-KEEPs caps tokens
    /// ("STARTLED TO ADD" -> "中STARTLED至ADD" garbage). When a
    /// segment is almost entirely uppercase (the ASR shape), rewrite
    /// it to sentence case so it translates as prose. Mixed-case
    /// input — real acronyms like "NASA launched..." — is untouched.
    /// </summary>
    public static string NormalizeAsrCasing(string text)
    {
        var letters = 0;
        var upper = 0;
        foreach (var c in text)
        {
            if (!char.IsLetter(c)) continue;
            letters++;
            if (char.IsUpper(c)) upper++;
        }
        if (letters < 3 || upper * 100 < letters * 85) return text;
        var chars = text.ToLowerInvariant().ToCharArray();
        for (var i = 0; i < chars.Length; i++)
        {
            if (!char.IsLetter(chars[i])) continue;
            chars[i] = char.ToUpperInvariant(chars[i]);
            break;
        }
        return new string(chars);
    }

    public void Dispose() => _client.Dispose();
}
