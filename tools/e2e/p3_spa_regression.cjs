// P3 SPA rapid-navigation regression: translations from route A must
// never write onto routes B/C. Drives the real extension path through
// three rapid route changes with delayed broker replies, then checks
// for stale writes and duplicate renders.
const { chromium } = require('playwright');

(async () => {
  const ctx = await chromium.launchPersistentContext('', { channel: 'msedge', headless: false,
    args: ['--disable-extensions-except=' + process.env.EXT_DIR, '--load-extension=' + process.env.EXT_DIR] });
  const page = await ctx.newPage();
  const logs = [];
  page.on('console', m => { const t = m.text(); if (t.includes('ambient')) logs.push(t.slice(0, 200)); });
  page.on('pageerror', e => logs.push('PGERR:' + e.message.slice(0, 150)));

  await page.goto('http://127.0.0.1:8124/11_spa_navigation.html', { waitUntil: 'load' });
  await page.waitForTimeout(1500);
  let worker = null;
  for (const w of ctx.serviceWorkers()) if (w.url().startsWith('chrome-extension://')) worker = w;

  // Route A: translate.
  const driveA = await worker.evaluate(async () => {
    const tabs = await new Promise(r => chrome.tabs.query({ active: true, currentWindow: true }, r));
    return await new Promise(resolve => {
      chrome.tabs.sendMessage(tabs[0].id, { type: 'translate-page', mode: 'TRANSLATED' },
        r => resolve({ ok: !!r }));
    });
  });
  // Wait only 500ms: A's batches are IN FLIGHT.
  await page.waitForTimeout(500);
  // Route B.
  await page.evaluate(() => {
    for (const b of document.querySelectorAll('button')) if (b.textContent.includes('Page 2')) b.click();
  });
  // Route C after another 400ms (A and B both in flight/pending).
  await page.waitForTimeout(400);
  await page.evaluate(() => {
    history.pushState({}, '', '/page3');
    document.getElementById('title').textContent = 'Page Three';
    const c = document.getElementById('content');
    c.innerHTML = '<p>Route C unique paragraph about zebras.</p><p id="marker-c">Route C marker content.</p>';
  });
  // Let all in-flight batches resolve.
  await page.waitForTimeout(10000);

  const probe = await page.evaluate(() => {
    const cnt = s => { let n = 0; for (const c of s) { if (c >= '\u4e00' && c <= '\u9fff') n++; } return n; };
    const marker = document.getElementById('marker-c');
    return {
      title: document.getElementById('title')?.textContent ?? '',
      markerPresent: !!marker,
      markerText: marker ? marker.textContent : '(missing)',
      markerCjk: marker ? cnt(marker.textContent) : -1,
      bodyCjk: cnt(document.body.innerText),
      path: location.pathname,
    };
  });
  const batchesAccepted = logs.filter(l => l.includes('batches accepted'));
  console.log('RESULT=' + JSON.stringify({ driveA: driveA.ok, probe, batchesAccepted: batchesAccepted.slice(0, 4), errors: logs.filter(l => l.startsWith('PGERR')).slice(0, 2) }));
  await ctx.close();
})().catch(e => { console.error('ERR=' + e.message); process.exit(1); });
