// Minimal native-host connect probe: prints port connect/disconnect.
const { chromium } = require('playwright');
(async () => {
  const ctx = await chromium.launchPersistentContext('', {
    channel: 'msedge',
    headless: false,
    args: [
      '--disable-extensions-except=' + process.env.EXT_DIR,
      '--load-extension=' + process.env.EXT_DIR,
    ],
  });
  const page = await ctx.newPage();
  await page.goto('about:blank');
  await page.waitForTimeout(2500);
  let extId = '';
  for (const w of ctx.serviceWorkers()) {
    const m = w.url().match(/chrome-extension:\/\/([a-p]{32})\//);
    if (m) extId = m[1];
  }
  console.log('EXT_ID=' + extId);
  const r = await extId
    ? await (async () => {
        // Ask the background worker directly.
        for (const w of ctx.serviceWorkers()) {
          if (!w.url().startsWith('chrome-extension://')) continue;
          const result = await w.evaluate(async () => {
            return await new Promise((resolve) => {
              try {
                const p = chrome.runtime.connectNative('com.ambient_translate');
                p.onMessage.addListener((m) => resolve({ ok: true, first: m }));
                p.onDisconnect.addListener(() =>
                  resolve({ ok: false, err: chrome.runtime.lastError?.message ?? 'closed' }),
                );
                p.postMessage({ type: 'hello' });
                setTimeout(() => resolve({ ok: false, err: 'timeout' }), 8000);
              } catch (e) {
                resolve({ ok: false, err: String(e) });
              }
            });
          });
          return result;
        }
        return { ok: false, err: 'no worker' };
      })()
    : { ok: false, err: 'no ext id' };
  console.log('CONNECT=' + JSON.stringify(r));
  await ctx.close();
})().catch((e) => { console.error('ERR=' + e); process.exit(1); });
