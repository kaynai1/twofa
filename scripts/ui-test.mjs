// 端到端界面验证：通过 WebView2 CDP 驱动真实窗口。
// 用法：先以 APPDATA=临时目录、WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9223 启动 twofa.exe
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { setTimeout as sleep } from 'node:timers/promises';

const PORT = 9223;
const APPDATA = process.env.APP_PATH || process.env.APPDATA;
const PASSWORD = 'test-pass-1234';
const SECRET = 'JBSWY3DPEHPK3PXP';
let failures = 0;

function check(name, cond, extra = '') {
  if (cond) {
    console.log(`PASS ${name}${extra ? ' — ' + extra : ''}`);
  } else {
    failures++;
    console.log(`FAIL ${name}${extra ? ' — ' + extra : ''}`);
  }
}

function base32Decode(input) {
  const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';
  const clean = input.replace(/=+$/g, '').replace(/\s/g, '').toUpperCase();
  let bits = '';
  for (const ch of clean) bits += alphabet.indexOf(ch).toString(2).padStart(5, '0');
  const bytes = [];
  for (let i = 0; i + 8 <= bits.length; i += 8) bytes.push(parseInt(bits.slice(i, i + 8), 2));
  return Buffer.from(bytes);
}

function totp(secret, digits = 6, period = 30, counterOffset = 0) {
  const counter = Math.floor(Date.now() / 1000 / period) + counterOffset;
  const buf = Buffer.alloc(8);
  buf.writeBigUInt64BE(BigInt(counter));
  const h = crypto.createHmac('sha1', base32Decode(secret)).update(buf).digest();
  const off = h[h.length - 1] & 0xf;
  const bin = ((h[off] & 0x7f) << 24) | (h[off + 1] << 16) | (h[off + 2] << 8) | h[off + 3];
  return String(bin % 10 ** digits).padStart(digits, '0');
}

function probeWindowLabel(target) {
  return new Promise((resolve) => {
    let done = false;
    let p;
    const finish = (v) => {
      if (done) return;
      done = true;
      try { p.close(); } catch { /* ignore */ }
      resolve(v);
    };
    setTimeout(() => finish(''), 1200);
    try {
      p = new WebSocket(target.webSocketDebuggerUrl);
    } catch { finish(''); return; }
    p.onopen = () => {
      p.send(JSON.stringify({
        id: 1,
        method: 'Runtime.evaluate',
        params: { expression: "(() => { try { return window.__TAURI__.window.getCurrentWindow().label; } catch (e) { return ''; } })()", returnByValue: true },
      }));
    };
    p.onmessage = (ev) => {
      try {
        const m = JSON.parse(ev.data);
        if (m.id === 1) finish(m.result?.result?.value || '');
      } catch { finish(''); }
    };
    p.onerror = () => finish('');
  });
}

async function findTarget() {
  for (let i = 0; i < 80; i++) {
    try {
      const res = await fetch(`http://127.0.0.1:${PORT}/json`);
      const targets = await res.json();
      const pages = targets.filter((t) => t.type === 'page');
      for (const page of pages) {
        const label = await probeWindowLabel(page);
        if (label === 'main') return page;
      }
    } catch { /* not ready */ }
    await sleep(500);
  }
  throw new Error('未找到 WebView2 主窗口调试目标（应用可能没启动或调试端口未生效）');
}

const page = await findTarget();
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  ws.onopen = resolve;
  ws.onerror = () => reject(new Error('CDP 连接失败'));
});

let msgId = 0;
const pending = new Map();
ws.onmessage = (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && pending.has(msg.id)) {
    const { resolve, reject } = pending.get(msg.id);
    pending.delete(msg.id);
    if (msg.error) reject(new Error(msg.error.message));
    else resolve(msg.result);
  }
};
function send(method, params = {}) {
  return new Promise((resolve, reject) => {
    const id = ++msgId;
    pending.set(id, { resolve, reject });
    ws.send(JSON.stringify({ id, method, params }));
  });
}
async function evalJS(expression) {
  const r = await send('Runtime.evaluate', {
    expression,
    awaitPromise: true,
    returnByValue: true,
  });
  if (r.exceptionDetails) {
    throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text || '页面脚本异常');
  }
  return r.result ? r.result.value : undefined;
}
async function waitFor(expr, label, timeout = 20000) {
  const start = Date.now();
  while (Date.now() - start < timeout) {
    try {
      if (await evalJS(`!!(${expr})`)) return;
    } catch { /* ignore */ }
    await sleep(200);
  }
  throw new Error(`等待超时：${label || expr}`);
}

