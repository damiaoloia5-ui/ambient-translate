// Diagnose 07_table_data via the browser native host (the same broker
// the extension uses): send the 16 table cells and dump raw plan runs.
const { chromium } = require('playwright');

(async () => {
  const ctx = await chromium.launchPersistentContext('', { channel: 'msedge', headless: false,
    args: ['--disable-extensions-except=' + process.env.EXT_DIR, '--load-extension=' + process.env.EXT_DIR] });
  const page = await ctx.newPage();
  await page.goto('http://127.0.0.1:8124/01_plain_article.html', { waitUntil: 'load' });
  await page.waitForTimeout(1500);
  let worker = null;
  for (const w of ctx.serviceWorkers()) if (w.url().startsWith('chrome-extension://')) worker = w;
  const probe = await worker.evaluate(async () => {
    return await new Promise((resolve) => {
      const p = chrome.runtime.connectNative('com.ambient_translate');
      const replies = [];
      p.onMessage.addListener(m => replies.push(m));
      p.onDisconnect.addListener(() => resolve({ disconnected: true, replies, err: chrome.runtime.lastError?.message }));
      p.postMessage({ type: 'hello' });
      const cells = ["System Requirements","Component","Minimum","Recommended","Processor",
        "Dual-core 2.0 GHz","Quad-core 3.0 GHz","Memory","4 GB RAM","8 GB RAM",
        "Storage","1 GB available","5 GB available","Network","Broadband","Fiber optic"];
      p.postMessage({ type: 'translate', requestId: 'table-probe', segments: cells.map((t, i) => ({ id: 'c' + i, text: t })) });
      setTimeout(() => resolve({ disconnected: false, replies }), 25000);
    });
  });
  for (const rep of probe.replies) {
    if (rep.type !== 'result') { console.log(JSON.stringify(rep)); continue; }
    for (const r of rep.results) {
      const runs = r.plan?.runs ?? [];
      const txt = runs.map(x => x.text).join('|');
      console.log(`${r.id} action=${r.action} runs=[${txt}]`);
    }
  }
  await ctx.close();
})().catch(e => { console.error('ERR=' + e.message); process.exit(1); });
