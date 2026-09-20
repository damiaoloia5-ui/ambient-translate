// Large-page batch E2E: 520-segment local fixture + www.python.org.
// Verifies: viewport receives Chinese first, batches are bounded, no
// single >30s blocking batch, page remains responsive.
const { chromium } = require('playwright');

const CHANNEL = process.env.CHANNEL || 'msedge';
const EXT_DIR = process.env.EXT_DIR;
const URL = process.env.LARGE_URL;

(async () => {
  const opts = { headless: false, args: ['--disable-extensions-except=' + EXT_DIR, '--load-extension=' + EXT_DIR, '--no-proxy-server'] };
  if (CHANNEL !== 'chromium') opts.channel = CHANNEL;
  const ctx = await chromium.launchPersistentContext('', opts);
  const page = await ctx.newPage();
  const logs = [];
  page.on('console', m => { const t = m.text(); if (t.includes('ambient')) logs.push(t.slice(0, 160)); });

  await page.goto(URL, { waitUntil: 'domcontentloaded', timeout: 60000 });
  await page.waitForTimeout(1500);
  let worker = null;
  for (const w of ctx.serviceWorkers()) if (w.url().startsWith('chrome-extension://')) worker = w;

  const t0 = Date.now();
  const drv = await worker.evaluate(async () => {
    const tabs = await new Promise(r => chrome.tabs.query({ active: true, currentWindow: true }, r));
    const id = tabs[0] && tabs[0].id;
    return await new Promise(resolve => {
      chrome.tabs.sendMessage(id, { type: 'translate-page', mode: 'TRANSLATED' },
        r => resolve({ ok: !!r, err: chrome.runtime.lastError?.message ?? null }));
    });
  });
  if (!drv.ok) { console.log('DRIVE_FAIL:' + drv.err); await ctx.close(); process.exit(1); }

  // Track when the VIEWPORT first shows Chinese vs deeper content.
  let firstViewportCjkMs = null;
  let cjkAt = 0;
  const deadline = Date.now() + 90000;
  while (Date.now() < deadline) {
    await page.waitForTimeout(500);
    const cjk = await page.evaluate(() => {
      const cnt = s => { let n = 0; for (const c of s) { if (c >= '\u4e00' && c <= '\u9fff') n++; } return n; };
      const vh = window.innerHeight;
      let viewCjk = 0, deepCjk = 0;
      const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      let n;
      while ((n = walker.nextNode())) {
        const r = n.parentElement.getBoundingClientRect();
        if (r.bottom >= 0 && r.top <= vh) viewCjk += cnt(n.data);
        else deepCjk += cnt(n.data);
      }
      return { viewCjk, deepCjk };
    });
    if (firstViewportCjkMs === null && cjk.viewCjk > 10) firstViewportCjkMs = Date.now() - t0;
    if (cjk.viewCjk > 10) cjkAt = Math.max(cjkAt, cjk.viewCjk);
    if (cjk.viewCjk > 100 && cjk.deepCjk > 100) break;
  }
  // Page responsiveness probe.
  const respMs = await page.evaluate(() => {
    const t = performance.now();
    let x = 0;
    for (let i = 0; i < 1e6; i++) x += i;
    return performance.now() - t;
  });
  const total = await page.evaluate(() => {
    let cjk = 0, nodes = 0;
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    let n;
    while ((n = walker.nextNode())) {
      nodes++;
      for (const c of n.data) if (c >= '\u4e00' && c <= '\u9fff') cjk++;
    }
    return { cjk, nodes, scrollH: document.body.scrollHeight };
  });
  const batches = logs.filter(l => l.includes('batches:'));
  const accepted = logs.filter(l => l.includes('batches accepted'));
  console.log('RESULT=' + JSON.stringify({
    url: URL,
    firstViewportCjkMs,
    totalCjk: total.cjk,
    textNodes: total.nodes,
    busyLoopMs: Math.round(respMs),
    batchLogs: batches.slice(0, 3),
    acceptedLogs: accepted,
    ambientLogCount: logs.length,
  }));
  await ctx.close();
})().catch(e => { console.error('ERR=' + e.message); process.exit(1); });
