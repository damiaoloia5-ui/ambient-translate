// Diagnose the 07_table_data duplication: dump per-cell textContent
// after translation + the ambient console trail.
const { chromium } = require('playwright');

(async () => {
  const ctx = await chromium.launchPersistentContext('', { channel: 'msedge', headless: false,
    args: ['--disable-extensions-except=' + process.env.EXT_DIR, '--load-extension=' + process.env.EXT_DIR] });
  const page = await ctx.newPage();
  const logs = [];
  page.on('console', m => { const t = m.type() + ':' + m.text(); if (t.includes('ambient')) logs.push(t.slice(0, 250)); });

  await page.goto('http://127.0.0.1:8124/07_table_data.html', { waitUntil: 'load' });
  await page.waitForTimeout(1000);

  let worker = null;
  for (const w of ctx.serviceWorkers()) if (w.url().startsWith('chrome-extension://')) worker = w;
  const drv = await worker.evaluate(async () => {
    const tabs = await new Promise(r => chrome.tabs.query({ active: true, currentWindow: true }, r));
    const id = tabs[0] && tabs[0].id;
    return await new Promise(resolve => {
      chrome.tabs.sendMessage(id, { type: 'translate-page', mode: 'TRANSLATED' },
        r => resolve({ ok: !!r, err: chrome.runtime.lastError?.message ?? null }));
    });
  });
  logs.push('DRIVE:' + JSON.stringify(drv));
  await page.waitForTimeout(8000);

  const cells = await page.evaluate(() => {
    const rows = [];
    for (const tr of document.querySelectorAll('tr')) {
      rows.push(Array.from(tr.cells).map(c => c.textContent.trim()));
    }
    return rows;
  });
  logs.push('CELLS:' + JSON.stringify(cells));

  const text = await page.evaluate(() => document.body.innerText.slice(0, 400));
  logs.push('INNERTEXT:' + JSON.stringify(text));
  console.log(logs.join('\n'));
  await ctx.close();
})().catch(e => { console.error('ERR=' + e.message); process.exit(1); });
