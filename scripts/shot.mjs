// 通过 WebView2 CDP 截取真实应用窗口画面（亮色 + 暗色）。
import fs from 'node:fs';
import path from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

const outDir = path.resolve('screenshots');
fs.mkdirSync(outDir, { recursive: true });

const probeLabel = (t) => new Promise((resolve) => {
  let done = false;
  let p;
  const fin = (v) => { if (done) return; done = true; try { p.close(); } catch { /* ignore */ } resolve(v); };
  setTimeout(() => fin(''), 1200);
  try { p = new WebSocket(t.webSocketDebuggerUrl); } catch { fin(''); return; }
  p.onopen = () => p.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression: "(()=>{try{return window.__TAURI__.window.getCurrentWindow().label}catch(e){return ''}})()", returnByValue: true } }));
  p.onmessage = (ev) => { try { const m = JSON.parse(ev.data); if (m.id === 1) fin(m.result?.result?.value || ''); } catch { fin(''); } };
  p.onerror = () => fin('');
});
let page = null;
for (let i = 0; i < 30 && !page; i++) {
  const targets = await (await fetch('http://127.0.0.1:9223/json')).json();
  for (const t of targets.filter((x) => x.type === 'page')) {
    if ((await probeLabel(t)) === 'main') { page = t; break; }
  }
  if (!page) await sleep(300);
}
if (!page) throw new Error('没有找到主窗口页面目标');

const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0;
const pending = new Map();
ws.onmessage = (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && pending.has(msg.id)) {
    const { res, rej } = pending.get(msg.id);
    pending.delete(msg.id);
    msg.error ? rej(new Error(msg.error.message)) : res(msg.result);
  }
};
const send = (method, params = {}) => new Promise((res, rej) => {
  const i = ++id;
  pending.set(i, { res, rej });
  ws.send(JSON.stringify({ id: i, method, params }));
});
const evalJS = async (expression) => {
  const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
  return r.result?.value;
};
const waitFor = async (expr, label, timeout = 15000) => {
  const start = Date.now();
  while (Date.now() - start < timeout) {
    if (await evalJS(`!!(${expr})`)) return;
    await sleep(200);
  }
  throw new Error('等待超时: ' + label);
};
const shot = async (name) => {
  const r = await send('Page.captureScreenshot', { format: 'png' });
  fs.writeFileSync(path.join(outDir, name), Buffer.from(r.data, 'base64'));
  console.log('saved', name);
};
const closeAll = async () => {
  await evalJS(`document.querySelectorAll('.modal-backdrop').forEach(m => m.remove()); true`);
  await sleep(220);
};
const setTheme = async (theme) => {
  if ((await evalJS('document.documentElement.dataset.theme')) !== theme) {
    await evalJS(`document.querySelector('#btn-theme').click(); true`);
    await sleep(260);
  }
};

await send('Runtime.enable');
await send('Page.enable');

// 重新加载，让前端从后端拉一次最新状态（前面的脚本直接调后端，界面状态是旧的）
await evalJS('location.reload(); true');
await sleep(1200);
await waitFor(
  `document.querySelector('#screen-main') || document.querySelector('#screen-lock') || document.querySelector('#screen-setup')`,
  '页面重新加载'
);

// 解锁（自动锁定测试结束后可能处于锁定态）
const locked = await evalJS(`!document.querySelector('#screen-lock').classList.contains('hidden')`);
if (locked) {
  await evalJS(`(() => { const el = document.querySelector('#unlock-pw'); el.value = 'test-pass-1234'; el.dispatchEvent(new Event('input', { bubbles: true })); document.querySelector('#unlock-submit').click(); return true; })()`);
  await waitFor(`!document.querySelector('#screen-main').classList.contains('hidden')`, '解锁');
}

// 补两条演示账户，让画面更接近真实使用
await evalJS(`window.__TAURI__.core.invoke('save_account', { input: { issuer: 'Steam', name: 'kaynai', secret: 'JBSWY3DPEHPK3PXP', algorithm: 'SHA1', digits: 6, period: 30, note: '' } })`);
await evalJS(`window.__TAURI__.core.invoke('save_account', { input: { issuer: '腾讯游戏', name: '安全中心', secret: 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ', algorithm: 'SHA1', digits: 8, period: 30, note: '' } })`);
await sleep(1600);

const openPage = async (page) => {
  await evalJS(`document.querySelector('.nav-item[data-page="${page}"]').click(); true`);
  await waitFor(`!document.querySelector('#page-${page}').classList.contains('hidden')`, page + ' 页面');
  await sleep(280);
};

// 亮色
await setTheme('light');
await closeAll();
await openPage('codes');
await shot('main.png');
await openPage('backup');
await shot('settings.png');
await openPage('security');
await shot('security.png');
await openPage('codes');
await evalJS(`document.querySelector('#btn-add').click(); true`);
await waitFor(`document.querySelector('.modal')`, '添加弹窗');
await sleep(350);
await shot('add-account.png');
await closeAll();

// 暗色
await setTheme('dark');
await openPage('codes');
await shot('main-dark.png');
await openPage('backup');
await shot('settings-dark.png');
await openPage('security');
await shot('security-dark.png');
await closeAll();

// 锁屏
await evalJS(`document.querySelector('#btn-lock').click(); true`);
await waitFor(`!document.querySelector('#screen-lock').classList.contains('hidden')`, '锁屏');
await sleep(350);
await shot('lock-dark.png');

ws.close();
process.exit(0);