await send('Runtime.enable');

// 1. 首次启动应显示创建保险库
await waitFor(`document.querySelector('#screen-setup') && !document.querySelector('#screen-setup').classList.contains('hidden')`, '创建保险库界面');
const bodyText = await evalJS('document.body.innerText');
check('显示创建保险库界面', bodyText.includes('创建保险库'));

// 2. 创建保险库
await evalJS(`(() => {
  const set = (sel, val) => { const el = document.querySelector(sel); el.value = val; el.dispatchEvent(new Event('input', { bubbles: true })); };
  set('#setup-pw', '${PASSWORD}');
  set('#setup-pw2', '${PASSWORD}');
  document.querySelector('#setup-submit').click();
  return true;
})()`);
await waitFor(`document.querySelector('#screen-main') && !document.querySelector('#screen-main').classList.contains('hidden')`, '进入主界面');
check('创建保险库后进入主界面', true);
check('显示桌面侧栏与自绘窗口按钮', await evalJS(`!!document.querySelector('.sidebar .nav-item') && document.querySelectorAll('#screen-main .win-btn').length === 3`));
check('标题栏可拖拽', await evalJS(`!!document.querySelector('#screen-main .topbar[data-tauri-drag-region]')`));

// 3. 通过界面手动添加账户
await evalJS(`document.querySelector('#btn-add').click(); true`);
await waitFor(`document.querySelector('#acct-save')`, '添加账户弹窗');
await evalJS(`document.querySelector('[data-tab="form"]').click(); true`);
await evalJS(`(() => {
  const set = (sel, val) => { const el = document.querySelector(sel); el.value = val; el.dispatchEvent(new Event('input', { bubbles: true })); };
  set('#f-issuer', 'GitHub');
  set('#f-name', 'tester@example.com');
  set('#f-secret', '${SECRET}');
  document.querySelector('#acct-save').click();
  return true;
})()`);
await waitFor(`document.querySelectorAll('#list .card').length === 1`, '账户卡片出现');
const cardText = await evalJS(`document.querySelector('#list .card').innerText`);
check('账户卡片显示发行方与账户名', cardText.includes('GitHub') && cardText.includes('tester@example.com'));

// 4. 动态码必须和独立实现一致（允许跨周期边界）
const shownCode = await evalJS(`document.querySelector('#list .card .code').textContent.replace(/\\s/g, '')`);
const expected = [totp(SECRET, 6, 30, 0), totp(SECRET, 6, 30, -1)];
check('动态码与独立 TOTP 实现一致', expected.includes(shownCode), `界面=${shownCode} 期望=${expected.join('/')}`);

// 5. 校验加密备份文件已实时写出，且不含明文密钥
const backupDir = path.join(APPDATA, 'com.twofa.app', 'backups');
const files = fs.existsSync(backupDir) ? fs.readdirSync(backupDir) : [];
check('已生成 latest 备份文件', files.includes('twofa-latest.2fa'), files.join(', '));
const latest = path.join(backupDir, 'twofa-latest.2fa');
const blob = fs.readFileSync(latest);
check('备份文件带正确魔数', blob.subarray(0, 8).toString() === 'TWOFA01\n');
check('备份中没有明文密钥', !blob.includes(Buffer.from(SECRET)) && !blob.includes(Buffer.from('tester@example.com')));
const vaultFile = path.join(APPDATA, 'com.twofa.app', 'vault.2fa');
check('本地保险库文件已加密存在', fs.existsSync(vaultFile) && fs.readFileSync(vaultFile).subarray(0, 8).toString() === 'TWOFA01\n');

// 6. 锁定时错误密码应报错，正确密码可解锁
await evalJS(`document.querySelector('#btn-lock').click(); true`);
await waitFor(`!document.querySelector('#screen-lock').classList.contains('hidden')`, '锁定界面');
await evalJS(`(() => { const el = document.querySelector('#unlock-pw'); el.value = 'wrong-password'; el.dispatchEvent(new Event('input', { bubbles: true })); document.querySelector('#unlock-submit').click(); return true; })()`);
await waitFor(`!document.querySelector('#unlock-error').classList.contains('hidden')`, '错误密码提示');
const unlockErr = await evalJS(`document.querySelector('#unlock-error').textContent`);
check('错误密码被拒绝并给出提示', /密码错误|不正确/.test(unlockErr), unlockErr);

