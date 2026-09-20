const { chromium } = require('playwright');
(async () => {
  const ctx = await chromium.launchPersistentContext('', {
    channel: 'chrome', headless: false,
    args: ['--disable-extensions-except=' + process.env.EXT_DIR,
           '--load-extension=' + process.env.EXT_DIR],
  });
  const page = await ctx.newPage();
  let id = '';
  for (let i = 0; i < 20 && !id; i++) {
    for (const w of ctx.serviceWorkers()) {
      const m = w.url().match(/chrome-extension:\/\/([a-p]{32})\//);
      if (m) id = m[1];
    }
    if (!id) await page.waitForTimeout(500);
  }
  console.log('EXT_ID=' + id);
  await ctx.close();
})().catch(e => { console.error('LAUNCH_ERR=' + (e && e.message ? e.message : e)); process.exit(1); });
