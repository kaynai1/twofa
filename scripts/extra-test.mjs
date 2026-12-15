// 补充验证：额外备份目录 + 自动锁定（通过 CDP 调用后端命令）。
import fs from 'node:fs';
import path from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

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
const invoke = (cmd, args = {}) =>
  evalJS(`window.__TAURI__.core.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`);
const waitFor = async (expr, label, timeout = 15000) => {
  const start = Date.now();
  while (Date.now() - start < timeout) {
    if (await evalJS(`!!(${expr})`)) return;
    await sleep(200);
  }
  throw new Error('等待超时: ' + label);
};

let fails = 0;
const check = (name, cond, extra = '') => {
  console.log(`${cond ? 'PASS' : 'FAIL'} ${name}${extra ? ' — ' + extra : ''}`);
  if (!cond) fails++;
};

// 1. 额外备份目录
const extraDir = 'D:\\twofa\\.test-extra';
fs.rmSync(extraDir, { recursive: true, force: true });
const st = await invoke('add_backup_dir', { path: extraDir });
check('额外备份目录加入配置', (st.extraBackupDirs || []).includes(extraDir));
const extraFiles = fs.existsSync(extraDir) ? fs.readdirSync(extraDir) : [];
check('额外目录立即写入 latest 备份', extraFiles.includes('twofa-latest.2fa'), extraFiles.join(', '));
const report = await invoke('backup_now');
check('立即备份返回文件列表', Array.isArray(report.files) && report.files.length >= 2, `${report.files.length} 个文件`);
check('立即备份无警告', (report.warnings || []).length === 0, (report.warnings || []).join('; '));

// 2. 自动锁定（把时限设为 2 秒，等待触发）
await invoke('update_settings', { autoLockSecs: 2, keepSnapshots: 30 });
check('自动锁定设置已保存', (await invoke('get_status')).autoLockSecs === 2);
await sleep(3500);
const statusAfter = await invoke('get_status');
check('超时后保险库自动锁定', statusAfter.locked === true);
await waitFor(`!document.querySelector('#screen-lock').classList.contains('hidden')`, '自动锁定后切到解锁界面');
check('界面收到锁定事件并显示解锁页', true);
const lockedErr = await evalJS(`window.__TAURI__.core.invoke('get_codes').then(() => 'NO_ERROR').catch(e => String(e))`);
check('锁定时动态码接口被拒绝', lockedErr.includes('锁定'), lockedErr);

// 3. 恢复 5 分钟自动锁定，解锁并把额外目录移除
await evalJS(`(() => { const el = document.querySelector('#unlock-pw'); el.value = 'test-pass-1234'; el.dispatchEvent(new Event('input', { bubbles: true })); document.querySelector('#unlock-submit').click(); return true; })()`);
await waitFor(`!document.querySelector('#screen-main').classList.contains('hidden')`, '重新解锁');
await invoke('update_settings', { autoLockSecs: 300, keepSnapshots: 30 });
const st2 = await invoke('remove_backup_dir', { path: extraDir });
check('额外备份目录已移除', !(st2.extraBackupDirs || []).includes(extraDir));
fs.rmSync(extraDir, { recursive: true, force: true });

console.log(fails === 0 ? 'ALL_EXTRA_TESTS_PASSED' : `EXTRA_TESTS_FAILED:${fails}`);
ws.close();
process.exit(fails === 0 ? 0 : 1);
