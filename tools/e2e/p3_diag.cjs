// Diagnose the content-script translate chain on one fixture with full
// page + service-worker console capture.
const { chromium } = require('playwright');

const CHANNEL = process.env.CHANNEL || 'chromium';
const EXT_DIR = process.env.EXT_DIR;
const URL = process.env.DIAG_URL || 'http://127.0.0.1:8124/01_plain_article.html';

(async () => {
  const opts = { headless: false, args: ['--disable-extensions-except=' + EXT_DIR, '--load-extension=' + EXT_DIR] };
  if (CHANNEL !== 'chromium') opts.channel = CHANNEL;
  const ctx = await chromium.launchPersistentContext('', opts);
  const logs = [];
  ctx.serviceWorkers().forEach(w => bind(w));
  ctx.on('serviceworker', w => bind(w));
  function bind(w) {
    logs.push('SW-UP:' + w.url());
    w.on('console', m => logs.push('SW:' + m.type() + ':' + m.text()));
    w.on('pageerror', e => logs.push('SWERR:' + e.message));
  }
  const page = await ctx.newPage();
  page.on('console', m => logs.push('PG:' + m.type() + ':' + m.text()));
  page.on('pageerror', e => logs.push('PGERR:' + e.message));

  await page.goto(URL, { waitUntil: 'load' });
  await page.waitForTimeout(1500);

  // Does a content script even exist in this page? Probe from the page
  // world: dispatch the event and see if ANY DOM text changes in 30s.
  const changed = await page.evaluate(async () => {
    const before = document.body.innerText;
    window.dispatchEvent(new CustomEvent('ambient-test-command', {
      detail: { type: 'translate-page', mode: 'TRANSLATED' },
    }));
    const deadline = Date.now() + 30000;
    while (Date.now() < deadline) {
      await new Promise(r => setTimeout(r, 500));
      if (document.body.innerText !== before) return 'changed';
    }
    return 'unchanged';
  });
  logs.push('DOM:' + changed);

  // Ask the service worker directly: is the native host reachable?
  let worker = null;
  for (const w of ctx.serviceWorkers()) {
    if (w.url().startsWith('chrome-extension://')) worker = w;
  }
  if (worker) {
    const probe = await worker.evaluate(async () => {
      return await new Promise((resolve) => {
        let settled = false;
        const done = (v) => { if (!settled) { settled = true; resolve(v); } };
        try {
          const p = chrome.runtime.connectNative('com.ambient_translate');
          const replies = [];
          p.onMessage.addListener(m => replies.push(m));
          p.onDisconnect.addListener(() => done({ disconnected: true, err: chrome.runtime.lastError?.message, replies }));
          p.postMessage({ type: 'hello' });
          p.postMessage({ type: 'translate', requestId: 'diag', segments: [{ id: 'a', text: 'The quick brown fox jumps over the lazy dog.' }] });
          setTimeout(() => done({ disconnected: false, replies }), 20000);
        } catch (e) {
          done({ exception: String(e) });
        }
      });
    });
    logs.push('NATIVE:' + JSON.stringify(probe));
  } else {
    logs.push('NATIVE:no-service-worker');
  }

  const body = await page.evaluate(() => document.body.innerText.slice(0, 400));
  logs.push('BODY:' + JSON.stringify(body));
  console.log('DIAG=' + JSON.stringify({ channel: CHANNEL, logs }, null, 1));
  await ctx.close();
})().catch(e => { console.error('DIAG_ERR=' + e); process.exit(1); });
