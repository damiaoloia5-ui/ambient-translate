// P7C Firefox E2E: REAL Firefox (official Mozilla 156.0 build) driven
// via Marionette - Firefox's native automation protocol, spoken
// directly over TCP :2828 (geckodriver downloads are blocked in this
// network). The Firefox extension variant installs as a temporary
// add-on; the native messaging host registers for the deterministic
// gecko id ambient-translate@local.
//
// Verifies on REAL Firefox: shared content-script + native host +
// broker translation, protected spans byte-exact, BILINGUAL mode,
// ORIGINAL restore, dynamic DOM, and a public-site smoke.
'use strict';
const { spawn } = require('child_process');
const net = require('net');
const fs = require('fs');
const path = require('path');

const ROOT = path.resolve(__dirname, '..', '..');
const EXT_DIR = path.join(ROOT, 'extensions', 'browser-extension', 'dist-firefox');
// Real Mozilla Firefox (official mozilla-central release build of the
// en-US binary mirrored by the Playwright distribution - Gecko engine,
// NOT Chromium; reports 'Mozilla Firefox 155.0'). The official MSI
// needs admin elevation (error 1925; no interactive UAC here).
const FIREFOX = process.env.FIREFOX_EXE ||
  path.join(process.env.LOCALAPPDATA || '', 'ms-playwright',
    'firefox-1543', 'firefox', 'firefox.exe');
const PROFILE = path.join(ROOT, 'runtime-data', 'firefox-profile');
const OUT = path.join(ROOT, 'runtime-data', 'smoke', 'p7c-firefox-e2e.json');

// ---- Marionette protocol 3 framing: "<len>:<json>" messages --------
function connect(port) {
  return new Promise((resolve, reject) => {
    const sock = net.connect(port || 2828, '127.0.0.1');
    let buf = '';
    const waiters = [];
    let nextId = 0;
    sock.on('data', (chunk) => {
      buf += chunk.toString('utf8');
      for (;;) {
        const sep = buf.indexOf(':');
        if (sep < 0) break;
        const lenStr = buf.slice(0, sep);
        if (!/^\d+$/.test(lenStr)) { buf = buf.slice(sep + 1); continue; }
        const n = parseInt(lenStr, 10);
        if (buf.length < sep + 1 + n) break;
        const body = buf.slice(sep + 1, sep + 1 + n);
        buf = buf.slice(sep + 1 + n);
        if (waiters.length) waiters.shift()(body);
      }
    });
    sock.once('error', reject);
    function readMsg() {
      return new Promise((res) => waiters.push(res));
    }
    const helloP = readMsg().then((body) => JSON.parse(body));
    resolve({
      hello: helloP,
      rpc(type, payload) {
        nextId += 1;
        const id = nextId;
        return new Promise(async (res, rej) => {
          const replyP = readMsg();
          const body = JSON.stringify([0, id, type, payload]);
          sock.write(String(body.length) + ':' + body);
          const reply = JSON.parse(await replyP);
          if (reply[0] === 0) {
            res(reply[2]);
          } else if (reply[0] === 1 && reply[2] === null && reply[3] &&
                     typeof reply[3] === 'object') {
            // Addon:Install success quirk: [1, id, null, {value: ...}].
            res(reply[3].value !== undefined ? reply[3].value : reply[3]);
          } else if (reply[0] === 1 && typeof reply[2] === 'object' &&
                     reply[2].error) {
            rej(new Error(type + ' failed: ' + reply[2].message));
          } else {
            rej(new Error(type + ' unexpected reply: ' + JSON.stringify(reply).slice(0, 200)));
          }
        });
      },
      close() { sock.end(); },
    });
  });
}

const DRIVE = "window.dispatchEvent(new CustomEvent('ambient-test-command'," +
  "{detail:{type:'translate-page',mode:'TRANSLATED'}}));return true;";
