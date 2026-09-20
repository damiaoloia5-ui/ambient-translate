// P3-FULL public-site smoke: real public pages through the full
// extension path (popup message -> content script -> background ->
// native host -> broker -> RenderPlan -> DOM), headed, one channel per
// invocation. Verifies Chinese appears and code/URL content survives.
const { chromium } = require('playwright');

const CHANNEL = process.env.CHANNEL || 'msedge';
const EXT_DIR = process.env.EXT_DIR;
const URLS = JSON.parse(process.env.SMOKE_URLS || '[]');

(async () => {
  const opts = { headless: false, args: ['--disable-extensions-except=' + EXT_DIR, '--load-extension=' + EXT_DIR] };
  if (CHANNEL !== 'chromium') opts.channel = CHANNEL;
  const ctx = await chromium.launchPersistentContext('', opts);
  const page = await ctx.newPage();
  const errors = [];
  page.on('pageerror', e => errors.push('PGERR:' + e.message.slice(0, 200)));
  page.on('console', m => {
    const t = m.type() + ':' + m.text();
    if (t.includes('ambient') || m.type() === 'error') errors.push(t.slice(0, 300));
  });

  let worker = null;
  for (let i = 0; i < 20 && !worker; i++) {
    for (const w of ctx.serviceWorkers()) if (w.url().startsWith('chrome-extension://')) worker = w;
    if (!worker) await page.waitForTimeout(500);
  }

  const results = [];
  for (const item of URLS) {
    const obs = { url: item.url, ok: false, cjk: 0, keeps: {}, error: null, sample: '' };
    try {
      await page.goto(item.url, { waitUntil: 'domcontentloaded', timeout: 30000 });
      await page.waitForTimeout(2500);
      const drv = await worker.evaluate(async () => {
        const tabs = await new Promise(r => chrome.tabs.query({ active: true, currentWindow: true }, r));
        const id = tabs[0] && tabs[0].id;
        if (id == null) return { err: 'no-tab' };
        return await new Promise(resolve => {
          try {
            chrome.tabs.sendMessage(id, { type: 'translate-page', mode: 'TRANSLATED' }, r => {
              resolve({ ok: !!r, err: chrome.runtime.lastError?.message ?? null });
            });
          } catch (e) { resolve({ exception: String(e) }); }
        });
      });
      if (!drv || drv.err || drv.exception) {
        obs.error = JSON.stringify(drv);
        results.push(obs);
        continue;
      }
      // CJK delta: many public pages contain native CJK (language
      // switchers); only the INCREASE proves our translation.
      const cjk = await page.evaluate(async () => {
        const cnt = s => { let n = 0; for (const c of s) { if (c >= '\u4e00' && c <= '\u9fff') n++; } return n; };
        const before = cnt(document.body.innerText);
        const deadline = Date.now() + 30000;
        let bestDelta = 0;
        while (Date.now() < deadline) {
          await new Promise(r => setTimeout(r, 500));
          bestDelta = Math.max(bestDelta, cnt(document.body.innerText) - before);
          if (bestDelta > 10) return bestDelta;
        }
        return bestDelta;
      });
      obs.cjk = cjk;
      const text = await page.evaluate(() => document.body.innerText);
      for (const k of item.keep || []) obs.keeps[k] = text.includes(k);
      obs.sample = text.slice(0, 300);
      obs.ok = cjk >= 10 && Object.values(obs.keeps).every(Boolean);
    } catch (e) {
      obs.error = String(e && e.message ? e.message : e).slice(0, 250);
    }
    results.push(obs);
    console.error('SMOKE DONE ' + item.url);
  }
  await ctx.close();
  console.log('SMOKE=' + JSON.stringify({ channel: CHANNEL, results, errors: errors.slice(0, 5) }));
})().catch(e => { console.error('SMOKE_ERR=' + e); process.exit(1); });
