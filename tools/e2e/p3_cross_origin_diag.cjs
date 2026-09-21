// P3 cross-origin iframe + navigation-duplicate verification.
// Page served on 127.0.0.1:8124 contains:
//   - same-origin iframe on localhost:8124 (DIFFERENT origin from the
//     parent page 127.0.0.1! but both local)
//   - cross-origin iframe to example.com (no permission)
// Expectations:
//   - parent text translated
//   - cross-origin-no-permission: graceful unsupported (page does NOT
//     break; no crash; iframe left untouched) - NOT a failure
//   - route change (SPA nav): no stale translation from old route
const { chromium } = require('playwright');

(async () => {
  const ctx = await chromium.launchPersistentContext('', { channel: 'msedge', headless: false,
    args: ['--disable-extensions-except=' + process.env.EXT_DIR, '--load-extension=' + process.env.EXT_DIR] });
  const page = await ctx.newPage();
  const errors = [];
  page.on('pageerror', e => errors.push('PGERR:' + e.message.slice(0, 150)));

  await page.goto('http://127.0.0.1:8124/27_cross_origin_iframes.html', { waitUntil: 'load' });
  await page.waitForTimeout(3000); // frames settle
  let worker = null;
  for (const w of ctx.serviceWorkers()) if (w.url().startsWith('chrome-extension://')) worker = w;

  const drv = await worker.evaluate(async () => {
    const tabs = await new Promise(r => chrome.tabs.query({ active: true, currentWindow: true }, r));
    return await new Promise(resolve => {
      chrome.tabs.sendMessage(tabs[0].id, { type: 'translate-page', mode: 'TRANSLATED' },
        r => resolve({ ok: !!r, err: chrome.runtime.lastError?.message ?? null }));
    });
  });
  await page.waitForTimeout(8000);

  const probe = await page.evaluate(() => {
    const cnt = s => { let n = 0; for (const c of s) { if (c >= '\u4e00' && c <= '\u9fff') n++; } return n; };
    const frames = document.querySelectorAll('iframe');
    const cross = document.getElementById('crossDenied');
    let crossAccess = 'accessible';
    try {
      if (!cross.contentDocument) crossAccess = 'NULL (denied)';
    } catch (e) { crossAccess = 'THROWN (denied)'; }
    return {
      parentCjk: cnt(document.body.innerText),
      frameCount: frames.length,
      crossAccess,
      // page not broken: status line still queryable
      statusPresent: !!document.getElementById('status'),
    };
  });

  // Navigation duplicate: SPA-ish route change via history then DOM swap.
  const navResult = await page.evaluate(() => {
    window.dispatchEvent(new PopStateEvent('popstate'));
    const h2 = document.querySelectorAll('h2');
    if (h2.length >= 1) h2[0].remove();
    const p = document.createElement('p');
    p.id = 'postnav';
    p.textContent = 'Fresh content after navigation event.';
    document.body.appendChild(p);
    return true;
  });
  await page.waitForTimeout(6000);
  const postNav = await page.evaluate(() => {
    const el = document.getElementById('postnav');
    const cnt = s => { let n = 0; for (const c of s) { if (c >= '\u4e00' && c <= '\u9fff') n++; } return n; };
    return { postNavCjk: el ? cnt(el.textContent) : -1 };
  });

  console.log('RESULT=' + JSON.stringify({ drv, probe, navResult, postNav, errors: errors.slice(0, 3) }));
  await ctx.close();
})().catch(e => { console.error('ERR=' + e.message); process.exit(1); });
