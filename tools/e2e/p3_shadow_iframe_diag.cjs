// Verify shadow DOM + iframe fixtures through the real path.
const { chromium } = require('playwright');

const EXT_DIR = process.env.EXT_DIR;

(async () => {
  const ctx = await chromium.launchPersistentContext('', { channel: 'msedge', headless: false,
    args: ['--disable-extensions-except=' + process.env.EXT_DIR, '--load-extension=' + EXT_DIR] });
  const page = await ctx.newPage();
  const logs = [];
  page.on('console', m => { const t = m.text(); if (t.includes('ambient')) logs.push(t.slice(0, 200)); });

  let worker = null;
  for (const w of ctx.serviceWorkers()) if (w.url().startsWith('chrome-extension://')) worker = w;

  for (const name of ['13_open_shadow_dom', '12_same_origin_iframe']) {
    await page.goto(`http://127.0.0.1:8124/${name}.html`, { waitUntil: 'load' });
    await page.waitForTimeout(2000); // fixture scripts attach shadow / fill iframe
    const pre = await page.evaluate(() => {
      const frame = document.getElementById('childFrame');
      try {
        const doc = frame?.contentDocument;
        return doc ? 'pre-drive: ' + JSON.stringify((doc.body?.innerText ?? '').slice(0, 60)) : 'pre-drive: NULL doc';
      } catch (e) { return 'pre-drive THROWN: ' + e.message; }
    });
    console.log(name + ' ' + pre);
    const drv = await worker.evaluate(async () => {
      const tabs = await new Promise(r => chrome.tabs.query({ active: true, currentWindow: true }, r));
      const id = tabs[0] && tabs[0].id;
      return await new Promise(resolve => {
        chrome.tabs.sendMessage(id, { type: 'translate-page', mode: 'TRANSLATED' },
          r => resolve({ ok: !!r, err: chrome.runtime.lastError?.message ?? null }));
      });
    });
    await page.waitForTimeout(6000);
    const probe = await page.evaluate(() => {
      const cnt = s => { let n = 0; for (const c of s) { if (c >= '\u4e00' && c <= '\u9fff') n++; } return n; };
      const shadowHost = document.getElementById('shadow-host');
      const shadowCjk = shadowHost?.shadowRoot ? cnt(shadowHost.shadowRoot.textContent ?? '') : -1;
      const frame = document.getElementById('childFrame');
      let iframeInfo = 'none';
      let iframeCjk = -1;
      try {
        const doc = frame?.contentDocument;
        if (doc) {
          iframeCjk = cnt(doc.body?.innerText ?? '');
          iframeInfo = `text="${(doc.body?.innerText ?? '').slice(0, 60).replace(/\n/g, '/')}"`;
        } else {
          iframeInfo = 'contentDocument NULL';
        }
      } catch (e) {
        iframeInfo = 'ACCESS THROWN: ' + e.message;
      }
      const bodyCjk = cnt(document.body.innerText);
      return { shadowCjk, iframeCjk, bodyCjk, iframeInfo };
    });
    console.log(`${name}: drive=${JSON.stringify(drv)} ${JSON.stringify(probe)}`);
  }
  await ctx.close();
})().catch(e => { console.error('ERR=' + e.message); process.exit(1); });
