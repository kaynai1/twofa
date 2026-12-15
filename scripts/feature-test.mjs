// 新功能界面验证：账户类型 / 分组 / 隐私 / 导出二维码 / 回收站 / 重复密钥 / 备份校验 / 恢复密钥 / 迷你窗。
// 依赖应用已在调试端口 9223 运行并完成初始化（先跑 ui-test.mjs）。
import { setTimeout as sleep } from 'node:timers/promises';

const PORT = 9223;
const PASSWORD = 'test-pass-1234';
const SECRET = 'JBSWY3DPEHPK3PXP';
let failures = 0;
const check = (name, cond, extra = '') => {
  console.log(`${cond ? 'PASS' : 'FAIL'} ${name}${extra ? ' — ' + extra : ''}`);
  if (!cond) failures++;
};

async function connectTo(target) {
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
  let id = 0;
  const pending = new Map();
  const errors = [];
  ws.onmessage = (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.id && pending.has(msg.id)) {
      const { res, rej } = pending.get(msg.id);
      pending.delete(msg.id);
      msg.error ? rej(new Error(msg.error.message)) : res(msg.result);
    } else if (msg.method === 'Runtime.exceptionThrown') {
      const d = msg.params?.exceptionDetails;
      errors.push(d?.exception?.description || d?.text || 'exception');
    } else if (msg.method === 'Runtime.consoleAPICalled' && msg.params?.type === 'error') {
      errors.push(msg.params.args?.map((a) => a.value || a.description || '').join(' '));
    }
  };
  const send = (method, params = {}) => new Promise((res, rej) => {
    const i = ++id;
    pending.set(i, { res, rej });
    ws.send(JSON.stringify({ id: i, method, params }));
  });
  await send('Runtime.enable');
  const evalJS = async (expression) => {
    const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result?.value;
  };
  const invoke = (cmd, args = {}) => evalJS(`window.__TAURI__.core.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`);
  const waitFor = async (expr, label, timeout = 15000) => {
    const start = Date.now();
    while (Date.now() - start < timeout) {
      try { if (await evalJS(`!!(${expr})`)) return true; } catch { /* ignore */ }
      await sleep(150);
    }
    throw new Error('等待超时: ' + label);
  };
  return { ws, send, evalJS, invoke, waitFor, errors };
}

await connectTo; // no-op marker
let mainConn = null;
let mainTarget = null;
for (let attempt = 0; attempt < 40 && !mainConn; attempt++) {
  const targets = await (await fetch(`http://127.0.0.1:${PORT}/json`)).json();
  for (const t of targets.filter((x) => x.type === 'page' && /tauri\.localhost/.test(x.url || ''))) {
    try {
      const c = await connectTo(t);
      const label = await c.evalJS(`(() => { try { return window.__TAURI__.window.getCurrentWindow().label; } catch { return ''; } })()`);
      if (label === 'main') { mainConn = c; mainTarget = t; break; }
      c.ws.close();
    } catch { /* ignore */ }
  }
  if (!mainConn) await sleep(300);
}
if (!mainConn) throw new Error('未找到主窗口页面目标');
const { ws, evalJS, invoke, waitFor, errors } = mainConn;

// 解锁（若已锁定）
await waitFor(`document.readyState === 'complete' && !!document.querySelector('#screen-lock') && (!document.querySelector('#screen-lock').classList.contains('hidden') || !document.querySelector('#screen-main').classList.contains('hidden'))`, '界面就绪', 20000);
const locked = !(await evalJS(`document.querySelector('#screen-lock').classList.contains('hidden')`));
if (locked) {
  await evalJS(`(() => {
    const el = document.querySelector('#unlock-pw');
    el.value = ${JSON.stringify(PASSWORD)};
    el.dispatchEvent(new Event('input', { bubbles: true }));
    document.querySelector('#unlock-submit').click();
    return true;
  })()`);
  await waitFor(`document.querySelector('#screen-lock').classList.contains('hidden') && !document.querySelector('#screen-main').classList.contains('hidden')`, '解锁进入主界面');
}
await evalJS(`document.querySelector('.nav-item[data-page="codes"]').click(); true`);
await waitFor(`!document.querySelector('#page-codes').classList.contains('hidden')`, '验证码页');

