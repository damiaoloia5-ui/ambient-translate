// P7C diagnostic: is the content script injected, and does the
// background's native host connect? Captures page-side state.
'use strict';
const { spawn } = require('child_process');
const net = require('net');
const path = require('path');
const fs = require('fs');

const ROOT = path.resolve(__dirname, '..', '..');
const EXT_DIR = path.join(ROOT, 'extensions', 'browser-extension', 'dist-firefox');
const FIREFOX = process.env.FIREFOX_EXE ||
  path.join(process.env.LOCALAPPDATA || '', 'ms-playwright', 'firefox-1543', 'firefox', 'firefox.exe');
const PROFILE = path.join(ROOT, 'runtime-data', 'firefox-profile-diag');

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
    function readMsg() { return new Promise((res) => waiters.push(res)); }
    resolve({
      hello: readMsg().then((b) => JSON.parse(b)),
      rpc(type, payload) {
        nextId += 1;
        const id = nextId;
        return new Promise(async (res, rej) => {
          const replyP = readMsg();
          const body = JSON.stringify([0, id, type, payload]);
          sock.write(String(body.length) + ':' + body);
          const reply = JSON.parse(await replyP);
          if (reply[0] === 0) res(reply[2]);
          else if (reply[0] === 1 && reply[2] === null && reply[3]) res(reply[3].value);
          else rej(new Error(type + ': ' + JSON.stringify(reply).slice(0, 200)));
        });
      },
      close() { sock.end(); },
    });
  });
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

(async () => {
  fs.rmSync(PROFILE, { recursive: true, force: true });
  fs.mkdirSync(PROFILE, { recursive: true });
  const proc = spawn(FIREFOX, ['-profile', PROFILE, '-marionette', '-no-remote', 'about:blank'],
    { stdio: 'ignore' });
  try {
    await sleep(8000);
    const m = await connect(2828);
    await m.hello;
    await m.rpc('WebDriver:NewSession', { capabilities: {} });
    const addon = await m.rpc('Addon:Install', { path: EXT_DIR, temporary: true });
    console.log('addon:', addon);
    await sleep(3000);
    await m.rpc('WebDriver:Navigate', { url: 'http://127.0.0.1:8124/02_code_protection.html' });
    await sleep(4000);
    const state = await m.rpc('WebDriver:ExecuteScript', {
      script: 'return JSON.stringify({injected: !!window.__ambientReader, ' +
        'extApi: typeof browser !== "undefined", ua: navigator.userAgent.slice(0, 60)});',
      args: [],
    });
    console.log('page state:', state);
    // Try the message path directly: does the background respond?
    const reply = await m.rpc('WebDriver:ExecuteAsyncScript', {
      script: 'const done=arguments[arguments.length-1];' +
        'try { browser.runtime.sendMessage({type:"translate-segments",epoch:1,segments:[{id:"t1",rawText:"The museum opens after sunrise."}]},' +
        'function(r){ done(JSON.stringify({reply: r && r.type, err: browser.runtime.lastError && browser.runtime.lastError.message})); }); }' +
        'catch(e) { done("EXC:" + e.message); }',
      args: [],
    });
    console.log('bg reply:', reply);
    m.close();
  } finally {
    proc.kill();
  }
})().catch((e) => { console.error('ERR=' + e.message); process.exit(1); });
