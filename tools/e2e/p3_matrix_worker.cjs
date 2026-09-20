// P3-FULL browser matrix worker: loads the extension in one channel
// ('chromium' = Playwright bundled Chromium; 'msedge' = real Edge),
// walks the fixture list, drives the content-script translate path via
// the ambient-test-command window event, and returns raw observations
// per fixture. Verdicts are computed in Python.
const { chromium } = require('playwright');

const CHANNEL = process.env.CHANNEL || 'msedge';
const FIXTURES = JSON.parse(process.env.FIXTURES_JSON || '[]');
const BASE_URL = process.env.BASE_URL || 'http://127.0.0.1:8124';
const EXT_DIR = process.env.EXT_DIR;

// Content scripts live in an isolated world: page-world window events
// never reach them. Drive the REAL popup path instead — the service
// worker sends chrome.tabs.sendMessage('translate-page') — then poll
// the DOM for CJK (or any text change for numeric fixtures).
const DRIVE_SRC = `async () => {
  const cnt = s => { let n = 0; for (const c of String(s)) { if (c >= '\\u4e00' && c <= '\\u9fff') n++; } return n; };
  const before = document.body ? document.body.innerText : '';
  const deadline = Date.now() + 25000;
  while (Date.now() < deadline) {
    await new Promise(r => setTimeout(r, 300));
    const t = document.body ? document.body.innerText : '';
    if (cnt(t) > 0 || t !== before) return true;
  }
  return false;
}`;

const POPUP_DRIVE_SRC = `async () => {
  const tabs = await new Promise(r => chrome.tabs.query({ active: true, currentWindow: true }, r));
  const id = tabs[0] && tabs[0].id;
  if (id == null) return { err: 'no-active-tab' };
  return await new Promise(resolve => {
    try {
      chrome.tabs.sendMessage(id, { type: 'translate-page', mode: 'TRANSLATED' }, r => {
        const err = chrome.runtime.lastError?.message;
        resolve({ response: r ?? null, err: err ?? null });
      });
    } catch (e) { resolve({ exception: String(e) }); }
  });
}`;

const SNAP_SRC = `() => {
  const cnt = s => { let n = 0; for (const c of String(s)) { if (c >= '\\u4e00' && c <= '\\u9fff') n++; } return n; };
  const t = document.body ? document.body.innerText : '';
  return { bodyText: t.slice(0, 1600), cjk: cnt(t), title: document.title };
}`;

const IFRAME_SRC = `() => {
  const cnt = s => { let n = 0; for (const c of String(s)) { if (c >= '\\u4e00' && c <= '\\u9fff') n++; } return n; };
  const f = document.getElementById('childFrame');
  const t = f && f.contentDocument ? f.contentDocument.body.innerText : '';
  return { iframeText: t.slice(0, 400), iframeCjk: cnt(t) };
}`;

const SHADOW_SRC = `() => {
  const cnt = s => { let n = 0; for (const c of String(s)) { if (c >= '\\u4e00' && c <= '\\u9fff') n++; } return n; };
  const host = document.getElementById('shadow-host');
  const t = host && host.shadowRoot ? host.shadowRoot.textContent : '';
  return { shadowText: t.slice(0, 400), shadowCjk: cnt(t) };
}`;

const driveFn = new Function('return (' + DRIVE_SRC + ')')();
const popupDriveFn = new Function('return (' + POPUP_DRIVE_SRC + ')')();
const snapFn = new Function('return (' + SNAP_SRC + ')')();
const iframeFn = new Function('return (' + IFRAME_SRC + ')')();
const shadowFn = new Function('return (' + SHADOW_SRC + ')')();

function getWorker(ctx) {
  for (const w of ctx.serviceWorkers()) {
    if (w.url().startsWith('chrome-extension://')) return w;
  }
  return null;
}

