#!/usr/bin/env python3
"""Minimal fake worker for broker handshake debugging: answers hello,
then translates every request by echoing the input tokens reversed
piece-wise (well-formed protocol, no model)."""
import json
import struct
import sys


def recv():
    raw = sys.stdin.buffer.read(4)
    if len(raw) < 4:
        sys.exit(0)
    (ln,) = struct.unpack("<I", raw)
    return json.loads(sys.stdin.buffer.read(ln))


def send(obj):
    data = json.dumps(obj).encode()
    sys.stdout.buffer.write(struct.pack("<I", len(data)))
    sys.stdout.buffer.write(data)
    sys.stdout.buffer.flush()


while True:
    msg = recv()
    t = msg.get("type")
    if t == "hello":
        send({
            "type": "capabilities", "providerId": "fake", "languages": ["en", "zh-Hans"],
            "offline": True, "supportsContext": False, "supportsStructuredTokens": True,
            "supportsPartial": False, "maxInputTokens": 512, "maxBatchBytes": 65536,
            "modelRevision": "fake-0", "licenseStatus": "APPROVED",
        })
    elif t == "translate":
        runs = [{"id": r["id"], "outputTokens": r["tokens"]} for r in msg["runs"]]
        send({"type": "result", "requestId": msg["requestId"], "runs": runs})
    elif t == "shutdown":
        send({"type": "bye"})
        break