await evalJS(`(() => { const el = document.querySelector('#unlock-pw'); el.value = '${PASSWORD}'; el.dispatchEvent(new Event('input', { bubbles: true })); document.querySelector('#unlock-submit').click(); return true; })()`);
await waitFor(`!document.querySelector('#screen-main').classList.contains('hidden') && document.querySelectorAll('#list .card').length === 1`, '重新解锁');
check('正确密码解锁后账户仍在', true);

// 7. 侧栏设置页面：备份 / 安全
await evalJS(`document.querySelector('.nav-item[data-page="backup"]').click(); true`);
await waitFor(`!document.querySelector('#page-backup').classList.contains('hidden')`, '备份页面');
const settingsText = await evalJS(`document.querySelector('#page-backup').innerText`);
check('备份页显示实时备份与备份目录', settingsText.includes('实时备份') && settingsText.includes(backupDir));
await evalJS(`document.querySelector('.nav-item[data-page="security"]').click(); true`);
await waitFor(`!document.querySelector('#page-security').classList.contains('hidden')`, '安全页面');
const securityText = await evalJS(`document.querySelector('#page-security').innerText`);
check('安全页显示自动锁定选项', securityText.includes('自动锁定'));
check('安全页显示全局快捷键说明', securityText.includes('全局快捷键') && securityText.includes('Ctrl'));
await evalJS(`document.querySelector('.nav-item[data-page="codes"]').click(); true`);
await waitFor(`!document.querySelector('#page-codes').classList.contains('hidden')`, '返回验证码页面');

// 8. 从备份文件恢复（直接调用后端命令，覆盖当前保险库）
const restored = await evalJS(`window.__TAURI__.core.invoke('restore_backup', { path: ${JSON.stringify(latest)}, password: '${PASSWORD}' }).then(r => r.restored)`);
check('从备份恢复得到 1 个账户', restored === 1, `restored=${restored}`);
const codesAfterRestore = await evalJS(`window.__TAURI__.core.invoke('get_codes').then(list => list.length)`);
check('恢复后动态码仍可计算', codesAfterRestore === 1);

// 9. 错误密码恢复应失败
const restoreErr = await evalJS(`window.__TAURI__.core.invoke('restore_backup', { path: ${JSON.stringify(latest)}, password: 'nope' }).then(() => 'NO_ERROR').catch(e => String(e))`);
check('用错误密码恢复被拒绝', /密码错误|损坏/.test(restoreErr), restoreErr);

// 10. 批量粘贴导入 + 键盘选择
await evalJS(`document.querySelector('#btn-add').click(); true`);
await waitFor(`document.querySelector('#batch-text')`, '添加账户弹窗');
await evalJS(`document.querySelector('[data-tab="batch"]').click(); true`);
const batchText = 'otpauth://totp/TestA:alice?secret=JBSWY3DPEHPK3PXP\notpauth://totp/TestB:bob?secret=GEZDGNBVGY3TQOJQ';
await evalJS(`(() => {
  const el = document.querySelector('#batch-text');
  el.value = ${JSON.stringify(batchText)};
  el.dispatchEvent(new Event('input', { bubbles: true }));
  document.querySelector('#batch-parse').click();
  return true;
})()`);
await waitFor(`document.querySelector('#pane-preview') && !document.querySelector('#pane-preview').classList.contains('hidden') && document.querySelectorAll('#batch-list .batch-item').length === 2`, '批量导入预览');
check('批量粘贴解析出 2 个账户', true);
await evalJS(`document.querySelector('#batch-import').click(); true`);
await waitFor(`document.querySelectorAll('#list .card').length === 3`, '批量导入完成');
check('批量导入后列表出现 3 个账户', true);

const kbSelected = await evalJS(`(() => {
  const cards = [...document.querySelectorAll('#list .card')];
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
  const second = document.querySelector('#list .card.selected') === cards[1];
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }));
  return second && document.querySelector('#list .card.selected') === cards[0];
})()`);
check('键盘 ↑↓ 可切换选中账户', kbSelected);

await evalJS(`(async () => {
  const list = await window.__TAURI__.core.invoke('get_codes');
  for (const c of list) {
    if (c.issuer === 'TestA' || c.issuer === 'TestB') {
      await window.__TAURI__.core.invoke('delete_account', { id: c.id });
    }
  }
  return true;
})()`);
await waitFor(`document.querySelectorAll('#list .card').length === 1`, '清理批量导入测试账户');

console.log(failures === 0 ? 'ALL_UI_TESTS_PASSED' : `UI_TESTS_FAILED:${failures}`);
ws.close();
process.exit(failures === 0 ? 0 : 1);
