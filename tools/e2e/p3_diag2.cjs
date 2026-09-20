// Diagnose whether the content script is loaded and responds, via the
// real popup path (chrome.tabs.sendMessage from the service worker).
const { chromium } = require('playwright');

const CHANNEL = process.env.CHANNEL || 'chromium';
const EXT_DIR = process.env.EXT_DIR;
const URL = process.env.DIAG_URL || 'http://127.0.0.1:8124/01_plain_article.html';

(async () => {
  const opts = { headless: false, args: ['--disable-extensions-except=' + EXT_DIR, '--load-extension=' + EXT_DIR] };
  if (CHANNEL !== 'chromium') opts.channel = CHANNEL;
  const ctx = await chromium.launchPersistentContext('', opts);
  const logs = [];
  const page = await ctx.newPage();
  page.on('console', m => logs.push('PG:' + m.type() + ':' + m.text().slice(0, 300)));
  page.on('pageerror', e => logs.push('PGERR:' + e.message.slice(0, 300)));

  await page.goto(URL, { waitUntil: 'load' });
  await page.waitForTimeout(2000);

  let worker = null;
  for (const w of ctx.serviceWorkers()) {
    if (w.url().startsWith('chrome-extension://')) worker = w;
  }
  worker?.on('console', m => logs.push('SW:' + m.type() + ':' + m.text().slice(0, 300)));

  if (worker) {
    // 1) Is the content script present in the tab?
    const tabs = await worker.evaluate(async () => {
      return await new Promise((resolve) => {
        chrome.tabs.query({}, (ts) => resolve(ts.map(t => ({ id: t.id, url: t.url }))));
      });
    });
    logs.push('TABS:' + JSON.stringify(tabs));

    // 2) Send translate-page via the popup path to every tab (URLs are
    // hidden without the "tabs" permission).
    for (const t of tabs) {
      const resp = await worker.evaluate(async (id) => {
        return await new Promise((resolve) => {
          try {
            chrome.tabs.sendMessage(id, { type: 'translate-page', mode: 'TRANSLATED' }, (r) => {
              const err = chrome.runtime.lastError?.message;
              resolve({ response: r ?? null, err: err ?? null });
            });
          } catch (e) {
            resolve({ exception: String(e) });
          }
        });
      }, t.id);
      logs.push('SENDMSG:' + t.id + ':' + JSON.stringify(resp));
    }
  } else {
    logs.push('no-service-worker');
  }

  // 3) Wait and see whether the DOM changes.
  await page.waitForTimeout(15000);
  const body = await page.evaluate(() => document.body.innerText.slice(0, 300));
  logs.push('BODY:' + JSON.stringify(body));
  console.log('DIAG=' + JSON.stringify({ channel: CHANNEL, logs }, null, 1));
  await ctx.close();
})().catch(e => { console.error('DIAG_ERR=' + e); process.exit(1); });
