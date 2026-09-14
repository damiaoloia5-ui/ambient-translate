using System.IO;
using System.IO.Pipes;
using System.Text.Json;

namespace AmbientTranslate.Windows.Ipc;

/// <summary>
/// WPF-side named-pipe client for the Rust broker (docs/03): 4-byte LE
/// length + JSON framing, schema-major handshake, typed errors, and
/// reconnect. The UI never becomes the state owner; this class only
/// projects broker-owned state.
/// </summary>
public sealed class BrokerPipeClient : IDisposable
{
    public const int ProtocolMajor = 1;
    public const int FrameMax = 256 * 1024;
    public const string DefaultPipeName = "ambient-translate-broker";

    private NamedPipeClientStream? _stream;
    private readonly string _pipeName;

    public BrokerPipeClient(string? pipeName = null)
    {
        _pipeName = pipeName ?? DefaultPipeName;
    }

    public bool IsConnected => _stream?.IsConnected ?? false;

    public async Task<BrokerCapabilities> ConnectAsync(TimeSpan timeout, CancellationToken ct = default)
    {
        _stream?.Dispose();
        _stream = new NamedPipeClientStream(".", _pipeName, PipeDirection.InOut);
        await _stream.ConnectAsync((int)timeout.TotalMilliseconds, ct);

        var hello = SendAsync(new
        {
            type = "hello",
            schemaMajor = ProtocolMajor,
            requestId = "shell-hello",
        }, ct);
        var reply = await hello;
        var root = reply.RootElement;
        if (root.GetProperty("type").GetString() == "error")
        {
            var code = root.TryGetProperty("code", out var c) ? c.GetString() : "ERROR";
            var msg = root.TryGetProperty("message", out var m) ? m.GetString() : "";
            throw new BrokerProtocolException(code ?? "ERROR", msg ?? "handshake rejected");
        }
        if (root.GetProperty("schemaMajor").GetInt64() != ProtocolMajor)
        {
            throw new BrokerProtocolException("UNSUPPORTED_SCHEMA_MAJOR", "broker speaks a different major");
        }
        return new BrokerCapabilities(
            ProviderId: root.GetProperty("providerId").GetString() ?? "",
            ModelRevision: root.GetProperty("modelRevision").GetString() ?? "",
            WorkerState: root.GetProperty("workerState").GetString() ?? "",
            Offline: root.TryGetProperty("offline", out var off) && off.GetBoolean());
    }

    public async Task<JsonDocument> TranslateAsync(
        string sessionId,
        uint epoch,
        IReadOnlyList<(string id, string text)> segments,
        CancellationToken ct = default)
    {
        var reply = await SendAsync(new
        {
            type = "translate",
            schemaMajor = ProtocolMajor,
            requestId = $"shell-{Guid.NewGuid():N}",
            sessionId,
            documentEpoch = epoch,
            deadlineMonoMs = 120_000,
            segments = segments.Select(s => new { id = s.id, text = s.text }).ToArray(),
        }, ct);
        if ((string?)reply.RootElement.GetProperty("type").GetString() == "error")
        {
            var code = reply.RootElement.TryGetProperty("code", out var c) ? c.GetString() : "ERROR";
            var msg = reply.RootElement.TryGetProperty("message", out var m) ? m.GetString() : "";
            throw new BrokerProtocolException(code ?? "ERROR", msg ?? "");
        }
        return reply;
    }

    public async Task<JsonDocument> HealthAsync(CancellationToken ct = default)
    {
        return await SendAsync(new
        {
            type = "health",
            schemaMajor = ProtocolMajor,
            requestId = $"shell-h-{Guid.NewGuid():N}",
        }, ct);
    }

    public async Task CancelAsync(string sessionId, CancellationToken ct = default)
    {
        await SendAsync(new
        {
            type = "cancel",
            schemaMajor = ProtocolMajor,
            requestId = $"shell-c-{Guid.NewGuid():N}",
            sessionId,
        }, ct);
    }

    private async Task<JsonDocument> SendAsync(object message, CancellationToken ct)
    {
        var stream = _stream ?? throw new InvalidOperationException("not connected");
        var payload = JsonSerializer.SerializeToUtf8Bytes(message);
        if (payload.Length > FrameMax)
        {
            throw new BrokerProtocolException("FRAME_TOO_LARGE", $"{payload.Length} > {FrameMax}");
        }
        var header = BitConverter.GetBytes((uint)payload.Length);
        await stream.WriteAsync(header, ct);
        await stream.WriteAsync(payload, ct);
        await stream.FlushAsync(ct);
        return await ReadFrameAsync(stream, ct);
    }

    public static async Task<JsonDocument> ReadFrameAsync(Stream stream, CancellationToken ct)
    {
        var header = new byte[4];
        await ReadExactAsync(stream, header, ct);
        var len = BitConverter.ToUInt32(header, 0);
        if (len == 0 || len > FrameMax)
        {
            throw new BrokerProtocolException("BAD_FRAME_LENGTH", $"{len}");
        }
        var body = new byte[len];
        await ReadExactAsync(stream, body, ct);
        return JsonDocument.Parse(body);
    }

    public static async Task WriteFrameAsync(Stream stream, ReadOnlyMemory<byte> payload, CancellationToken ct)
    {
        var header = BitConverter.GetBytes((uint)payload.Length);
        await stream.WriteAsync(header, ct);
        await stream.WriteAsync(payload, ct);
        await stream.FlushAsync(ct);
    }

    private static async Task ReadExactAsync(Stream s, byte[] buf, CancellationToken ct)
    {
        var done = 0;
        while (done < buf.Length)
        {
            var n = await s.ReadAsync(buf.AsMemory(done), ct);
            if (n == 0)
            {
                throw new IOException("pipe closed");
            }
            done += n;
        }
    }

    public void Dispose() => _stream?.Dispose();
}

public sealed record BrokerCapabilities(
    string ProviderId,
    string ModelRevision,
    string WorkerState,
    bool Offline);

public sealed class BrokerProtocolException(string code, string message) : Exception($"[{code}] {message}")
{
    public string Code { get; } = code;
}
