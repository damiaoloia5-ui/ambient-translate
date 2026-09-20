const { chromium } = require('playwright');
(async () => {
  const ctx = await chromium.launchPersistentContext('', {
    channel: 'chrome', headless: false,
    args: ['--disable-extensions-except=' + process.env.EXT_DIR,
           '--load-extension=' + process.env.EXT_DIR],
  });
  const page = await ctx.newPage();
  await page.goto('http://example.com').catch(() => {});
  await page.waitForTimeout(3000);
  console.log('workers=' + ctx.serviceWorkers().map(w => w.url()).join(','));
  console.log('pages=' + ctx.pages().map(p => p.url()).join(','));
  // Try chrome://extensions introspection
  const extPage = await ctx.newPage();
  await extPage.goto('chrome://extensions').catch(e => console.log('extnav err', e.message));
  await extPage.waitForTimeout(1000);
  const info = await extPage.evaluate(() => {
    const mgr = document.querySelector('extensions-manager');
    if (!mgr) return 'no-manager';
    const items = mgr.shadowRoot.querySelectorAll('extensions-item-list extensions-item');
    return Array.from(items).map(i => i.id).join(',');
  }).catch(e => 'eval-err: ' + e.message);
  console.log('installed=' + info);
  await ctx.close();
})().catch(e => { console.error('ERR=' + (e && e.message ? e.message : e)); process.exit(1); });
