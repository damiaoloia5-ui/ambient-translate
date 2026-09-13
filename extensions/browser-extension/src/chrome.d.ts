/// <reference types="chrome" />

// Minimal ambient type surface for the chrome.* APIs we use; the
// official @types/chrome is heavy and unverifiable offline.
declare namespace chrome {
  namespace runtime {
    interface Port {
      postMessage(msg: unknown): void;
      onMessage: {
        addListener(cb: (msg: unknown) => void): void;
      };
      onDisconnect: {
        addListener(cb: () => void): void;
      };
    }
    function connectNative(host: string): Port;
    function sendMessage(msg: unknown): Promise<any>;
    function sendMessage(msg: unknown, cb: (response: any) => void): void;
    const lastError: { message?: string } | undefined;
    interface SenderEvent {
      addListener(
        cb: (msg: any, sender: unknown, respond: (response?: unknown) => void) => boolean | void,
      ): void;
    }
    const onMessage: SenderEvent;
  }
  namespace tabs {
    function query(q: { active?: boolean; currentWindow?: boolean }): Promise<
      { id?: number }[]
    >;
    function sendMessage(tabId: number, msg: unknown): Promise<any>;
  }
}