// 准备测试账户
const mk = async (issuer, extra = {}) => {
  const input = {
    id: null, issuer, name: 'feat@example.com', secret: SECRET, algorithm: 'SHA1', digits: 6, period: 30,
    note: '', otpType: 'totp', counter: 0, url: '', group: '', tags: [], pinned: false, icon: '', iconColor: '', ...extra,
  };
  await invoke('save_account', { input });
};
await mk('FeatHOTP', { otpType: 'hotp', counter: 7, group: '工作', tags: ['自动'], pinned: true, url: 'https://example.com' });
await mk('微信', { secret: 'GEZDGNBVGY3TQOJQ', group: '工作', tags: ['重要'], url: 'https://wx.example.com' });
await mk('FeatSteam', { otpType: 'steam', digits: 5 });
await mk('FeatDup', { secret: SECRET_OR_SECRET(), group: '测试' });
function SECRET_OR_SECRET() { return SECRET; }

await waitFor(`[...document.querySelectorAll('#list .card .issuer')].some(e => e.textContent === 'FeatHOTP') && [...document.querySelectorAll('#list .card .issuer')].some(e => e.textContent === '微信')`, '新账户出现在列表', 20000);
check('HOTP 徽标与计数器显示', await evalJS(`(() => {
  const card = [...document.querySelectorAll('#list .card')].find(c => c.querySelector('.issuer')?.textContent === 'FeatHOTP');
  return !!card && !!card.querySelector('.type-badge.hotp') && card.querySelector('.hotp-count')?.textContent === '#7' && !!card.querySelector('.next-hotp');
})()`));
check('Steam 徽标显示', await evalJS(`[...document.querySelectorAll('#list .card')].some(c => c.querySelector('.issuer')?.textContent === 'FeatSteam' && c.querySelector('.type-badge.steam'))`));
check('置顶与标签/分组 chip 显示', await evalJS(`(() => {
  const card = [...document.querySelectorAll('#list .card')].find(c => c.querySelector('.issuer')?.textContent === 'FeatHOTP');
  return !!card && card.classList.contains('is-pinned') && card.innerText.includes('工作') && card.innerText.includes('#自动');
})()`));

// 重复密钥横幅
await waitFor(`!document.querySelector('#dups-banner').classList.contains('hidden')`, '重复密钥横幅');
check('重复密钥横幅出现', await evalJS(`document.querySelector('#dups-banner').innerText.includes('共用同一密钥')`));
await evalJS(`document.querySelector('#dups-banner').click(); true`);
await waitFor(`!!document.querySelector('.dup-group')`, '重复密钥弹窗');
check('重复密钥弹窗列出重复账户', await evalJS(`document.querySelector('.modal').innerText.includes('FeatDup')`));
await evalJS(`document.querySelector('.modal [data-close]').click(); true`);

// 分组筛选
check('分组筛选条出现', await evalJS(`!document.querySelector('#group-filter').classList.contains('hidden') && !!document.querySelector('#group-filter [data-group="工作"]')`));
await evalJS(`document.querySelector('#group-filter [data-group="工作"]').click(); true`);
check('分组筛选只显示该组', await evalJS(`(() => {
  const visible = [...document.querySelectorAll('#list .card')].filter(c => !c.classList.contains('hidden'));
  return visible.length === 2 && visible.every(c => c.innerText.includes('工作'));
})()`));
await evalJS(`document.querySelector('#group-filter [data-group="all"]').click(); true`);