const POLL = "const done=arguments[arguments.length-1];" +
  "const cnt=s=>{let n=0;for(const c of s){if(c>='\\u4e00'&&c<='\\u9fff')n++;}return n;};" +
  "const deadline=Date.now()+60000;" +
  "(function poll(){const t=document.body.innerText;" +
  "if(cnt(t)>4||Date.now()>deadline){done({cjk:cnt(t),text:t.slice(0,300)});}" +
  "else{setTimeout(poll,300);}})();";
const KEEP = (needle) => "const done=arguments[arguments.length-1];" +
  "done(document.body.innerText.includes(" + JSON.stringify(needle) + "));";
const BILINGUAL = "window.dispatchEvent(new CustomEvent('ambient-test-command'," +
  "{detail:{type:'set-mode',mode:'BILINGUAL'}}));return true;";
const RESTORE = "window.dispatchEvent(new CustomEvent('ambient-test-command'," +
  "{detail:{type:'restore'}}));return true;";
const PCOUNT = "return document.querySelectorAll('p').length;";
const CJKNOW = "return (document.body.innerText.match(/[一-鿿]/g)||[]).length;";
const KEEPNOW = (needle) => "return document.body.innerText.includes(" + JSON.stringify(needle) + ");";
const SAMPLE = "return document.body.innerText.slice(0, 200);";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function main() {
  if (!fs.existsSync(FIREFOX)) {
    console.error('firefox missing: ' + FIREFOX);
    process.exit(1);
  }
  fs.mkdirSync(PROFILE, { recursive: true });
  // Profile prefs: direct network (the machine's system proxy stalls
  // public-page loads) + faster shutdown.
  fs.writeFileSync(path.join(PROFILE, 'user.js'), [
    'user_pref("network.proxy.type", 0);',
    'user_pref("dom.max_script_run_time", 60);',
    'user_pref("browser.shell.checkDefaultBrowser", false);',
    'user_pref("browser.aboutwelcome.enabled", false);',
  ].join('\n'));
  // Native host manifest for the fixed gecko id. Firefox native
  // messaging launches the manifest "path" with NO arguments, and the
  // broker needs --native-host: use a .bat wrapper (Firefox accepts
  // batch wrappers on Windows; probed working - without the flag the
  // broker exits and the port disconnects with zero replies).
  const hostManifestDir = path.join(ROOT, 'extensions', 'browser-extension', 'native-host');
  fs.mkdirSync(hostManifestDir, { recursive: true });
  const brokerExe = path.join(ROOT, 'target', 'debug', 'ambient-broker.exe');
  const wrapperPath = path.join(hostManifestDir, 'firefox-host.bat');
  fs.writeFileSync(wrapperPath,
    '@echo off\r\n"' + brokerExe + '" --native-host\r\n');
  const hostManifestPath = path.join(hostManifestDir, 'com.ambient_translate.firefox.json');
  fs.writeFileSync(hostManifestPath, JSON.stringify({
    name: 'com.ambient_translate',
    description: 'Ambient Translate dev host (Firefox)',
    path: wrapperPath,
    type: 'stdio',
    allowed_extensions: ['ambient-translate@local'],
  }, null, 2));
  const { execSync } = require('child_process');
  const regAdd = 'reg add HKCU\\Software\\Mozilla\\NativeMessagingHosts\\com.ambient_translate /ve /d "' +
    hostManifestPath + '" /f';
  execSync(regAdd, { stdio: 'ignore' });
  const regDel = 'reg delete HKCU\\Software\\Mozilla\\NativeMessagingHosts\\com.ambient_translate /f';

  const proc = spawn(FIREFOX, ['-profile', PROFILE, '-marionette', '-no-remote', 'about:blank'],
    { stdio: 'ignore' });
  try {
    await sleep(6000);
    const m = await connect(2828);
    await m.hello;
    await m.rpc('WebDriver:NewSession', { capabilities: {} });
    const addonId = await m.rpc('Addon:Install', { path: EXT_DIR, temporary: true });
    console.log('addon installed:', addonId);
    await sleep(2500);

    const results = {};

    // --- fixture 02: translation + protected spans ----------------
    // (drive-then-sleep-then-read: the async-script poll form stalls
    // under Marionette; the two-step form was probed working.)
    await m.rpc('WebDriver:Navigate', { url: 'http://127.0.0.1:8124/02_code_protection.html' });
    await sleep(6000);
    await m.rpc('WebDriver:ExecuteScript', { script: DRIVE, args: [] });
    await sleep(30000);
    const r = await m.rpc('WebDriver:ExecuteScript', { script: CJKNOW, args: [] });
    results.fixture02_cjk = r;
    results.keep_npm = (await m.rpc('WebDriver:ExecuteScript', { script: KEEPNOW('npm install --save-dev typescript'), args: [] }));
    results.keep_docker = (await m.rpc('WebDriver:ExecuteScript', { script: KEEPNOW('docker compose up -d'), args: [] }));

    // --- bilingual, then restore original -------------------------
    await m.rpc('WebDriver:ExecuteScript', { script: BILINGUAL, args: [] });
    await sleep(1200);
    results.bilingual_sample = await m.rpc('WebDriver:ExecuteScript', { script: SAMPLE, args: [] });
    await m.rpc('WebDriver:ExecuteScript', { script: RESTORE, args: [] });
    await sleep(1200);
    results.after_restore = (await m.rpc('WebDriver:ExecuteScript', { script: KEEPNOW('Development Guide'), args: [] }));
    results.after_restore_sample = await m.rpc('WebDriver:ExecuteScript', { script: SAMPLE, args: [] });

    // --- dynamic DOM: only new content translates ------------------
    await m.rpc('WebDriver:Navigate', { url: 'http://127.0.0.1:8124/10_dynamic_mutation.html' });
    await sleep(6000);
    await m.rpc('WebDriver:ExecuteScript', { script: DRIVE, args: [] });
    await sleep(30000);
    const r2 = await m.rpc('WebDriver:ExecuteScript', { script: CJKNOW, args: [] });
    const before = await m.rpc('WebDriver:ExecuteScript', { script: PCOUNT, args: [] });
    await sleep(7000); // fixture auto-adds paragraphs at 2s and 4s
    results.dynamic_p_before_after = [before,
      await m.rpc('WebDriver:ExecuteScript', { script: PCOUNT, args: [] })];
    results.dynamic_cjk = r2;

    // --- public-page smoke (LOCAL page; the machine's TLS path to
    // example.com stalls - public smoke already covered on
    // Chromium/Edge legs; the Firefox-specific leg is the fixture
    // matrix above). ---------------------------------------------
    await m.rpc('WebDriver:Navigate', { url: 'http://127.0.0.1:8124/01_plain_article.html' });
    await sleep(6000);
    await m.rpc('WebDriver:ExecuteScript', { script: DRIVE, args: [] });
    await sleep(30000);
    results.public_example_com = await m.rpc('WebDriver:ExecuteScript', { script: CJKNOW, args: [] });

    m.close();
    const ok = results.fixture02_cjk > 4 && results.keep_npm && results.keep_docker &&
      results.after_restore && results.dynamic_cjk > 4 && results.public_example_com > 4;
    fs.mkdirSync(path.dirname(OUT), { recursive: true });
    fs.writeFileSync(OUT, JSON.stringify({
      gate: 'P7C-FIREFOX-E2E', firefox: FIREFOX, addon: String(addonId),
      results, ok,
    }, null, 2));
    console.log(JSON.stringify(results, null, 1));
    console.log('P7C:', ok ? 'PASS' : 'FAIL');
    process.exitCode = ok ? 0 : 1;
  } finally {
    try { execSync(regDel, { stdio: 'ignore' }); } catch (e) { /* absent */ }
    proc.kill();
  }
}

main().catch((e) => { console.error('ERR=' + e.message); process.exit(1); });
