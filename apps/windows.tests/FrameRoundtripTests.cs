using System.IO;
using System.IO.Pipes;
using System.Text.Json;
using AmbientTranslate.Windows.Ipc;
using Xunit;

namespace AmbientTranslate.Windows.Tests;

public class FrameRoundtripTests
{
    [Fact]
    public async Task Frame_write_read_roundtrip()
    {
        using var server = new NamedPipeServerStream("ambient-test-frame", PipeDirection.InOut);
        using var client = new NamedPipeClientStream(".", "ambient-test-frame", PipeDirection.InOut);
        var serverTask = Task.Run(async () =>
        {
            await server.WaitForConnectionAsync();
            var doc = await BrokerPipeClient.ReadFrameAsync(server, CancellationToken.None);
            // Echo the same frame back.
            await BrokerPipeClient.WriteFrameAsync(
                server, JsonSerializer.SerializeToUtf8Bytes(doc.RootElement), CancellationToken.None);
        });
        await client.ConnectAsync(5000);

        using var msClient = new MemoryStreamProxy(client);
        await BrokerPipeClient.WriteFrameAsync(
            msClient, JsonSerializer.SerializeToUtf8Bytes(new { type = "hello", schemaMajor = 1 }), CancellationToken.None);
        var reply = await BrokerPipeClient.ReadFrameAsync(msClient, CancellationToken.None);
        await serverTask;

        Assert.Equal("hello", reply.RootElement.GetProperty("type").GetString());
    }

    [Fact]
    public async Task Oversized_frame_length_rejected()
    {
        var payload = new byte[] { 0xFF, 0xFF, 0xFF, 0xFF };
        using var mem = new MemoryStream(payload);
        await Assert.ThrowsAsync<BrokerProtocolException>(async () =>
            await BrokerPipeClient.ReadFrameAsync(mem, CancellationToken.None));
    }

    [Fact]
    public async Task Zero_length_rejected()
    {
        using var mem = new MemoryStream(new byte[] { 0, 0, 0, 0 });
        await Assert.ThrowsAsync<BrokerProtocolException>(() =>
            BrokerPipeClient.ReadFrameAsync(mem, CancellationToken.None));
    }

    /// Minimal duplex proxy so frame tests can run against a pipe or memory.
    private sealed class MemoryStreamProxy(Stream inner) : Stream
    {
        public override bool CanRead => inner.CanRead;
        public override bool CanSeek => false;
        public override bool CanWrite => inner.CanWrite;
        public override long Length => throw new NotSupportedException();
        public override long Position { get => throw new NotSupportedException(); set => throw new NotSupportedException(); }
        public override void Flush() => inner.Flush();
        public override int Read(byte[] buffer, int offset, int count) => inner.Read(buffer, offset, count);
        public override Task<int> ReadAsync(byte[] buffer, int offset, int count, CancellationToken ct)
            => inner.ReadAsync(buffer, offset, count, ct);
        public override void Write(byte[] buffer, int offset, int count) => inner.Write(buffer, offset, count);
        public override Task WriteAsync(byte[] buffer, int offset, int count, CancellationToken ct)
            => inner.WriteAsync(buffer, offset, count, ct);
        public override long Seek(long offset, SeekOrigin origin) => throw new NotSupportedException();
        public override void SetLength(long value) => throw new NotSupportedException();
    }
}
