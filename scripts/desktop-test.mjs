// 桌面特性验证：关闭到托盘、单实例重新唤起、全局快捷键、剪贴板自动清空。
// 需要应用已在调试端口 9223 运行且已初始化（先跑 ui-test.mjs）。
import { execFileSync } from 'node:child_process';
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
if (!page) throw new Error('没有找到 WebView2 主窗口页面目标');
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
    try { if (await evalJS(`!!(${expr})`)) return; } catch { /* ignore */ }
    await sleep(200);
  }
  throw new Error('等待超时: ' + label);
};
const ps = (command) => execFileSync('powershell', ['-NoProfile', '-Command', command], { encoding: 'utf8' }).trim();

// WebView2 窗口隐藏后 document.visibilityState 仍然报 visible，这里直接查 Win32 窗口可见性。
// 注意 Get-Process 的 MainWindowHandle 可能指向 com.twofa.app-sic 单实例辅助窗口，需按窗口类名筛选。
const winCheck = (className) => {
  const csharp = `
using System; using System.Text; using System.Runtime.InteropServices;
public class TwofaWin {
  public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT r);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr hWnd, StringBuilder sb, int max);
  public struct RECT { public int Left, Top, Right, Bottom; }
  public static string Visible(uint target, string cls) {
    string found = "missing";
    long bestArea = -1;
    bool bestVis = false;
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (pid == target) {
        var c = new StringBuilder(256); GetClassName(h, c, 256);
        if (c.ToString() == cls) {
          RECT r; GetWindowRect(h, out r);
          long area = (long)(r.Right - r.Left) * (r.Bottom - r.Top);
          if (area > bestArea) { bestArea = area; bestVis = IsWindowVisible(h); found = bestVis ? "True" : "False"; }
        }
      }
      return true;
    }, IntPtr.Zero);
    return found;
  }
}`.replace(/'/g, "''");
  return ps(`Add-Type -TypeDefinition '${csharp}'; $p = Get-Process twofa -ErrorAction SilentlyContinue | Select-Object -First 1; if ($p) { [TwofaWin]::Visible([uint32]$p.Id, '${className}') } else { 'no-process' }`);
};
const mainWindowVisible = () => winCheck('Tauri Window') === 'True';
const clipboard = () => ps(`$c = Get-Clipboard -Raw; if ($null -eq $c) { '' } else { $c.TrimEnd() }`);
const unlock = async () => {
  await evalJS(`(() => {
    if (document.querySelector('#screen-lock').classList.contains('hidden')) return true;
    const el = document.querySelector('#unlock-pw');
    el.value = 'test-pass-1234';
    el.dispatchEvent(new Event('input', { bubbles: true }));
    document.querySelector('#unlock-submit').click();
    return true;
  })()`);
  await waitFor(`document.querySelector('#screen-lock').classList.contains('hidden')`, '解锁');
  await sleep(300);
};

let fails = 0;
const check = (name, cond, extra = '') => {
  console.log(`${cond ? 'PASS' : 'FAIL'} ${name}${extra ? ' — ' + extra : ''}`);
  if (!cond) fails++;
};

await unlock();

// 1. 关闭按钮 → 隐藏到托盘，进程仍存活
const alive = () => ps(`(Get-Process twofa -ErrorAction SilentlyContinue | Measure-Object).Count`) !== '0';
await evalJS(`window.__TAURI__.window.getCurrentWindow().close(); true`);
await sleep(800);
check('点击关闭后进程仍在运行（缩到托盘）', alive());
check('关闭后主窗口已隐藏', !mainWindowVisible(), `visible=${mainWindowVisible()}`);

// 2. 再次运行 exe（单实例）应重新显示窗口
execFileSync('powershell', ['-NoProfile', '-Command', `Start-Process 'D:\\twofa\\src-tauri\\target\\release\\twofa.exe'`]);
await sleep(1500);
check('再次启动时唤起已有窗口', mainWindowVisible(), `visible=${mainWindowVisible()}`);

// 3. 全局快捷键 Ctrl+Alt+T 唤起
await evalJS(`window.__TAURI__.window.getCurrentWindow().close(); true`);
await sleep(800);
check('隐藏后再次处于隐藏状态', !mainWindowVisible());
ps(`$ws = New-Object -ComObject WScript.Shell; $ws.SendKeys('^%t')`);
await sleep(1000);
check('全局快捷键 Ctrl+Alt+T 唤起窗口', mainWindowVisible(), `visible=${mainWindowVisible()}`);

// 4. 全局快捷键 Ctrl+Alt+L 锁定保险库
ps(`$ws = New-Object -ComObject WScript.Shell; $ws.SendKeys('^%l')`);
await sleep(900);
const locked = await evalJS(`!document.querySelector('#screen-lock').classList.contains('hidden')`);
check('全局快捷键 Ctrl+Alt+L 锁定保险库', locked);
await unlock();

// 5. 复制的验证码 30 秒后自动清空（按真实时间计时）
await evalJS(`window.__TAURI__.core.invoke('copy_text', { text: '654321' }).then(() => true)`);
const copyAt = Date.now();
await sleep(400);
const before = clipboard();
check('复制后剪贴板包含验证码', before === '654321', JSON.stringify(before));
console.log('等待剪贴板自动清空（约 30 秒）…');
let clearedMs = null;
while (Date.now() - copyAt < 40000) {
  if (clipboard() === '') { clearedMs = Date.now() - copyAt; break; }
  await sleep(500);
}
check('复制的验证码约 30 秒后自动清空', clearedMs !== null && clearedMs >= 28000 && clearedMs <= 38000,
  clearedMs === null ? '40 秒内未清空' : `实际 ${(clearedMs / 1000).toFixed(1)} 秒`);

// 6. 剪贴板被用户改成其他内容后，不应被自动清空覆盖
await evalJS(`window.__TAURI__.core.invoke('copy_text', { text: '222222' }).then(() => true)`);
await sleep(500);
check('复制后剪贴板为新的验证码', clipboard() === '222222', JSON.stringify(clipboard()));
ps(`Set-Clipboard -Value 'keep-me'`);
await sleep(400);
const replaced = clipboard();
check('手动替换剪贴板成功', replaced === 'keep-me', JSON.stringify(replaced));
await sleep(31000);
const kept = clipboard();
check('用户替换剪贴板内容后不会被清空', kept === 'keep-me', JSON.stringify(kept));

console.log(fails === 0 ? 'ALL_DESKTOP_TESTS_PASSED' : `DESKTOP_TESTS_FAILED:${fails}`);
ws.close();
process.exit(fails === 0 ? 0 : 1);
