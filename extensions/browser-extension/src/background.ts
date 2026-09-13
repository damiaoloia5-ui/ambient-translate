/**
 * Background service worker (P3): owns the native-messaging port to
 * the broker (which embeds the CT2 model) and per-tab session state.
 * The background never trusts page-supplied SAFE labels — the broker
 * re-validates every segment from rawText (docs/03).
 */

const NATIVE_HOST = "com.ambient_translate";

interface PendingResolve {
  (value: unknown): void;
}

let port: chrome.runtime.Port | null = null;
let connectAttempt = 0;

function getPort(): chrome.runtime.Port | null {
  if (port) return port;
  try {
    port = chrome.runtime.connectNative(NATIVE_HOST);
    port.onMessage.addListener(handleHostMessage);
    port.onDisconnect.addListener(() => {
      port = null;
      connectAttempt += 1;
      console.warn("[ambient] native host disconnected", chrome.runtime.lastError?.message);
    });
    port.postMessage({ type: "hello" });
    return port;
  } catch (e) {
    console.warn("[ambient] connectNative failed", e);
    return null;
  }
}

type ResultSink = (value: unknown) => void;
const waiting = new Map<string, ResultSink>();

function handleHostMessage(msg: unknown): void {
  const m = msg as { type?: string; requestId?: string };
  if (m?.type === "result" && m.requestId && waiting.has(m.requestId)) {
    const sink = waiting.get(m.requestId)!;
    waiting.delete(m.requestId);
    sink(m);
  }
}

chrome.runtime.onMessage.addListener((msg, _sender, respond) => {
  if (msg.type === "translate-segments") {
    const p = getPort();
    if (!p) {
      respond({ type: "error", message: "native host unavailable" });
      return true;
    }
    const requestId = `bg-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
    waiting.set(requestId, respond as ResultSink);
    p.postMessage({
      type: "translate",
      requestId,
      segments: msg.segments.map((s: { id: string; rawText: string; sourceLanguage?: { tag?: string } }) => ({
        id: s.id,
        text: s.rawText,
      })),
    });
    return true; // async respond
  }
  return false;
});