// 拼音首字母搜索
await evalJS(`(() => { const el = document.querySelector('#search'); el.value = 'wx'; el.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
await waitFor(`[...document.querySelectorAll('#list .card')].filter(c => !c.classList.contains('hidden')).length === 1`, '拼音搜索微信');
check('拼音首字母搜索命中「微信」', await evalJS(`[...document.querySelectorAll('#list .card')].find(c => !c.classList.contains('hidden'))?.querySelector('.issuer')?.textContent === '微信'`));
await evalJS(`(() => { const el = document.querySelector('#search'); el.value = ''; el.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
await waitFor(`[...document.querySelectorAll('#list .card')].filter(c => !c.classList.contains('hidden')).length >= 5`, '清空搜索');

// HOTP 推进
await evalJS(`(() => {
  const card = [...document.querySelectorAll('#list .card')].find(c => c.querySelector('.issuer')?.textContent === 'FeatHOTP');
  card.querySelector('.next-hotp').click();
  return true;
})()`);
await waitFor(`!!document.querySelector('.modal #ask-input')`, 'HOTP 推进确认弹窗');
await evalJS(`document.querySelector('.modal [data-act="ok"]').click(); true`);
await waitFor(`(() => {
  const card = [...document.querySelectorAll('#list .card')].find(c => c.querySelector('.issuer')?.textContent === 'FeatHOTP');
  return card && card.querySelector('.hotp-count')?.textContent === '#8';
})()`, 'HOTP 计数器推进');
check('HOTP 点击「下一个」推进计数器', true);

// 隐私模式遮罩
await evalJS(`document.querySelector('.nav-item[data-page="security"]').click(); true`);
await waitFor(`!document.querySelector('#page-security').classList.contains('hidden')`, '安全页');
const secText = await evalJS(`document.querySelector('#page-security').innerText`);
check('安全页包含新增分区', ['自动锁定','主密码与解锁','剪贴板与隐私','全局快捷键','开机自启与窗口','多保险库','审计与诊断','本地 API 与局域网','界面与语言'].every((s) => secText.includes(s)));
await evalJS(`(() => { const el = document.querySelector('[data-setting="privacyMode"]'); el.checked = true; el.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
await waitFor(`!document.querySelector('#page-security').classList.contains('hidden') && document.querySelector('[data-setting="privacyMode"]').checked === true`, '隐私模式开启');
await evalJS(`document.querySelector('.nav-item[data-page="codes"]').click(); true`);
await waitFor(`document.querySelectorAll('#list .card .code.masked').length >= 4`, '隐私模式遮罩');
check('隐私模式遮住验证码并出现眼睛按钮', await evalJS(`document.querySelectorAll('#list .card .code.masked').length >= 4 && !!document.querySelector('#list .card .reveal')`));
await evalJS(`document.querySelector('.nav-item[data-page="security"]').click(); true`);
await waitFor(`!document.querySelector('#page-security').classList.contains('hidden')`, '安全页');
await evalJS(`(() => { const el = document.querySelector('[data-setting="privacyMode"]'); el.checked = false; el.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
await waitFor(`!document.querySelector('#page-security').classList.contains('hidden') && document.querySelector('[data-setting="privacyMode"]').checked === false`, '隐私模式关闭');
await evalJS(`document.querySelector('.nav-item[data-page="codes"]').click(); true`);
await waitFor(`document.querySelectorAll('#list .card .code.masked').length === 0`, '取消遮罩');

// 导出弹窗与二维码
await evalJS(`document.querySelector('#btn-export').click(); true`);
await waitFor(`!!document.querySelector('.modal [data-exp="qr-accounts"]')`, '导出弹窗');
await evalJS(`document.querySelector('.modal [data-exp="qr-accounts"]').click(); true`);
await waitFor(`document.querySelectorAll('#export-qr-area .qr-card svg').length >= 4`, '账户二维码生成');
check('导出弹窗生成每账户二维码', await evalJS(`document.querySelectorAll('#export-qr-area .qr-card svg').length >= 4`));
await evalJS(`document.querySelector('.modal [data-exp="qr-migration"]').click(); true`);
await waitFor(`!!document.querySelector('#export-qr-area .qr-single .qr-box svg') || document.querySelector('#export-qr-area').innerText.includes('没有可生成')`, '迁移二维码生成');
check('导出弹窗生成聚合迁移二维码', await evalJS(`!!document.querySelector('#export-qr-area .qr-single .qr-box svg')`));
await evalJS(`document.querySelector('.modal [data-close]').click(); true`);
await waitFor(`!document.querySelector('.modal')`, '关闭导出弹窗');

// 单账户二维码
await evalJS(`(() => { const card = [...document.querySelectorAll('#list .card')].find(c => c.querySelector('.issuer')?.textContent === 'FeatSteam'); card.querySelector('.qr').click(); return true; })()`);
await waitFor(`!!document.querySelector('.modal .qr-box svg')`, '单账户二维码');
check('单账户二维码弹窗', true);
await evalJS(`document.querySelector('.modal [data-close]').click(); true`);
await waitFor(`!document.querySelector('.modal')`, '关闭二维码弹窗');

// 回收站：删除 -> 恢复
await evalJS(`(() => { const card = [...document.querySelectorAll('#list .card')].find(c => c.querySelector('.issuer')?.textContent === 'FeatDup'); card.querySelector('.del').click(); return true; })()`);
await waitFor(`!!document.querySelector('.modal [data-act="ok"]')`, '删除确认');
await evalJS(`document.querySelector('.modal [data-act="ok"]').click(); true`);
await waitFor(`![...document.querySelectorAll('#list .card .issuer')].some(e => e.textContent === 'FeatDup')`, '删除进入回收站');
await evalJS(`document.querySelector('#btn-trash').click(); true`);
await waitFor(`!!document.querySelector('#trash-body .trash-item')`, '回收站弹窗');
check('回收站列出已删除账户', await evalJS(`document.querySelector('#trash-body').innerText.includes('FeatDup')`));
await evalJS(`(() => {
  const item = [...document.querySelectorAll('#trash-body .trash-item')].find(el => el.innerText.includes('FeatDup'));
  item.querySelector('[data-restore]').click();
  return true;
})()`);
await waitFor(`[...document.querySelectorAll('#list .card .issuer')].some(e => e.textContent === 'FeatDup')`, '从回收站恢复');
check('从回收站恢复账户', true);
await evalJS(`document.querySelector('.modal [data-close]').click(); true`);
await waitFor(`!document.querySelector('.modal')`, '关闭回收站');

// 恢复密钥：生成 -> 锁定 -> 用恢复密钥解锁
await evalJS(`document.querySelector('.nav-item[data-page="security"]').click(); true`);
await waitFor(`!!document.querySelector('#page-security [data-act="recovery-enable"]')`, '恢复密钥按钮');
await evalJS(`document.querySelector('#page-security [data-act="recovery-enable"]').click(); true`);
await waitFor(`!!document.querySelector('#recovery-code')`, '恢复密钥弹窗');
const recoveryCode = await evalJS(`document.querySelector('#recovery-code').textContent.trim()`);
check('生成 24 位一次性恢复密钥', recoveryCode.replace(/[^A-Za-z0-9]/g, '').length === 24, recoveryCode.slice(0, 8) + '…');
await evalJS(`document.querySelector('.modal [data-close]').click(); true`);
await waitFor(`!document.querySelector('.modal')`, '关闭恢复密钥弹窗');
await invoke('lock_vault');
await waitFor(`!document.querySelector('#screen-lock').classList.contains('hidden')`, '锁定界面');
await waitFor(`!document.querySelector('#unlock-recovery').classList.contains('hidden')`, '恢复密钥解锁入口');
await evalJS(`document.querySelector('#unlock-recovery').click(); true`);
await waitFor(`!!document.querySelector('#rec-code')`, '恢复密钥输入弹窗');
await evalJS(`(() => { document.querySelector('#rec-code').value = ${JSON.stringify(recoveryCode)}; document.querySelector('#rec-go').click(); return true; })()`);
await waitFor(`!document.querySelector('#screen-main').classList.contains('hidden') && document.querySelector('#screen-lock').classList.contains('hidden')`, '使用恢复密钥解锁', 20000);
check('使用一次性恢复密钥解锁成功', true);
await invoke('disable_recovery');
check('清理恢复密钥配置', (await invoke('get_status')).hasRecovery === false);

// 备份页：健康巡检 / 完整性校验 / 快照对比
await evalJS(`document.querySelector('.nav-item[data-page="backup"]').click(); true`);
await waitFor(`!!document.querySelector('#page-backup .health-item')`, '备份健康巡检');
check('备份页显示健康巡检与历史快照', await evalJS(`document.querySelector('#page-backup').innerText.includes('备份位置') && document.querySelectorAll('#page-backup .snap-item').length >= 1`));
await evalJS(`document.querySelector('#page-backup [data-act="verify"]').click(); true`);
await waitFor(`!!document.querySelector('#page-backup .check-result')`, '完整性校验结果');
check('完整性校验显示结果', await evalJS(`document.querySelector('#page-backup .check-result').innerText.includes('完整性校验结果')`));
const hasDiffBtn = await evalJS(`!!document.querySelector('#page-backup [data-snap-diff]')`);
if (hasDiffBtn) {
  await evalJS(`document.querySelector('#page-backup [data-snap-diff]').click(); true`);
  await waitFor(`!!document.querySelector('.diff-block') || !!document.querySelector('#snap-pw')`, '快照对比弹窗');
  if (await evalJS(`!!document.querySelector('#snap-pw')`)) {
    await evalJS(`(() => { const el = document.querySelector('#snap-pw'); el.value = '${PASSWORD}'; document.querySelector('.modal [data-act="ok"]').click(); return true; })()`);
    await waitFor(`!!document.querySelector('.diff-block')`, '快照对比结果');
  }
  check('快照对比弹窗显示差异', await evalJS(`document.querySelectorAll('.modal .diff-block').length >= 3`));
  await evalJS(`document.querySelector('.modal [data-close]').click(); true`);
  await waitFor(`!document.querySelector('.modal')`, '关闭对比弹窗');
}

// 审计与诊断弹窗
await evalJS(`document.querySelector('.nav-item[data-page="security"]').click(); true`);
await waitFor(`!!document.querySelector('#page-security [data-act="audit-view"]')`, '安全页');
await evalJS(`document.querySelector('#page-security [data-act="audit-view"]').click(); true`);
await waitFor(`!!document.querySelector('.modal')`, '审计弹窗');
check('审计日志弹窗可打开', await evalJS(`document.querySelector('.modal').innerText.includes('本地审计日志')`));
await evalJS(`document.querySelector('.modal [data-close]').click(); true`);
await waitFor(`!document.querySelector('.modal')`, '关闭审计弹窗');
await evalJS(`document.querySelector('#page-security [data-act="logs-view"]').click(); true`);
await waitFor(`!!document.querySelector('.log-view')`, '诊断日志弹窗');
check('诊断日志弹窗可打开', true);
await evalJS(`document.querySelector('.modal [data-close]').click(); true`);
await waitFor(`!document.querySelector('.modal')`, '关闭诊断弹窗');

// 本地 API 开关（验证令牌自动生成，随后关闭）
await evalJS(`(() => { const el = document.querySelector('[data-setting="apiEnabled"]'); el.checked = true; el.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
await waitFor(`!!document.querySelector('[data-setting="apiEnabled"]')`, '设置页重绘');
await sleep(400);
const stApi = await invoke('get_status');
check('开启本地 API 自动生成令牌', stApi.config.apiEnabled === true && stApi.config.apiToken.length >= 20);
await evalJS(`(() => { const el = document.querySelector('[data-setting="apiEnabled"]'); el.checked = false; el.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
await sleep(400);
check('关闭本地 API', (await invoke('get_status')).config.apiEnabled === false);

// 迷你悬浮窗
await invoke('open_mini_window');
let miniConn = null;
for (let i = 0; i < 30 && !miniConn; i++) {
  await sleep(300);
  const list = await (await fetch(`http://127.0.0.1:${PORT}/json`)).json();
  for (const t of list.filter((x) => x.type === 'page' && /tauri\.localhost/.test(x.url || ''))) {
    if (t.id === mainTarget.id) continue;
    try {
      const c = await connectTo(t);
      const label = await c.evalJS(`(() => { try { return window.__TAURI__.window.getCurrentWindow().label; } catch { return ''; } })()`);
      if (label === 'mini') { miniConn = c; break; }
      c.ws.close();
    } catch { /* ignore */ }
  }
}
check('迷你悬浮窗目标出现', !!miniConn);
if (miniConn) {
  await miniConn.waitFor(`!!document.querySelector('.mini-root')`, '迷你窗渲染');
  await miniConn.waitFor(`document.querySelectorAll('.mini-card').length >= 4 || !!document.querySelector('.mini-locked')`, '迷你窗内容');
  check('迷你窗显示紧凑账户卡片', await miniConn.evalJS(`document.querySelectorAll('.mini-card').length >= 4 && !!document.querySelector('.mini-card .mini-code')`));
  await miniConn.evalJS(`window.__TAURI__.window.getCurrentWindow().hide().then(() => true).catch((e) => 'ERR:' + e)`);
  await miniConn.evalJS(`(() => {
    const btn = document.querySelector('#mini-close');
    if (btn) btn.click();
    return true;
  })()`);
  miniConn.ws.close();
}

// Steam 账号登录添加：界面入口 / 校验 / 命令状态
await evalJS(`document.querySelector('.nav-item[data-page="codes"]').click(); true`);
await waitFor(`!document.querySelector('#page-codes').classList.contains('hidden')`, '回到验证码页');
await evalJS(`document.querySelector('#btn-add').click(); true`);
await waitFor(`!!document.querySelector('#acct-tabs')`, '添加账户弹窗');
check('添加账户有「Steam 登录」标签', await evalJS(`!!document.querySelector('#acct-tabs .tab[data-tab="steam"]')`));
await evalJS(`document.querySelector('#acct-tabs .tab[data-tab="steam"]').click(); true`);
await waitFor(`!!document.querySelector('#steam-login-btn')`, 'Steam 登录面板');
check('Steam 登录面板包含账号 / 密码输入与安全说明',
  await evalJS(`!!document.querySelector('#steam-user') && document.querySelector('#steam-pw')?.type === 'password' && document.querySelector('#steam-flow').innerText.includes('api.steampowered.com')`));
check('Steam 标签下隐藏普通保存按钮', await evalJS(`document.querySelector('#acct-foot').classList.contains('hidden')`));
await evalJS(`document.querySelector('#steam-login-btn').click(); true`);
check('空账号名提示', await evalJS(`!document.querySelector('#steam-error').classList.contains('hidden') && document.querySelector('#steam-error').textContent.includes('账号名')`));
await evalJS(`(() => { const u = document.querySelector('#steam-user'); u.value = 'not_a_real_user'; document.querySelector('#steam-login-btn').click(); return true; })()`);
check('空密码提示', await evalJS(`document.querySelector('#steam-error').textContent.includes('密码')`));
const emptyUserErr = await evalJS(`window.__TAURI__.core.invoke('steam_login_begin', { accountName: '   ', password: 'x' }).then(() => '', (e) => String(e))`);
check('后端拒绝空 Steam 账号名', emptyUserErr.includes('账号名'), emptyUserErr);
const noSessionErr = await evalJS(`window.__TAURI__.core.invoke('steam_login_poll').then(() => '', (e) => String(e))`);
check('无登录会话时轮询给出明确提示', noSessionErr.includes('重新登录') || noSessionErr.includes('已取消'), noSessionErr);
await invoke('steam_login_cancel');
check('取消 Steam 登录命令可用', true);
// 手动表单选 Steam 时给出登录添加入口
await evalJS(`(() => {
  document.querySelector('#acct-tabs .tab[data-tab="form"]').click();
  const sel = document.querySelector('#f-otp-type');
  sel.value = 'steam';
  sel.dispatchEvent(new Event('change', { bubbles: true }));
  return true;
})()`);
check('手动表单选择 Steam 时显示登录添加入口', await evalJS(`!document.querySelector('#steam-form-hint').classList.contains('hidden')`));
await evalJS(`document.querySelector('#steam-goto-tab').click(); true`);
await waitFor(`!document.querySelector('[data-panel="steam"]').classList.contains('hidden')`, '从表单跳到 Steam 标签');
await evalJS(`document.querySelector('.modal [data-close]').click(); true`);
await waitFor(`!document.querySelector('.modal')`, '关闭添加账户弹窗');

// 清理测试账户
const all = await invoke('get_codes');
const tempIds = all.filter((c) => ['FeatHOTP', '微信', 'FeatSteam', 'FeatDup'].includes(c.issuer)).map((c) => c.id);
for (const id of tempIds) {
  try { await invoke('delete_account', { id }); } catch { /* ignore */ }
}
if (tempIds.length) await invoke('purge_trash', { id: null });
// 把测试期间可能进入回收站的旧项也清空？仅清理本次临时账户，避免影响其他测试数据。
await sleep(1200);

const realErrors = errors.filter((e) => !/net::ERR|Failed to load resource/.test(e));
check('界面无未捕获脚本异常', realErrors.length === 0, realErrors.slice(0, 2).join(' | '));

console.log(failures === 0 ? 'ALL_FEATURE_TESTS_PASSED' : `FEATURE_TESTS_FAILED:${failures}`);
ws.close();
process.exit(failures === 0 ? 0 : 1);