async function drivePopup(ctx, page) {
  // The MV3 service worker can go idle between fixtures; re-acquire and
  // retry once if the evaluate call fails on a stale handle.
  for (let attempt = 0; attempt < 2; attempt++) {
    const worker = getWorker(ctx);
    if (!worker) { await page.waitForTimeout(1500); continue; }
    try {
      const r = await worker.evaluate(popupDriveFn);
      if (r && (r.exception || r.err)) return r;
      return r;
    } catch (e) {
      await page.waitForTimeout(1500);
    }
  }
  return { err: 'worker-unreachable' };
}

(async () => {
  const opts = {
    headless: false,
    args: [
      '--disable-extensions-except=' + EXT_DIR,
      '--load-extension=' + EXT_DIR,
    ],
  };
  // 'chromium' = Playwright bundled Chromium (real Google Chrome no
  // longer allows --load-extension, removed in v136); other values are
  // Playwright channels (msedge, ...).
  if (CHANNEL !== 'chromium') opts.channel = CHANNEL;
  const ctx = await chromium.launchPersistentContext('', opts);
  const page = await ctx.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push('PGERR:' + e.message));
  const consoleBuf = [];
  page.on('console', (m) => {
    const t = m.type() + ':' + m.text();
    if (t.includes('ambient') || m.type() === 'error') consoleBuf.push(t.slice(0, 200));
  });

  let extId = '';
  for (let i = 0; i < 20 && !extId; i++) {
    for (const w of ctx.serviceWorkers()) {
      const m = w.url().match(/chrome-extension:\/\/([a-p]{32})\//);
      if (m) extId = m[1];
    }
    if (!extId) await page.waitForTimeout(500);
  }
  console.log('EXT_ID=' + extId);

  const results = [];
  for (const fx of FIXTURES) {
    const url = `${BASE_URL}/${fx.name}.html`;
    const obs = { name: fx.name, stage1: null, stage2: null, error: null, console: [] };
    try {
      await page.goto(url, { waitUntil: 'load', timeout: 15000 });
      await page.waitForTimeout(600);
      const drv = await drivePopup(ctx, page);
      if (drv && (drv.err || drv.exception)) {
        obs.error = 'drive: ' + JSON.stringify(drv);
      }
      await page.evaluate(driveFn);
      obs.stage1 = await page.evaluate(snapFn);

      if (fx.stage === 'wait-mutation') {
        await page.waitForTimeout(fx.stageWaitMs || 5000);
        obs.stage2 = await page.evaluate(snapFn);
      } else if (fx.stage === 'spa-page2') {
        await page.evaluate(() => {
          for (const b of document.querySelectorAll('button')) {
            if (b.textContent.includes('Page 2')) b.click();
          }
        });
        await page.waitForTimeout(4000);
        obs.stage2 = await page.evaluate(snapFn);
      } else if (fx.stage === 'call-update') {
        await page.evaluate(() => window.update && window.update());
        await page.waitForTimeout(4000);
        obs.stage2 = await page.evaluate(snapFn);
      } else if (fx.stage === 'wait-settled') {
        await page.waitForTimeout(6000);
        obs.stage2 = await page.evaluate(snapFn);
      } else if (fx.stage === 'iframe') {
        await page.waitForTimeout(1000);
        obs.stage2 = await page.evaluate(iframeFn);
      } else if (fx.stage === 'shadow') {
        obs.stage2 = await page.evaluate(shadowFn);
      }
    } catch (e) {
      obs.error = String(e && e.message ? e.message : e).slice(0, 300);
    }
    obs.console = consoleBuf.splice(0, consoleBuf.length);
    results.push(obs);
    console.error('DONE ' + fx.name);
  }
  await ctx.close();
  console.log('RESULTS=' + JSON.stringify({ channel: CHANNEL, extId, results, errors: errors.slice(0, 10) }));
})().catch((e) => { console.error('MATRIX_ERR=' + e); process.exit(1); });
