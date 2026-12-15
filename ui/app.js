/* global window, document, localStorage, qrcode */
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));

const IS_MINI = (() => {
  try {
    return window.__TAURI__.window.getCurrentWindow().label === 'mini';
  } catch { return false; }
})();

const ICONS = {
  sun: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/></svg>',
  moon: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z"/></svg>',
  copy: '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>',
  edit: '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/></svg>',
  trash: '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18M8 6V4h8v2M6 6l1 14h10l1-14M10 11v6M14 11v6"/></svg>',
  close: '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg>',
  clipboard: '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="8" y="2" width="8" height="4" rx="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/></svg>',
  image: '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="1.6"/><path d="M21 15l-4.5-4.5L5 20"/></svg>',
  qr: '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><path d="M14 14h3v3h-3zM20 14v.01M14 20h3M20 17v4h-3"/></svg>',
  user: '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="8" r="3.6"/><path d="M4.5 20a7.5 7.5 0 0 1 15 0"/></svg>',
  link: '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1.2 1.2"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1.2-1.2"/></svg>',
  eye: '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 12s3.6-6.5 10-6.5S22 12 22 12s-3.6 6.5-10 6.5S2 12 2 12z"/><circle cx="12" cy="12" r="2.6"/></svg>',
  camera: '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 8h3l1.5-2h7L17 8h3a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1z"/><circle cx="12" cy="13.5" r="3.4"/></svg>',
  download: '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4v11M7 10l5 5 5-5"/><path d="M4 20h16"/></svg>',
  pin: '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 17v5M7 4h10l-1.2 5.2 2.7 2.8H5.5l2.7-2.8z"/></svg>',
  lock: '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="5" y="10.5" width="14" height="9.5" rx="2"/><path d="M8.2 10.5V8a3.8 3.8 0 0 1 7.6 0v2.5"/></svg>',
  check: '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>',
};

const PAGES = {
  codes: { title: '验证码' },
  backup: { title: '备份与恢复', sub: '每次改动实时写入加密备份' },
  security: { title: '安全', sub: '自动锁定、主密码与隐私' },
  about: { title: '关于', sub: '版本、数据位置与诊断' },
};

const PINYIN = (() => {
  const m = {};
  const data = '微w 信x 支z 付f 宝b 淘t 网w 易y 腾t 讯x 百b 度d 京j 东d 华h 为w 小x 米m 阿a 里l 亚y 马m 逊x 苹p 果g 谷g 歌g 脸l 书s 推t 特t 哔b 哩l 抖d 音y 钉d 飞f 企q 业y 银y 行h 招z 商s 工g 建j 中z 国g 邮y 箱x 游y 戏x 云y 盘p 账z 号h 用y 户h 个g 人r 作z 家j 庭t 学x 校x 公g 司s 项x 目m 测c 试s 管g 理l 安a 全q 服f 务w 平p 台t 客k 密m 码m 验y 证z 保b 险x 库k 备b 份f 件j 论l 坛t 社s 区q 博b 客k 知z 乎h 头t 条t 视s 频p 乐y 播b 阅y 读d 新x 闻w 搜s 索s 地d 图t 外w 卖m 美m 团t 饿e 了l 么m 携x 程c 猪z 滴d 出c 租z 高g 德d 航h 空k 铁t 路l 网w 易y 支z 付f 宝b 腾t 讯x 微x 信x 企q 业y 微w 信x 公g 众z 号h 小x 程c 序x 网w 站z 密m 码m 账z 户h 游y 戏x 娱y 乐y 学x 习x 教j 育y 医y 院y 政z 府f 税s 务w 社s 保b 公g 积j 金j 车c 管g 交j 警j 电d 信x 联l 通t 广g 电d 移y 动d 有y 线x 宽k 带d 光g 猫m 路l 由y 器q 摄s 像x 头t 显x 卡k 声s 网w 盘p 存c 储c 充c 电d 桩z 快k 递d 物w 流l 银y 行h 卡k 信x 用y 卡k 贷d 款k 基j 金j 股g 票p 证z 券q 期q 货h 保b 险x';
  for (const pair of data.split(/\s+/)) {
    if (pair.length >= 2) m[pair[0]] = pair[pair.length - 1];
  }
  return m;
})();

const I18N_EN = {
  '验证码': 'Codes', '备份与恢复': 'Backup', '安全': 'Security', '关于': 'About',
  '添加账户': 'Add account', '搜索': 'Search', '验证库': 'Vault', '我的验证码': 'My codes',
  '自动锁定': 'Auto lock', '无操作时限': 'Idle timeout', '保留历史备份份数': 'Snapshots to keep',
  '主密码': 'Master password', '修改主密码…': 'Change master password…',
  '全局快捷键': 'Global hotkeys', '呼出 / 聚焦主窗口': 'Show / focus window',
  '立即锁定保险库': 'Lock vault now', '搜索账户': 'Search accounts',
  '选择 / 复制验证码': 'Select / copy code', '数据安全': 'Data security',
  '实时备份': 'Real-time backup', '备份目录': 'Backup folders', '导出与恢复': 'Export & restore',
  '默认备份目录（本机）': 'Default backup folder (this PC)', '额外备份目录': 'Extra backup folders',
  '打开目录': 'Open folder', '立即备份': 'Back up now', '添加备份目录…': 'Add backup folder…',
  '导出备份文件…': 'Export backup file…', '从备份文件恢复…': 'Restore from backup…',
  '解锁保险库': 'Unlock vault', '解锁': 'Unlock', '创建保险库': 'Create vault',
  '主密码（至少 8 位）': 'Master password (8+ chars)', '确认主密码': 'Confirm master password',
  '创建保险库': 'Create vault', '已有备份？从备份文件恢复': 'Have a backup? Restore from file',
  '忘记主密码？从备份文件恢复': 'Forgot password? Restore from backup',
  '使用 Windows Hello 解锁': 'Unlock with Windows Hello',
  '使用一次性恢复密钥解锁': 'Unlock with one-time recovery key',
  '查看主密码提示': 'Show password hint', '保存': 'Save', '取消': 'Cancel', '确定': 'OK',
  '删除': 'Delete', '编辑': 'Edit', '关闭': 'Close', '返回': 'Back', '复制': 'Copy',
  '历史快照与完整性': 'Snapshots & integrity', '恢复演练': 'Restore drill',
  '多保险库': 'Multiple vaults', '剪贴板与隐私': 'Clipboard & privacy',
  '审计与诊断': 'Audit & diagnostics', '界面与语言': 'Appearance & language',
  '本地 API 与局域网': 'Local API & LAN', '更新检查': 'Update check', '外观': 'Appearance',
  '时间同步': 'Time sync', '备份健康': 'Backup health', '回收站': 'Trash',
  '多选': 'Select', '导出': 'Export', '排序': 'Sort', '最近使用': 'Recent', '手动排序': 'Manual',
  '按名称': 'By name', '按分组': 'By group', '全部': 'All', '置顶': 'Pin', '取消置顶': 'Unpin',
  '移动到分组…': 'Move to group…', '添加标签…': 'Add tag…', '批量删除': 'Delete selected',
};
const I18N_ATTR = {
  '搜索账户': 'Search accounts', '添加账户': 'Add account', '编辑': 'Edit', '删除': 'Delete',
  '复制验证码': 'Copy code', '锁定保险库': 'Lock vault', '关闭': 'Close', '最小化': 'Minimize',
  '最大化': 'Maximize', '关闭到托盘': 'Close to tray', '返回验证码': 'Back to codes',
  '收起侧栏': 'Collapse sidebar', '展开侧栏': 'Expand sidebar', '切换主题': 'Toggle theme',
};

const state = {
  status: null,
  codes: [],
  codesAt: 0,
  search: '',
  cards: new Map(),
  metaSig: '',
  selectedId: null,
  refreshing: false,
  setupDir: null,
  touchAt: 0,
  page: 'codes',
  sidebarCollapsed: localStorage.getItem('twofa-sidebar-collapsed') === '1',
  theme: localStorage.getItem('twofa-theme') || 'light',
  pollTimer: null,
  tickTimer: null,
  tickRefreshQueued: false,
  sortMode: localStorage.getItem('twofa-sort') || 'manual',
  groupFilter: 'all',
  multiMode: false,
  checked: new Set(),
  revealed: new Set(),
  backupHealth: null,
  snapshots: null,
  externalBackups: null,
  backupChecks: null,
  auditLog: null,
  lanInfo: null,
  lanSessions: [],
  diagInfo: null,
  logs: null,
  duplicates: [],
  revealTimer: null,
  privacyCode: '',
  sudoUntil: 0,
  lastClickedId: null,
};

// ---------------------------------------------------------------------------
// 工具函数
// ---------------------------------------------------------------------------

function errMsg(e) {
  if (typeof e === 'string') return e;
  if (e && typeof e.message === 'string') return e.message;
  try { return JSON.stringify(e); } catch { return String(e); }
}

function esc(s) {
  return String(s == null ? '' : s)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}
const escAttr = esc;

function describeUA(ua) {
  const s = String(ua || '');
  if (!s) return '未知设备';
  const os = /iPhone/i.test(s) ? 'iPhone' : /iPad/i.test(s) ? 'iPad' : /Android/i.test(s) ? 'Android' : /Windows/i.test(s) ? 'Windows' : /Mac OS X|Macintosh/i.test(s) ? 'macOS' : /Linux/i.test(s) ? 'Linux' : '其他系统';
  const br = /Edg\//i.test(s) ? 'Edge' : /Firefox\//i.test(s) ? 'Firefox' : /Chrome\//i.test(s) ? 'Chrome' : /Safari\//i.test(s) ? 'Safari' : /curl/i.test(s) ? 'curl' : '浏览器';
  return `${os} · ${br}`;
}

function formatCode(code, digits) {
  if (!code) return '------';
  if (!/^\d+$/.test(code)) return code;
  const n = digits || code.length;
  const half = Math.ceil(n / 2);
  return code.length > half ? code.slice(0, half) + ' ' + code.slice(half) : code;
}

function hashHue(str) {
  let h = 0;
  for (let i = 0; i < str.length; i++) h = (h * 31 + str.charCodeAt(i)) % 360;
  return h;
}

function formatTime(ts) {
  if (!ts) return '尚未备份';
  const d = new Date(ts * 1000);
  const now = new Date();
  const p = (n) => String(n).padStart(2, '0');
  const hm = `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
  if (d.toDateString() === now.toDateString()) return hm;
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${hm}`;
}

function formatSize(n) {
  if (!n) return '0 B';
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(2)} MB`;
}

let toastTimer = null;
function toast(msg, ms = 2400, action = null) {
  const el = $('#toast');
  if (!el) return;
  el.innerHTML = '';
  const span = document.createElement('span');
  span.textContent = msg;
  el.appendChild(span);
  if (action && action.label && typeof action.fn === 'function') {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'toast-action';
    btn.textContent = action.label;
    btn.onclick = () => {
      el.classList.remove('show');
      action.fn();
    };
    el.appendChild(btn);
  }
  el.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove('show'), action ? Math.max(ms, 5000) : ms);
}

function showErr(el, msg) {
  if (!el) return;
  el.textContent = msg;
  el.classList.remove('hidden');
}

function setBusy(btn, busy, busyText) {
  if (!btn) return;
  if (busy) {
    btn.dataset.oldText = btn.textContent;
    btn.disabled = true;
    if (busyText) btn.textContent = busyText;
  } else {
    btn.disabled = false;
    if (btn.dataset.oldText) btn.textContent = btn.dataset.oldText;
  }
}

function passwordScore(pw) {
  let score = 0;
  if (pw.length >= 8) score++;
  if (pw.length >= 12) score++;
  if (pw.length >= 16) score++;
  if (/[a-z]/.test(pw) && /[A-Z]/.test(pw)) score++;
  if (/\d/.test(pw)) score++;
  if (/[^A-Za-z0-9\s]/.test(pw)) score++;
  if (pw.length < 8) score = Math.min(score, 1);
  const label = score <= 2 ? '较弱' : score <= 4 ? '一般' : score === 5 ? '较强' : '很强';
  return { score, label };
}

function pinyinInitials(text) {
  let out = '';
  for (const ch of String(text || '')) {
    if (PINYIN[ch]) out += PINYIN[ch];
    else if (/[A-Za-z0-9]/.test(ch)) out += ch.toLowerCase();
  }
  return out;
}

function searchHay(item) {
  return [
    item.issuer, item.name, item.note, item.secureNote, item.url, item.group, (item.tags || []).join(' '),
    pinyinInitials(`${item.issuer} ${item.name} ${item.group} ${(item.tags || []).join(' ')}`),
  ].join(' ').toLowerCase();
}

function splitSearchTokens(str) {
  const out = [];
  let cur = '';
  let quote = '';
  for (const ch of str) {
    if (quote) {
      if (ch === quote) quote = '';
      else cur += ch;
    } else if (ch === '"' || ch === "'") {
      quote = ch;
    } else if (/\s/.test(ch)) {
      if (cur) { out.push(cur); cur = ''; }
    } else {
      cur += ch;
    }
  }
  if (cur) out.push(cur);
  return out;
}

function rotationDue(item, withinDays = 0) {
  if (!item.rotateDays || !item.secretChangedAt) return false;
  const dueAt = item.secretChangedAt + item.rotateDays * 86400;
  return dueAt <= Date.now() / 1000 + withinDays * 86400;
}

function matchSearchToken(item, tok, hay) {
  if (!tok) return true;
  let negate = false;
  if (tok.startsWith('-') && tok.length > 1) { negate = true; tok = tok.slice(1); }
  let result;
  const m = tok.match(/^([a-zA-Z]+):(.*)$/);
  if (m) {
    const key = m[1].toLowerCase();
    const val = m[2].toLowerCase();
    if (key === 'group') result = (item.group || '').toLowerCase().includes(val);
    else if (key === 'tag') result = (item.tags || []).some((t) => t.toLowerCase().includes(val));
    else if (key === 'type') result = (item.otpType || 'totp').toLowerCase() === val;
    else if (key === 'url') result = (item.url || '').toLowerCase().includes(val);
    else if (key === 'has') {
      if (val === 'note') result = !!(item.note || item.secureNote);
      else if (val === 'secure') result = !!item.secureNote;
      else if (val === 'url') result = !!item.url;
      else if (val === 'rotate') result = !!item.rotateDays;
      else result = false;
    } else if (key === 'used') {
      const dm = val.match(/^(\d+)([dhm]?)$/);
      if (dm) {
        const n = Number(dm[1]);
        const unit = dm[2] || 'd';
        const secs = unit === 'h' ? n * 3600 : unit === 'm' ? n * 60 : n * 86400;
        result = !!item.lastUsedAt && (Date.now() / 1000 - item.lastUsedAt) <= secs;
      } else if (val === 'never') result = !item.lastUsedAt;
      else result = false;
    } else if (key === 'is') {
      if (val === 'pinned') result = !!item.pinned;
      else if (val === 'unpinned') result = !item.pinned;
      else if (val === 'steam') result = item.otpType === 'steam';
      else if (val === 'hotp') result = item.otpType === 'hotp';
      else if (val === 'totp') result = !item.otpType || item.otpType === 'totp';
      else if (val === 'unused') result = !item.lastUsedAt;
      else if (val === 'due' || val === 'rotatedue') result = rotationDue(item, 0);
      else if (val === 'expiring') result = rotationDue(item, 14);
      else if (val === 'noted') result = !!(item.note || item.secureNote);
      else result = false;
    } else {
      result = hay.includes(tok.toLowerCase());
    }
  } else {
    result = hay.includes(tok.toLowerCase());
  }
  return negate ? !result : result;
}

function matchesSearch(item, q) {
  if (!q || !q.trim()) return true;
  const hay = searchHay(item);
  const groups = String(q).split(/\s+OR\s+|\s+or\s+|\s+\|\s+/);
  return groups.some((group) => {
    const tokens = splitSearchTokens(group.trim());
    if (!tokens.length) return true;
    return tokens.every((tok) => matchSearchToken(item, tok, hay));
  });
}

function highlightText(text) {
  const raw = String(text == null ? '' : text);
  const q = (state.search || '').trim();
  if (!q) return esc(raw);
  const words = [];
  for (const group of q.split(/\s+OR\s+|\s+or\s+|\s+\|\s+/)) {
    for (let tok of splitSearchTokens(group.trim())) {
      if (!tok || tok === 'OR' || tok === 'or' || tok === '|') continue;
      if (tok.startsWith('-')) tok = tok.slice(1);
      const colon = tok.indexOf(':');
      if (colon > 0) {
        const key = tok.slice(0, colon).toLowerCase();
        if (['group', 'tag', 'type', 'is', 'url', 'has', 'used'].includes(key)) continue;
      }
      if (tok.length >= 1) words.push(tok);
    }
  }
  if (!words.length) return esc(raw);
  const escaped = words
    .sort((a, b) => b.length - a.length)
    .map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
  try {
    const re = new RegExp('(' + escaped.join('|') + ')', 'gi');
    return raw.split(re).map((part, i) => (i % 2 === 1 ? `<mark>${esc(part)}</mark>` : esc(part))).join('');
  } catch {
    return esc(raw);
  }
}

function getSmartGroups() {
  try {
    const arr = JSON.parse(localStorage.getItem('twofa_smart_groups') || '[]');
    return Array.isArray(arr) ? arr.filter((g) => g && typeof g.q === 'string' && g.q.trim()) : [];
  } catch { return []; }
}

function renderSmartGroups() {
  const wrap = $('#smart-groups');
  if (!wrap) return;
  const groups = getSmartGroups();
  const active = (state.search || '').trim();
  const builtin = [
    { name: '最近未使用', q: 'is:unused' },
    { name: 'Steam 账户', q: 'type:steam' },
    { name: '需轮换密钥', q: 'is:due' },
    { name: '带加密备忘', q: 'has:secure' },
  ];
  const chip = (name, q, extra = '') => `<button type="button" class="filter-chip${active === q ? ' is-active' : ''}" data-smart-q="${escAttr(q)}"><span>${esc(name)}</span>${extra}</button>`;
  const customQuery = active && !builtin.some((g) => g.q === active) && !groups.some((g) => g.q === active);
  wrap.innerHTML = `
    <button type="button" class="filter-chip filter-all${active ? '' : ' is-active'}" data-smart-q=""><span>全部</span></button>
    ${builtin.map((g) => chip(g.name, g.q)).join('')}
    ${groups.map((g, i) => chip(g.name, g.q, `<i data-smart-del="${i}" title="删除智能分组">×</i>`)).join('')}
    ${customQuery ? `<span class="filter-chip is-active filter-custom"><span>${esc(active)}</span><i data-smart-clear title="清除筛选">×</i></span>` : ''}
    <button type="button" class="filter-add" id="smart-add" title="把当前搜索条件保存为智能分组">＋</button>`;
  const addBtn = $('#smart-add', wrap);
  if (addBtn) addBtn.onclick = async () => {
    const q = (state.search || '').trim();
    if (!q) { toast('先在搜索框输入筛选条件，再保存为智能分组'); return; }
    const name = await askText('保存智能分组', '给这个搜索条件起个名字', q, '例如 30 天未使用');
    if (name === null || !name.trim()) return;
    const list = getSmartGroups();
    list.push({ name: name.trim().slice(0, 30), q });
    localStorage.setItem('twofa_smart_groups', JSON.stringify(list));
    renderSmartGroups();
    toast('已保存智能分组');
  };
  const applyQuery = (q) => {
    const input = $('#search');
    if (input) input.value = q;
    state.search = q;
    state.metaSig = '';
    if (state.page !== 'codes') navigate('codes');
    else syncList();
    renderSmartGroups();
  };
  $$('[data-smart-q]', wrap).forEach((btn) => {
    btn.onclick = (ev) => {
      if (ev.target.closest('[data-smart-del]')) return;
      const q = btn.dataset.smartQ;
      applyQuery(active === q ? '' : q);
    };
  });
  $$('[data-smart-clear]', wrap).forEach((el) => {
    el.onclick = (ev) => { ev.stopPropagation(); applyQuery(''); };
  });
  $$('[data-smart-del]', wrap).forEach((el) => {
    el.onclick = (ev) => {
      ev.stopPropagation();
      const i = Number(el.dataset.smartDel);
      const list = getSmartGroups();
      list.splice(i, 1);
      localStorage.setItem('twofa_smart_groups', JSON.stringify(list));
      renderSmartGroups();
    };
  });
}

function applyDensity() {
  const d = state.status?.config?.listDensity || 'comfortable';
  document.body.classList.remove('density-compact', 'density-grid', 'density-comfortable');
  document.body.classList.add('density-' + (d === 'compact' || d === 'grid' ? d : 'comfortable'));
}

async function requireSudo(reason) {
  if (Date.now() < state.sudoUntil) return true;
  return new Promise((resolve) => {
    const m = openModal(
      `<div class="modal-head">
         <h2>确认主密码</h2>
         <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
       </div>
       <p class="muted small">敏感操作需要再次验证身份：${esc(reason || '')}</p>
       <label class="field">主密码<input type="password" id="sudo-pw" autocomplete="current-password" placeholder="输入主密码"></label>
       <div class="error hidden" id="sudo-err"></div>
       <div class="modal-foot">
         <button type="button" class="ghost" data-act="cancel">取消</button>
         <button type="button" class="primary" data-act="ok">确认</button>
       </div>`,
      { small: true, onClose: () => resolve(false) }
    );
    const input = $('#sudo-pw', m.modal);
    const err = $('#sudo-err', m.modal);
    setTimeout(() => input.focus(), 30);
    let settled = false;
    const ok = async () => {
      const pw = input.value;
      if (!pw) { showErr(err, '请输入主密码'); return; }
      err.classList.add('hidden');
      const btn = $('[data-act="ok"]', m.modal);
      setBusy(btn, true, '验证中…');
      try {
        const valid = await invoke('verify_master_password', { password: pw });
        if (!valid) { showErr(err, '主密码不正确'); setBusy(btn, false); input.select(); return; }
        input.value = '';
        state.sudoUntil = Date.now() + 120000;
        settled = true;
        resolve(true);
        m.close();
      } catch (e) { showErr(err, errMsg(e)); setBusy(btn, false); }
    };
    $('[data-act="ok"]', m.modal).onclick = ok;
    $('[data-act="cancel"]', m.modal).onclick = () => { settled = true; resolve(false); m.close(); };
    input.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); ok(); } });
  });
}

function hideContextMenu() {
  const menu = $('#ctx-menu');
  if (menu) menu.classList.add('hidden');
}

function openCardContextMenu(ev, item) {
  ev.preventDefault();
  setSelected(item.id);
  const menu = $('#ctx-menu');
  if (!menu) return;
  const entries = [
    ['复制验证码', 'copy'],
    ['编辑账户', 'edit'],
    [item.pinned ? '取消置顶' : '置顶', 'pin'],
    ['账户二维码', 'qr'],
    ['大屏验证码', 'focus'],
    ['更改密钥…', 'rotate'],
    ['移动到分组…', 'group'],
    ['添加标签…', 'tag'],
    ['账户时间线', 'timeline'],
  ];
  if (item.name) entries.splice(1, 0, ['复制用户名', 'user']);
  if (item.url) entries.splice(2, 0, ['打开网址', 'url']);
  if (item.secureNote) entries.splice(2, 0, ['复制加密备忘', 'secure']);
  if (item.otpType === 'steam') entries.push(['Steam 工具…', 'steam']);
  entries.push(['移动到其他保险库…', 'move-vault']);
  entries.push(['移到回收站', 'del']);
  menu.innerHTML = entries.map(([label, act]) => `<button type="button" class="ctx-item${act === 'del' ? ' danger' : ''}" data-ctx="${act}">${esc(label)}</button>`).join('');
  menu.classList.remove('hidden');
  const rect = menu.getBoundingClientRect();
  const x = Math.min(ev.clientX, window.innerWidth - rect.width - 8);
  const y = Math.min(ev.clientY, window.innerHeight - rect.height - 8);
  menu.style.left = Math.max(6, x) + 'px';
  menu.style.top = Math.max(6, y) + 'px';
  $$('[data-ctx]', menu).forEach((btn) => {
    btn.onclick = async () => {
      const act = btn.dataset.ctx;
      hideContextMenu();
      await runContextAction(item, act);
    };
  });
}

async function runContextAction(item, act) {
  try {
    if (act === 'copy') {
      const card = state.cards.get(item.id)?.el;
      await copyCode(item, card);
    } else if (act === 'user') {
      await invoke('copy_text', { text: item.name });
      toast('已复制用户名：' + item.name);
    } else if (act === 'url') {
      await invoke('open_url', { url: item.url });
    } else if (act === 'secure') {
      await invoke('copy_text', { text: item.secureNote });
      toast('已复制加密备忘');
    } else if (act === 'edit') {
      openAccountModal(item.id);
    } else if (act === 'pin') {
      const report = await invoke('bulk_accounts', { ids: [item.id], action: item.pinned ? 'unpin' : 'pin', value: '' });
      await afterMutation(report);
      toast(item.pinned ? '已取消置顶' : '已置顶');
    } else if (act === 'qr') {
      openAccountQr(item.id);
    } else if (act === 'focus') {
      openFocusMode(item.id);
    } else if (act === 'steam') {
      openSteamTools(item.id);
    } else if (act === 'rotate') {
      const ok = await confirmDialog({
        title: '更换账户密钥',
        bodyHtml: `<p>将保留「${esc(item.issuer || item.name || '未命名')}」的名称、分组、标签、备注与图标，只替换 Base32 密钥。替换前会自动生成一份快照，之后可在备份页对比 / 恢复。</p>`,
        confirmText: '继续',
      });
      if (!ok) return;
      const secret = await askText('更换账户密钥', '输入新的 Base32 密钥', '', '新的设置密钥', '请先在对应网站重置 2FA 并获取新的设置密钥。');
      if (secret === null || !secret.trim()) return;
      const report = await invoke('rotate_account_secret', { id: item.id, secret: secret.trim() });
      await afterMutation(report);
      toast('密钥已更换，旧快照已保留', 3600);
    } else if (act === 'group') {
      const value = await askText('移动到分组', '分组名称（留空表示移出分组）', item.group || '', '例如 工作 / 个人');
      if (value === null) return;
      const report = await invoke('bulk_accounts', { ids: [item.id], action: 'group', value });
      await afterMutation(report);
      showUndoToast('已移动到分组');
    } else if (act === 'tag') {
      const value = await askText('添加标签', '标签名称', '', '例如 重要');
      if (value === null || !value.trim()) return;
      const report = await invoke('bulk_accounts', { ids: [item.id], action: 'add_tag', value });
      await afterMutation(report);
      showUndoToast('已添加标签');
    } else if (act === 'timeline') {
      const entries = await invoke('account_timeline', { id: item.id });
      const rows = entries.slice().reverse().map((e) => `<div class="audit-row"><span class="muted small">${esc(formatTime(e.at))}</span><strong>${esc(e.event)}</strong><span class="muted small">${esc(e.detail || '')}</span></div>`).join('');
      openModal(`<div class="modal-head"><h2>账户时间线</h2><button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button></div>
        <p class="muted small">${esc([item.issuer, item.name].filter(Boolean).join(' · ') || '未命名')} · 来自本地审计日志（不含密钥与验证码）</p>
        <div class="modal-body audit-list">${rows || '<p class="muted small">暂无时间线记录（需开启审计日志并对此账户做过操作）。</p>'}</div>
        <div class="modal-foot"><button type="button" class="primary" data-close>关闭</button></div>`, { wide: true });
    } else if (act === 'move-vault') {
      const vaults = (state.status?.vaults || []).filter((v) => !v.active && v.exists);
      if (!vaults.length) {
        toast('没有其他已创建的保险库；请先在「安全 → 多保险库」中创建并解锁一个目标保险库', 4200);
        return;
      }
      const picked = await new Promise((resolve) => {
        const title = item.issuer || item.name || '未命名';
        const m = openModal(
          `<div class="modal-head">
             <h2>移动到其他保险库</h2>
             <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
           </div>
           <p class="muted small">将把「${esc(title)}」从当前保险库移动到目标保险库，并从当前保险库删除。移动前会自动为当前保险库保留一份快照；目标保险库主文件会立即更新（不会自动生成目标保险库的历史快照）。</p>
           <div class="form-stack">
             <label class="field">目标保险库
               <select id="mv-target">${vaults.map((v) => `<option value="${escAttr(v.id)}">${esc(v.name)}</option>`).join('')}</select>
             </label>
             <label class="field">目标保险库主密码
               <input type="password" id="mv-pw" autocomplete="off">
             </label>
           </div>
           <div class="error hidden" id="mv-err"></div>
           <div class="modal-foot">
             <button type="button" class="ghost" data-act="cancel">取消</button>
             <button type="button" class="primary" data-act="ok">移动</button>
           </div>`,
          { small: true, onClose: () => resolve(null) }
        );
        const pwInput = $('#mv-pw', m.modal);
        setTimeout(() => pwInput.focus(), 30);
        const ok = () => {
          const pw = pwInput.value;
          if (!pw) { showErr($('#mv-err', m.modal), '请输入目标保险库主密码'); pwInput.focus(); return; }
          const targetVaultId = $('#mv-target', m.modal).value;
          resolve({ id: targetVaultId, pw });
          m.close();
        };
        $('[data-act="ok"]', m.modal).onclick = ok;
        $('[data-act="cancel"]', m.modal).onclick = () => { resolve(null); m.close(); };
        pwInput.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); ok(); } });
      });
      if (!picked) return;
      const report = await invoke('move_account_to_vault', { id: item.id, targetVaultId: picked.id, password: picked.pw });
      toast('已移动账户到目标保险库');
      await afterMutation(report);
    } else if (act === 'del') {
      confirmDelete(item);
    }
  } catch (e) { toast(errMsg(e), 3600); }
}

function openCommandPalette() {
  const commands = [
    { label: '搜索验证码', hint: 'Ctrl+F', run: () => { navigate('codes'); $('#search')?.focus(); } },
    { label: '添加 / 导入账户', hint: 'Ctrl+N', run: () => openAccountModal(null) },
    { label: '导出账户', hint: 'Ctrl+E', run: () => openExportModal(null) },
    { label: '立即备份', hint: '', run: () => handleBackupAction('backup-now') },
    { label: '运行恢复演练', hint: '', run: () => handleBackupAction('drill-done') },
    { label: '从备份文件恢复…', hint: '', run: () => restoreFlow() },
    { label: '打开回收站', hint: '', run: () => openTrashModal() },
    { label: '锁定保险库', hint: 'Ctrl+L', run: async () => { try { const st = await invoke('lock_vault'); renderStatus(st); } catch {} showLock(); } },
    { label: '备份与恢复', hint: '', run: () => navigate('backup') },
    { label: '安全设置', hint: '', run: () => navigate('security') },
    { label: '关于', hint: '', run: () => navigate('about') },
    { label: '切换浅色 / 深色主题', hint: '', run: async () => {
      const next = effectiveTheme() === 'dark' ? 'light' : 'dark';
      state.theme = next;
      localStorage.setItem('twofa-theme', next);
      applyTheme();
      await saveConfig({ theme: next }, null);
    } },
    { label: '打开迷你悬浮窗', hint: '', run: () => invoke('open_mini_window').catch((e) => toast(errMsg(e))) },
    { label: '重置窗口位置', hint: '', run: () => invoke('reset_window_position').then(() => toast('窗口位置已重置')).catch((e) => toast(errMsg(e))) },
    { label: '生成随机强密码', hint: '', run: async () => {
      const out = await invoke('generate_random_secret', { kind: 'password', length: 20 });
      await invoke('copy_text', { text: out });
      toast('已生成并复制随机密码');
    } },
  ];
  const m = openModal(
    `<div class="modal-head"><h2>命令面板</h2><button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button></div>
     <input id="cmd-input" class="cmd-input" type="text" placeholder="输入命令名称…" autocomplete="off" spellcheck="false">
     <div id="cmd-list" class="cmd-list"></div>`,
    { small: true }
  );
  const input = $('#cmd-input', m.modal);
  const list = $('#cmd-list', m.modal);
  let filtered = commands.slice();
  let active = 0;
  const render = () => {
    list.innerHTML = filtered.map((c, i) => `<button type="button" class="cmd-item${i === active ? ' is-active' : ''}" data-cmd="${commands.indexOf(c)}"><span>${esc(c.label)}</span><kbd>${esc(c.hint || '')}</kbd></button>`).join('') || '<p class="muted small">没有匹配的命令</p>';
    $$('[data-cmd]', list).forEach((b) => b.onclick = () => {
      const cmd = commands[Number(b.dataset.cmd)];
      m.close();
      setTimeout(() => cmd.run(), 20);
    });
  };
  const apply = () => {
    const q = input.value.trim().toLowerCase();
    filtered = commands.filter((c) => !q || c.label.toLowerCase().includes(q) || c.hint.toLowerCase().includes(q));
    active = 0;
    render();
  };
  input.addEventListener('input', apply);
  input.addEventListener('keydown', (ev) => {
    if (ev.key === 'ArrowDown') { ev.preventDefault(); active = Math.min(filtered.length - 1, active + 1); render(); }
    else if (ev.key === 'ArrowUp') { ev.preventDefault(); active = Math.max(0, active - 1); render(); }
    else if (ev.key === 'Enter') {
      ev.preventDefault();
      const cmd = filtered[active];
      if (!cmd) return;
      m.close();
      setTimeout(() => cmd.run(), 20);
    }
  });
  render();
  setTimeout(() => input.focus(), 30);
}

async function qrSvgToPngDataUrl(text, px = 640) {
  const svg = renderQrSvg(text);
  if (!svg || !svg.includes('<svg')) throw new Error('二维码生成失败');
  const img = new Image();
  await new Promise((resolve, reject) => {
    img.onload = resolve;
    img.onerror = () => reject(new Error('二维码渲染失败'));
    img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
  });
  const canvas = document.createElement('canvas');
  canvas.width = px;
  canvas.height = px;
  const ctx = canvas.getContext('2d');
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, px, px);
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(img, 0, 0, px, px);
  return canvas.toDataURL('image/png');
}

async function saveQrPng(text, name) {
  const dataUrl = await qrSvgToPngDataUrl(text);
  const path = await invoke('save_png_dialog', { dataUrl, name });
  return path;
}

async function openPrintSheet(ids) {
  const uris = await invoke('get_export_uris', { ids });
  if (!uris.length) { toast('没有可打印的账户'); return; }
  const m = openModal(
    `<div class="modal-head no-print"><h2>A4 二维码迁移单（预览）</h2><button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button></div>
     <p class="muted small no-print">每页 2 列 × 4 行，二维码始终为白底黑码并保留 4 模块静区；关闭本弹窗不会保存任何图片，打印时只输出下方清单。</p>
     <div class="print-area" id="print-area">
       <div class="print-title">TwoFA 两步验证迁移二维码</div>
       <div class="print-sub">打印时间：${esc(new Date().toLocaleString())} · 共 ${uris.length} 个账户 · 请离线妥善保管</div>
       <div class="print-grid">
         ${uris.map((u) => `<div class="print-card"><div class="qr-box">${renderQrSvg(u.uri)}</div><strong>${esc(u.label || '未命名')}</strong><span class="print-code">${esc((u.uri.match(/secret=([^&]+)/i) || [])[1] || '')}</span></div>`).join('')}
       </div>
     </div>
     <div class="modal-foot no-print">
       <button type="button" class="ghost" data-close>关闭</button>
       <button type="button" class="primary" id="print-sheet-btn">打印 / 另存为 PDF</button>
     </div>`,
    { wide: true }
  );
  $('#print-sheet-btn', m.modal).onclick = () => {
    try { window.print(); } catch (e) { toast(errMsg(e)); }
  };
}


function showUndoToast(msg) {
  toast(msg, 5000, {
    label: '撤销',
    fn: async () => {
      try {
        const report = await invoke('undo_last_change');
        await afterMutation(report);
        toast('已撤销上一步操作');
      } catch (e) { toast(errMsg(e)); }
    },
  });
}



const BRANDS = [
  [/(^|\b)git(hub)?\b|github/i, 'GH', '#24292f'],
  [/google|谷歌/i, 'G', '#4285f4'],
  [/microsoft|微软|outlook|hotmail/i, 'MS', '#00a4ef'],
  [/steam/i, 'ST', '#1b2838'],
  [/qq|腾讯/i, 'Q', '#12b7f5'],
  [/微信|wechat|weixin/i, 'W', '#07c160'],
  [/支付宝|alipay/i, '支', '#1677ff'],
  [/淘宝|taobao|alibaba|阿里/i, '淘', '#ff5000'],
  [/京东|jd\.com|\bjd\b/i, 'JD', '#e1251b'],
  [/baidu|百度/i, '度', '#2932e1'],
  [/weibo|微博/i, '微', '#e6162d'],
  [/网易|netease|163\.com/i, '易', '#d81e06'],
  [/bilibili|哔哩/i, 'B', '#fb7299'],
  [/抖音|douyin/i, '抖', '#161823'],
  [/huawei|华为/i, 'HW', '#c7000b'],
  [/xiaomi|小米/i, 'MI', '#ff6900'],
  [/amazon|亚马逊/i, 'a', '#ff9900'],
  [/apple|icloud|苹果/i, 'A', '#1d1d1f'],
  [/discord/i, 'D', '#5865f2'],
  [/gitlab/i, 'GL', '#fc6d26'],
  [/cloudflare/i, 'CF', '#f38020'],
  [/dropbox/i, 'DB', '#0061ff'],
  [/twitter|\bx\b/i, 'X', '#111111'],
  [/facebook/i, 'f', '#1877f2'],
  [/instagram/i, 'IG', '#e1306c'],
  [/binance|币安/i, 'BN', '#f0b90b'],
  [/telegram/i, 'TG', '#26a5e4'],
  [/netflix/i, 'N', '#e50914'],
  [/paypal/i, 'PP', '#003087'],
  [/银行|bank/i, '银', '#1f6feb'],
  [/邮箱|mail/i, '邮', '#6e7781'],
];

function brandFor(item) {
  if (item.icon && item.icon.startsWith('data:image/')) {
    return { html: `<img src="${escAttr(item.icon)}" alt="">`, color: item.iconColor || '#eee' };
  }
  const label = `${item.issuer || ''} ${item.name || ''}`;
  for (const [re, glyph, color] of BRANDS) {
    if (re.test(label)) return { html: esc(item.icon || glyph), color: item.iconColor || color };
  }
  const title = (item.issuer || item.name || '?').trim();
  return { html: esc(item.icon || (title.charAt(0) || '?').toUpperCase()), color: item.iconColor || `hsl(${hashHue(title)} 62% 48%)` };
}

function applyI18n() {
  const lang = state.status?.config?.language || 'zh';
  if (lang !== 'en') return;
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  const nodes = [];
  while (walker.nextNode()) nodes.push(walker.currentNode);
  for (const n of nodes) {
    const raw = n.nodeValue;
    const t = raw.trim();
    if (!t) continue;
    if (I18N_EN[t]) {
      n.nodeValue = raw.replace(t, I18N_EN[t]);
    }
  }
  $$('[placeholder],[title]').forEach((el) => {
    for (const attr of ['placeholder', 'title']) {
      const v = el.getAttribute(attr);
      if (v && I18N_EN[v]) el.setAttribute(attr, I18N_EN[v]);
      else if (v && I18N_ATTR[v]) el.setAttribute(attr, I18N_ATTR[v]);
    }
  });
}

// ---------------------------------------------------------------------------
// 主题 / 外观 / 窗口
// ---------------------------------------------------------------------------

function effectiveTheme() {
  const mode = state.status?.config?.theme || state.theme;
  if (mode === 'system') {
    return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }
  return mode === 'dark' ? 'dark' : 'light';
}

function applyTheme() {
  const mode = state.status?.config?.theme || state.theme;
  const eff = effectiveTheme();
  document.documentElement.dataset.theme = eff;
  const btn = $('#btn-theme');
  if (btn) btn.innerHTML = eff === 'dark' ? ICONS.sun : ICONS.moon;
  void mode;
}

function applyVisualSettings() {
  const cfg = state.status?.config || {};
  const root = document.documentElement;
  if (cfg.accentColor && /^#[0-9a-fA-F]{3,6}$/.test(cfg.accentColor)) {
    root.style.setProperty('--accent', cfg.accentColor);
    root.style.setProperty('--accent-strong', cfg.accentColor);
    root.style.setProperty('--accent-soft', `color-mix(in srgb, ${cfg.accentColor} 12%, transparent)`);
  } else {
    root.style.removeProperty('--accent');
    root.style.removeProperty('--accent-strong');
    root.style.removeProperty('--accent-soft');
  }
  root.style.setProperty('--user-bg', cfg.customBackground ? `url("${cfg.customBackground}")` : 'none');
  document.body.dataset.bgStyle = cfg.bgStyle || 'plain';
  document.body.classList.toggle('reduce-motion', !!cfg.reduceMotion);
  document.body.classList.toggle('high-contrast', !!cfg.highContrast);
  const scale = Number(cfg.uiScale) > 0 ? Number(cfg.uiScale) : 1;
  if (root.style.zoom !== String(scale)) root.style.zoom = String(scale);
  applyTheme();
  applyDensity();
  applyI18n();
}

function bindWindowChrome() {
  let win = null;
  try { win = window.__TAURI__.window.getCurrentWindow(); } catch { win = null; }
  document.addEventListener('click', async (ev) => {
    const btn = ev.target.closest('.win-btn');
    if (!btn || !win) return;
    ev.stopPropagation();
    try {
      if (btn.dataset.win === 'minimize') await win.minimize();
      else if (btn.dataset.win === 'toggle') await win.toggleMaximize();
      else if (btn.dataset.win === 'close') await win.close();
    } catch { /* ignore */ }
  });
  window.addEventListener('dblclick', (ev) => {
    if (win && ev.target.closest('[data-tauri-drag-region]') && !ev.target.closest('button,input,a')) {
      win.toggleMaximize().catch(() => {});
    }
  });
}

// ---------------------------------------------------------------------------
// 屏幕 / 页面切换
// ---------------------------------------------------------------------------

function hideScreens() {
  $$('.screen').forEach((s) => s.classList.add('hidden'));
}

function beijingNowParts(d = new Date()) {
  try {
    const fmt = new Intl.DateTimeFormat('zh-CN', {
      timeZone: 'Asia/Shanghai',
      year: 'numeric',
      month: 'numeric',
      day: 'numeric',
      weekday: 'long',
      hour: '2-digit',
      hour12: false,
    });
    const parts = {};
    for (const p of fmt.formatToParts(d)) parts[p.type] = p.value;
    return {
      year: Number(parts.year),
      month: Number(parts.month),
      day: Number(parts.day),
      week: parts.weekday || '',
      hour: Number(parts.hour) % 24,
    };
  } catch {
    // 极旧的 WebView 不支持 timeZone 参数时退回手动 +8 小时偏移
    const bj = new Date(d.getTime() + 8 * 3600 * 1000);
    return {
      year: bj.getUTCFullYear(),
      month: bj.getUTCMonth() + 1,
      day: bj.getUTCDate(),
      week: ['星期日', '星期一', '星期二', '星期三', '星期四', '星期五', '星期六'][bj.getUTCDay()],
      hour: bj.getUTCHours(),
    };
  }
}

function updateGreetingHeader() {
  const dateEl = $('#today-date');
  const greetEl = $('#greeting-main');
  if (!dateEl || !greetEl) return;
  const now = beijingNowParts(new Date());
  dateEl.textContent = `${now.year}年${now.month}月${now.day}日 ${now.week}`;
  const h = now.hour;
  let greet = '你好';
  if (h < 5) greet = '夜深了';
  else if (h < 9) greet = '早上好';
  else if (h < 12) greet = '上午好';
  else if (h < 14) greet = '中午好';
  else if (h < 18) greet = '下午好';
  else if (h < 23) greet = '晚上好';
  else greet = '夜深了';
  greetEl.textContent = greet;
}

function applySidebarState() {
  const shell = $('#screen-main');
  if (shell) shell.classList.toggle('sidebar-collapsed', state.sidebarCollapsed);
}

function updateTopbar() {
  const meta = PAGES[state.page] || PAGES.codes;
  const title = $('#page-title');
  const sub = $('#page-sub');
  const hero = $('#hero-head');
  const heading = $('#page-heading');
  updateGreetingHeader();
  if (hero) hero.classList.toggle('hidden', state.page !== 'codes');
  if (heading) heading.classList.toggle('hidden', state.page === 'codes');
  if (!title || !sub) return;
  title.textContent = meta.title;
  if (state.page === 'codes') {
    const n = state.codes.length;
    sub.textContent = n ? `${n} 个账户 · 实时备份` : '实时备份已开启';
  } else {
    sub.textContent = meta.sub;
  }
  const back = $('#btn-back-home');
  if (back) back.classList.toggle('is-muted', state.page === 'codes');
}

async function navigate(page) {
  if (!PAGES[page]) return;
  state.page = page;
  $$('.nav-item').forEach((b) => b.classList.toggle('is-active', b.dataset.page === page));
  $$('.page').forEach((p) => p.classList.toggle('hidden', p.id !== `page-${page}`));
  const shell = $('.page-shell');
  if (shell) shell.scrollTop = 0;
  updateTopbar();
  if (page === 'codes') syncList();
  else {
    renderSettingsPages();
    if (page === 'backup') loadBackupData();
    if (page === 'security') loadSecurityExtras();
    if (page === 'about') loadAboutExtras();
  }
  invoke('touch').catch(() => {});
}

function renderStatus(st) {
  state.status = st;
  applyVisualSettings();
  const places = 1 + (st.extraBackupDirs ? st.extraBackupDirs.length : 0);
  const last = formatTime(st.lastBackupAt);
  const pending = (st.pendingBackups || []).length;

  const footer = $('#backup-status');
  if (footer) {
    footer.textContent = `最近备份 ${last} · 备份位置 ${places} 处 · 保留快照 ${st.keepSnapshots} 份${pending ? ` · ${pending} 个目录待重试` : ''}`;
  }

  const sideStatus = $('#side-backup-status');
  if (sideStatus) {
    if (pending) sideStatus.textContent = `备份待重试（${pending}）`;
    else sideStatus.textContent = places > 1 ? `已实时备份到 ${places} 处` : '仅本机备份';
  }
  const sideSub = $('#side-backup-sub');
  if (sideSub) sideSub.textContent = places > 1 ? `最近 ${last}` : '最近 ' + last + ' · 建议加云盘';

  const meta = $('#lock-meta');
  if (meta) meta.textContent = `最近备份：${last} · 备份位置 ${places} 处 · 每个改动实时加密`;

  const version = $('#app-version');
  if (version) version.textContent = `TwoFA ${st.version || '0.1.0'} · ${st.locked ? '已锁定' : '已解锁'}`;

  const hotkeyErr = (st.hotkeyErrors || []).length;
  if (hotkeyErr) {
    const sub = $('#page-sub');
    if (sub && state.page === 'security') sub.textContent = st.hotkeyErrors[0];
  }
  updateTopbar();
  if (state.page !== 'codes') renderSettingsPages();
  else syncList();
  if (IS_MINI) renderMini();
}

function showSetup() {
  stopPolling();
  hideScreens();
  state.setupDir = null;
  $('#setup-dir').textContent = '未选择，仅备份到本机';
  $('#setup-error').classList.add('hidden');
  const hint = $('#setup-hint');
  if (hint) hint.value = '';
  const strength = $('#setup-strength');
  if (strength) strength.textContent = '密码强度：—';
  $('#screen-setup').classList.remove('hidden');
  setTimeout(() => $('#setup-pw').focus(), 30);
}

function showLock() {
  stopPolling();
  state.codes = [];
  state.cards.clear();
  state.metaSig = '';
  state.revealed.clear();
  state.checked.clear();
  state.multiMode = false;
  const list = $('#list');
  if (list) list.innerHTML = '';
  const modalRoot = $('#modal-root');
  if (modalRoot) modalRoot.innerHTML = '';
  const tx = $('#toast');
  if (tx) tx.classList.remove('show');
  const clipEl = $('#clip-indicator');
  if (clipEl) clipEl.classList.add('hidden');
  const printArea = $('#print-area');
  if (printArea) printArea.innerHTML = '';
  if (clipHideTimer) { clearInterval(clipHideTimer); clipHideTimer = null; }
  hideContextMenu();
  state.lastClickedId = null;
  state.sudoUntil = 0;
  const navCount = $('#nav-count');
  if (navCount) navCount.textContent = '0';
  hideScreens();
  $('#screen-lock').classList.remove('hidden');
  const cfg = state.status?.config || {};
  const hintBtn = $('#unlock-hint-btn');
  const hintBox = $('#unlock-hint');
  if (hintBtn) {
    hintBtn.classList.toggle('hidden', !state.status?.passwordHint);
    if (hintBox) hintBox.classList.add('hidden');
  }
  const helloBtn = $('#unlock-hello');
  if (helloBtn) helloBtn.classList.toggle('hidden', !cfg.helloEnabled);
  const recBtn = $('#unlock-recovery');
  if (recBtn) recBtn.classList.toggle('hidden', !state.status?.hasRecovery);
  if (state.status) {
    state.status.locked = true;
    renderStatus(state.status);
  }
  const pw = $('#unlock-pw');
  pw.value = '';
  $('#unlock-error').classList.add('hidden');
  setTimeout(() => pw.focus(), 30);
  refreshStatus();
}

function stopPolling() {
  if (state.pollTimer) { clearInterval(state.pollTimer); state.pollTimer = null; }
  if (state.tickTimer) { clearInterval(state.tickTimer); state.tickTimer = null; }
  if (state.revealTimer) { clearInterval(state.revealTimer); state.revealTimer = null; }
  if (state.remoteRetryTimer) { clearInterval(state.remoteRetryTimer); state.remoteRetryTimer = null; }
}

function startPolling() {
  stopPolling();
  state.pollTimer = setInterval(refreshCodes, 1000);
  state.tickTimer = setInterval(tickRender, 200);
  state.revealTimer = setInterval(updatePrivacyTimer, 600);
  state.remoteRetryTimer = setInterval(remoteAutoTick, 30000);
}

async function enterMain() {
  hideScreens();
  $('#screen-main').classList.remove('hidden');
  state.page = 'codes';
  navigate('codes');
  startPolling();
  await refreshCodes();
  setTimeout(() => { checkClipboardImportHint(); processPendingBackupFile(); }, 1200);
  applyDensity();
  renderSmartGroups();
  if (state.status?.lastUnlockNote) {
    toast(state.status.lastUnlockNote, 5000);
  }
  if (state.status?.crashRecovered) {
    toast('检测到上次异常退出，已为你恢复保险库并写入诊断日志', 4200);
  }
  if (state.status?.pendingBackups?.length) {
    toast(`有备份目录待重试：${state.status.pendingBackups[0]}`, 4200);
  }
  if ((state.status?.locationWarnings || []).length) {
    setTimeout(() => toast(`提示：${state.status.locationWarnings[0]}`, 6000), 900);
  }
  if (state.status?.lastCrash) {
    setTimeout(() => toast('上次运行发生崩溃，可在首次运行向导 / 诊断信息查看摘要', 5200), 1700);
  }
  setTimeout(() => { checkUpdateOnStartup(); }, 2600);
}

async function refreshStatus() {
  try {
    const st = await invoke('get_status');
    renderStatus(st);
    return st;
  } catch { return null; }
}

async function refreshDuplicates() {
  try {
    state.duplicates = (await invoke('duplicate_secrets')) || [];
  } catch { state.duplicates = []; }
  const banner = $('#dups-banner');
  if (banner) {
    if (state.duplicates.length) {
      banner.textContent = `发现 ${state.duplicates.length} 组账户共用同一密钥，点击查看`;
      banner.classList.remove('hidden');
    } else {
      banner.classList.add('hidden');
    }
  }
}

async function afterMutation(report) {
  await refreshStatus();
  await refreshCodes();
  refreshDuplicates();
  if (report && report.warnings && report.warnings.length) {
    toast(`已保存，但部分备份失败：${report.warnings[0]}`, 4200);
  } else if (report && report.failures && report.failures.length) {
    toast('已保存，但部分备份失败，可在备份页重试', 4200);
  }
  if (state.page === 'backup') loadBackupData();
  maybeAutoWebdavBackup();
  maybeAutoS3Backup();
}

function isDecoyActive() {
  return !!(state.status?.vaults || []).find((v) => v.active)?.isDecoy || !!state.status?.isDecoyActive;
}

async function maybeAutoS3Backup() {
  const cfg = state.status?.config || {};
  if (isDecoyActive()) return;
  if (!cfg.s3AutoBackup || !cfg.s3Endpoint || !cfg.s3Bucket || state.status?.locked) return;
  if (state.s3AutoBusy) return;
  state.s3AutoBusy = true;
  try {
    const res = await invoke('s3_backup_now');
    const el = $('#s3-status');
    if (el) el.textContent = `自动上传成功：${res.file}（${formatSize(res.size)}）`;
  } catch (e) {
    const el = $('#s3-status');
    if (el) el.textContent = '自动上传失败：' + errMsg(e) + '（已加入自动重试队列）';
    if (!state.s3AutoToastAt || Date.now() - state.s3AutoToastAt > 300000) {
      state.s3AutoToastAt = Date.now();
      toast('S3 自动上传失败：' + errMsg(e), 4200);
    }
  } finally { state.s3AutoBusy = false; }
}

async function maybeAutoWebdavBackup() {
  const cfg = state.status?.config || {};
  if (isDecoyActive()) return;
  if (!cfg.webdavAutoBackup || !cfg.webdavUrl || state.status?.locked) return;
  if (state.webdavAutoBusy) return;
  state.webdavAutoBusy = true;
  try {
    const res = await invoke('webdav_backup_now');
    state.lastWebdavAutoAt = Date.now();
    const el = $('#webdav-status');
    if (el) el.textContent = `自动上传成功：${res.file}（${formatSize(res.size)}）`;
  } catch (e) {
    const el = $('#webdav-status');
    if (el) el.textContent = '自动上传失败：' + errMsg(e) + '（已加入自动重试队列）';
    if (!state.webdavAutoToastAt || Date.now() - state.webdavAutoToastAt > 300000) {
      state.webdavAutoToastAt = Date.now();
      toast('WebDAV 自动上传失败：' + errMsg(e), 4200);
    }
  } finally { state.webdavAutoBusy = false; }
}

async function remoteAutoTick() {
  if (!state.status || state.status.locked || isDecoyActive() || state.remoteRetryBusy) return;
  const cfg = state.status.config || {};
  if (!cfg.webdavAutoBackup && !cfg.s3AutoBackup) return;
  state.remoteRetryBusy = true;
  try {
    const res = await invoke('remote_auto_tick');
    const ran = res.ran || [];
    for (const r of ran) {
      const label = r.kind === 's3' ? 'S3' : 'WebDAV';
      const el = $(r.kind === 's3' ? '#s3-status' : '#webdav-status');
      if (r.ok) {
        const msg = `自动重试成功：${r.file}（${formatSize(r.size)}）`;
        if (el) el.textContent = msg;
        toast(`${label} ${msg}`);
      } else {
        const msg = `自动重试失败：${r.error}`;
        if (el) el.textContent = msg;
        if (!state.remoteToastAt || Date.now() - state.remoteToastAt > 300000) {
          state.remoteToastAt = Date.now();
          toast(`${label} ${msg}`, 4200);
        }
      }
    }
    if (ran.length) {
      try { state.status = await invoke('get_status'); } catch {}
    }
  } catch {} finally { state.remoteRetryBusy = false; }
}

// ---------------------------------------------------------------------------
// 动态码列表
// ---------------------------------------------------------------------------

async function refreshCodes() {
  if (state.refreshing) return;
  state.refreshing = true;
  try {
    const list = await invoke('get_codes');
    state.codes = Array.isArray(list) ? list : [];
    state.codesAt = Date.now();
    syncList();
    tickRender();
    if (IS_MINI) renderMini();
  } catch (e) {
    const msg = errMsg(e);
    if (msg.includes('锁定')) {
      if (IS_MINI) renderMini();
      else if (!$('#screen-main').classList.contains('hidden')) showLock();
    }
  } finally {
    state.refreshing = false;
  }
}

function sortedCodes() {
  const arr = state.codes.slice();
  const mode = state.sortMode;
  arr.sort((a, b) => {
    if (!!a.pinned !== !!b.pinned) return a.pinned ? -1 : 1;
    if (mode === 'name') {
      return `${a.issuer}${a.name}`.localeCompare(`${b.issuer}${b.name}`, 'zh-Hans-CN');
    }
    if (mode === 'recent') {
      return (b.lastUsedAt || 0) - (a.lastUsedAt || 0) || `${a.issuer}`.localeCompare(`${b.issuer}`);
    }
    if (mode === 'group') {
      const ga = a.group || '￿';
      const gb = b.group || '￿';
      return ga.localeCompare(gb, 'zh-Hans-CN') || (a.sortOrder || 0) - (b.sortOrder || 0);
    }
    return (a.sortOrder || 0) - (b.sortOrder || 0);
  });
  return arr;
}

function metaSignature(codes) {
  return [
    state.sortMode,
    state.search,
    state.status?.config?.privacyMode ? 'p1' : 'p0',
    state.multiMode ? '1' : '0',
    [...state.checked].join(','),
    codes.map((c) => [
      c.id, c.issuer, c.name, c.note, c.secureNote, c.digits, c.period, c.algorithm, c.otpType,
      c.counter, c.url, c.group, (c.tags || []).join(';'), c.pinned ? 1 : 0,
      c.sortOrder, c.lastUsedAt, c.icon, c.iconColor, c.offsetSecs, c.rotateDays, c.secretChangedAt,
    ].join('\u0001')).join('\u0002'),
  ].join('\u0003');
}

function updatePrivacyTimer() {
  if (!state.status?.config?.privacyMode) return;
  const now = Date.now();
  for (const item of state.codes) {
    const ref = state.cards.get(item.id);
    if (!ref) continue;
    const revealed = state.revealed.has(item.id) || (ref.el.matches(':hover') && !state.multiMode);
    const masked = !revealed;
    if (masked && ref.lastCode !== '__masked__') {
      ref.codeEl.textContent = item.otpType === 'steam' ? '•••••' : '•'.repeat(item.digits || 6);
      ref.lastCode = '__masked__';
      ref.codeEl.classList.add('masked');
    } else if (!masked && ref.lastCode === '__masked__') {
      ref.codeEl.textContent = formatCode(item.code, item.digits);
      ref.lastCode = item.code;
      ref.codeEl.classList.remove('masked');
    }
  }
}

function buildList() {
  const list = $('#list');
  if (!list) return;
  list.innerHTML = '';
  state.cards.clear();
  const privacy = !!state.status?.config?.privacyMode;
  const codes = sortedCodes();
  for (const item of codes) {
    const card = document.createElement('div');
    card.className = 'card';
    card.dataset.id = item.id;
    if (item.pinned) card.classList.add('is-pinned');
    if (state.multiMode && state.checked.has(item.id)) card.classList.add('checked');
    card.draggable = state.sortMode === 'manual' && !state.multiMode && !state.search;
    if (state.sortMode === 'manual' && !state.multiMode && !state.search) card.classList.add('draggable');
    const brand = brandFor(item);
    const title = item.issuer || item.name || '未命名';
    const sub = item.issuer ? (item.name || item.note || '') : (item.note || '');
    const typeBadge = item.otpType === 'hotp' ? '<span class="type-badge hotp">HOTP</span>'
      : item.otpType === 'steam' ? '<span class="type-badge steam">Steam</span>' : '';
    const groupTag = item.group ? `<span class="chip group-chip">${esc(item.group)}</span>` : '';
    const tagsHtml = (item.tags || []).map((t) => `<span class="chip">#${esc(t)}</span>`).join('');
    const noteChip = item.secureNote ? '<span class="chip note-chip" title="含加密备忘">🔒 备忘</span>' : '';
    const dueChip = rotationDue(item, 0)
      ? '<span class="chip warn-chip" title="建议轮换密钥">⌛ 需轮换</span>'
      : rotationDue(item, 14) ? '<span class="chip warn-chip" title="14 天内需要轮换">⌛ 即将轮换</span>' : '';
    const offsetChip = item.offsetSecs ? `<span class="chip" title="该账户单独时间偏移">⏱ ${item.offsetSecs > 0 ? '+' : ''}${item.offsetSecs}s</span>` : '';
    const masked = privacy;
    const codeText = masked
      ? (item.otpType === 'steam' ? '•••••' : '•'.repeat(item.digits || 6))
      : formatCode(item.code, item.digits);
    const hotpTimer = item.otpType === 'hotp'
      ? `<div class="hotp-cell"><span class="hotp-count">#${item.counter}</span><button type="button" class="mini next-hotp" title="生成下一个 HOTP 码">下一个</button></div>`
      : `<div class="ring" aria-hidden="true">
          <svg viewBox="0 0 46 46">
            <circle class="ring-bg" cx="23" cy="23" r="19"></circle>
            <circle class="ring-fg" cx="23" cy="23" r="19"></circle>
          </svg>
          <span class="countdown"></span>
        </div>`;
    card.innerHTML = `
      <div class="card-check-wrap"><input type="checkbox" class="card-check" ${state.checked.has(item.id) ? 'checked' : ''} aria-label="选择"></div>
      <div class="avatar${item.icon && item.icon.startsWith('data:image/') ? ' avatar-img' : ''}" style="--brand:${escAttr(brand.color)}">${brand.html}</div>
      <div class="account-block">
        <div class="issuer-line"><div class="issuer"></div>${item.pinned ? `<span class="pin-mark" title="已置顶">${ICONS.pin}</span>` : ''}${typeBadge}</div>
        <div class="name"></div>
        <div class="chips">${groupTag}${tagsHtml}${noteChip}${dueChip}${offsetChip}</div>
      </div>
      <div class="code-cell">
        <span class="code${masked ? ' masked' : ''}"></span>
        ${privacy ? `<button type="button" class="mini reveal" title="显示/隐藏验证码">${ICONS.eye}</button>` : ''}
        <button type="button" class="copy-chip copy" title="复制验证码">${ICONS.copy}</button>
      </div>
      <div class="timer-cell">${hotpTimer}</div>
      <div class="row-actions">
        <button type="button" class="mini edit" title="编辑">${ICONS.edit}</button>
        <button type="button" class="mini qr" title="导出二维码">${ICONS.qr}</button>
        ${item.otpType === 'steam' ? `<button type="button" class="mini steam-tool" title="Steam 工具">${ICONS.lock}</button>` : ''}
        ${item.name ? `<button type="button" class="mini copy-user" title="复制用户名">${ICONS.user}</button>` : ''}
        ${item.url ? `<button type="button" class="mini open-url" title="打开网址">${ICONS.link}</button>` : ''}
        <button type="button" class="mini del" title="移到回收站">${ICONS.trash}</button>
      </div>`;
    $('.issuer', card).innerHTML = highlightText(title);
    $('.name', card).innerHTML = highlightText(sub);
    $('.code', card).textContent = codeText;
    const ringEl = $('.ring-fg', card);
    const ringC = 2 * Math.PI * 19;
    if (ringEl) ringEl.style.strokeDasharray = String(ringC);
    list.appendChild(card);
    state.cards.set(item.id, {
      el: card,
      codeEl: $('.code', card),
      cdEl: $('.countdown', card),
      ringEl,
      ringC,
      lastCode: privacy ? '__masked__' : item.code,
    });
    bindCardDrag(card, item.id);
  }
}

function bindCardDrag(card, id) {
  if (!card.draggable) return;
  card.addEventListener('dragstart', (ev) => {
    ev.dataTransfer.effectAllowed = 'move';
    ev.dataTransfer.setData('text/twofa-id', id);
    card.classList.add('dragging');
  });
  card.addEventListener('dragend', () => card.classList.remove('dragging'));
  card.addEventListener('dragover', (ev) => {
    if (!ev.dataTransfer.types.includes('text/twofa-id')) return;
    ev.preventDefault();
    const dragging = $('#list .card.dragging');
    if (!dragging || dragging === card) return;
    const rect = card.getBoundingClientRect();
    const after = ev.clientY > rect.top + rect.height / 2;
    card.parentNode.insertBefore(dragging, after ? card.nextSibling : card);
  });
  card.addEventListener('drop', async (ev) => {
    ev.preventDefault();
    const ids = $$('#list .card').map((c) => c.dataset.id);
    try {
      const report = await invoke('reorder_accounts', { ids });
      toast('已调整排序');
      await afterMutation(report);
    } catch (e) { toast(errMsg(e)); }
  });
}

function renderGroupFilter() {
  const wrap = $('#group-filter');
  if (!wrap) return;
  const groups = [...new Set(state.codes.map((c) => c.group).filter(Boolean))];
  if (!groups.length) {
    wrap.classList.add('hidden');
    wrap.innerHTML = '';
    return;
  }
  wrap.classList.remove('hidden');
  if (state.groupFilter !== 'all' && !groups.includes(state.groupFilter)) state.groupFilter = 'all';
  wrap.innerHTML = `<button type="button" class="chip-btn${state.groupFilter === 'all' ? ' is-active' : ''}" data-group="all">全部</button>`
    + groups.map((g) => `<button type="button" class="chip-btn${state.groupFilter === g ? ' is-active' : ''}" data-group="${escAttr(g)}">${esc(g)}</button>`).join('');
}

function syncList() {
  const codes = sortedCodes();
  const sig = metaSignature(codes);
  if (sig !== state.metaSig) {
    state.metaSig = sig;
    buildList();
    renderGroupFilter();
    renderSelectionBar();
  } else {
    for (const item of codes) {
      const ref = state.cards.get(item.id);
      if (ref && !ref.codeEl.classList.contains('masked') && ref.lastCode !== item.code) {
        ref.codeEl.textContent = formatCode(item.code, item.digits);
        ref.lastCode = item.code;
      }
    }
  }
  const count = $('#nav-count');
  if (count) count.textContent = String(state.codes.length);
  const sideCount = $('#side-vault-sub');
  if (sideCount) sideCount.textContent = `${state.codes.length} 个账户`;
  const codesCount = $('#codes-count-label');
  if (codesCount) codesCount.textContent = `${state.codes.length} 个账户 · 实时备份`;
  updateTopbar();
  const dupSig = state.codes.map((c) => `${c.id}:${c.issuer}:${c.secret || ''}`).join('|');
  if (dupSig !== state.dupsSig) {
    state.dupsSig = dupSig;
    refreshDuplicates();
  }
  applyFilter();
  tickRender();
  updatePrivacyTimer();
}

function applyFilter() {
  const q = state.search.trim().toLowerCase();
  let visible = 0;
  for (const item of state.codes) {
    const ref = state.cards.get(item.id);
    if (!ref) continue;
    const match = matchesSearch(item, q)
      && (state.groupFilter === 'all' || item.group === state.groupFilter);
    ref.el.classList.toggle('hidden', !match);
    if (match) visible++;
  }
  const visibleIds = $$('#list .card')
    .filter((el) => !el.classList.contains('hidden'))
    .map((el) => el.dataset.id);
  if (!visibleIds.includes(state.selectedId)) {
    state.selectedId = visibleIds.length ? visibleIds[0] : null;
  }
  for (const [id, ref] of state.cards) {
    ref.el.classList.toggle('selected', id === state.selectedId);
  }
  const empty = $('#empty');
  const emptyTitle = $('#empty h3');
  const emptyText = $('#empty p');
  const clipBtn = $('#btn-clip');
  const list = $('#list');
  const head = $('#list-head');
  const filterBar = $('#smart-groups');
  if (filterBar) filterBar.classList.remove('hidden');
  if (state.codes.length === 0) {
    empty.classList.remove('hidden');
    emptyTitle.textContent = '还没有账户';
    emptyText.textContent = '首次使用向导：从截图 / 二维码 / 链接 / Aegis、2FAS、Bitwarden、CSV 导入，或手动添加第一个两步验证账户。';
    if (clipBtn) clipBtn.classList.remove('hidden');
    list.classList.add('hidden');
    head.classList.add('hidden');
  } else if (visible === 0) {
    empty.classList.remove('hidden');
    emptyTitle.textContent = '没有匹配的账户';
    emptyText.textContent = '换个关键词或分组试试。';
    if (clipBtn) clipBtn.classList.add('hidden');
    list.classList.add('hidden');
    head.classList.add('hidden');
  } else {
    empty.classList.add('hidden');
    list.classList.remove('hidden');
    head.classList.remove('hidden');
  }
}

function tickRender() {
  if (!state.codes.length) return;
  const elapsed = (Date.now() - state.codesAt) / 1000;
  let needRefresh = false;
  for (const item of state.codes) {
    const ref = state.cards.get(item.id);
    if (!ref || !ref.ringEl) continue;
    const rem = item.remaining - elapsed;
    const clamped = Math.max(0, rem);
    const period = item.period || 30;
    const frac = Math.max(0, Math.min(1, clamped / period));
    if (ref.cdEl) ref.cdEl.textContent = String(Math.ceil(clamped));
    ref.ringEl.style.strokeDashoffset = String(ref.ringC * (1 - frac));
    ref.el.classList.toggle('low', rem <= 5);
    ref.codeEl.classList.toggle('low', rem <= 5);
    if (rem <= 0) needRefresh = true;
  }
  if (needRefresh && !state.tickRefreshQueued) {
    state.tickRefreshQueued = true;
    setTimeout(() => {
      state.tickRefreshQueued = false;
      refreshCodes();
    }, 60);
  }
}

function renderSelectionBar() {
  const bar = $('#selection-bar');
  if (!bar) return;
  if (!state.multiMode) {
    bar.classList.add('hidden');
    return;
  }
  bar.classList.remove('hidden');
  const n = state.checked.size;
  const visibleCount = $$('#list .card').filter((el) => !el.classList.contains('hidden')).length || state.codes.length;
  bar.innerHTML = `
    <label class="inline-check"><input type="checkbox" id="sel-all" ${n && n >= visibleCount ? 'checked' : ''}> 全选筛选结果</label>
    <span class="muted small">已选 ${n} 个</span>
    <span class="spacer"></span>
    <button type="button" class="ghost small-btn" data-bulk="pin">置顶</button>
    <button type="button" class="ghost small-btn" data-bulk="unpin">取消置顶</button>
    <button type="button" class="ghost small-btn" data-bulk="group">移动到分组…</button>
    <button type="button" class="ghost small-btn" data-bulk="add_tag">添加标签…</button>
    <button type="button" class="ghost small-btn" data-bulk="remove_tag">移除标签…</button>
    <button type="button" class="ghost small-btn" data-bulk="export">导出所选…</button>
    <button type="button" class="ghost small-btn danger-btn" data-bulk="delete">删除所选</button>`;
  const all = $('#sel-all', bar);
  if (all) all.onchange = () => {
    if (all.checked) {
      const visible = $$('#list .card').filter((el) => !el.classList.contains('hidden')).map((el) => el.dataset.id);
      const ids = visible.length ? visible : state.codes.map((c) => c.id);
      ids.forEach((id) => state.checked.add(id));
    } else state.checked.clear();
    state.syncAllFiltered = true;
    state.metaSig = '';
    syncList();
  };
  $$('[data-bulk]', bar).forEach((btn) => {
    btn.onclick = () => handleBulk(btn.dataset.bulk);
  });
}

async function handleBulk(action) {
  const ids = [...state.checked];
  if (!ids.length) { toast('请先勾选账户'); return; }
  if (action === 'export') { openExportModal(ids); return; }
  if (action === 'delete') {
    const ok = await confirmDialog({
      title: '批量删除',
      bodyHtml: `确定把选中的 <b>${ids.length}</b> 个账户移到回收站吗？`,
      confirmText: '移到回收站',
      danger: true,
    });
    if (!ok) return;
  }
  let value = '';
  if (action === 'group') {
    value = await askText('移动到分组', '分组名称（留空表示移出分组）', '', '例如 工作 / 个人');
    if (value === null) return;
  } else if (action === 'add_tag' || action === 'remove_tag') {
    value = await askText(action === 'add_tag' ? '添加标签' : '移除标签', '标签名称', '', '例如 重要');
    if (value === null || !value.trim()) return;
  }
  try {
    const report = await invoke('bulk_accounts', { ids, action, value });
    state.checked.clear();
    state.multiMode = false;
    state.metaSig = '';
    showUndoToast(action === 'delete' ? '批量删除已保存' : '批量操作已保存');
    await afterMutation(report);
  } catch (e) { toast(errMsg(e)); }
}

function openFocusMode(id) {
  const initial = state.codes.find((c) => c.id === id);
  if (!initial) { toast('账户不存在或保险库已锁定'); return; }
  let timer = null;
  const title = initial.issuer || initial.name || '未命名';
  const sub = initial.issuer ? (initial.name || '') : (initial.note || '');
  const m = openModal(
    `<div class="modal-head">
       <h2>大屏验证码</h2>
       <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
     </div>
     <div class="focus-body">
       <div class="focus-issuer">${esc(title)}</div>
       <div class="focus-name muted">${esc(sub)}</div>
       <div class="focus-code" aria-live="polite">------</div>
       <div class="focus-progress"><span></span></div>
       <div class="focus-meta muted small"></div>
       <div class="row focus-actions">
         <button type="button" class="primary focus-copy">复制验证码</button>
         ${initial.otpType === 'hotp' ? '<button type="button" class="ghost focus-next">下一个 HOTP</button>' : ''}
         <button type="button" class="ghost" data-close>关闭</button>
       </div>
     </div>`,
    { className: 'focus-modal', onClose: () => { if (timer) { clearInterval(timer); timer = null; } } }
  );
  const codeEl = $('.focus-code', m.modal);
  const barEl = $('.focus-progress span', m.modal);
  const metaEl = $('.focus-meta', m.modal);
  const render = () => {
    const cur = state.codes.find((c) => c.id === id) || initial;
    const elapsed = (Date.now() - state.codesAt) / 1000;
    const isHotp = cur.otpType === 'hotp';
    const period = cur.period || 30;
    const rem = isHotp ? 0 : Math.max(0, Math.ceil((cur.remaining || 0) - elapsed));
    if (codeEl) codeEl.textContent = formatCode(cur.code, cur.digits);
    if (barEl) barEl.style.width = isHotp ? '100%' : Math.round(Math.max(0, Math.min(1, rem / period)) * 100) + '%';
    if (metaEl) metaEl.textContent = isHotp ? `HOTP · 计数器 #${cur.counter}` : `${rem} 秒后刷新 · 点击下方按钮复制`;
  };
  const copyBtn = $('.focus-copy', m.modal);
  if (copyBtn) copyBtn.onclick = async () => {
    const cur = state.codes.find((c) => c.id === id) || initial;
    await copyCode(cur, state.cards.get(id)?.el || null);
  };
  const nextBtn = $('.focus-next', m.modal);
  if (nextBtn) nextBtn.onclick = async () => {
    try {
      const report = await invoke('increment_hotp_steps', { id, steps: 1 });
      toast('HOTP 计数器已推进 1 步');
      await afterMutation(report);
      render();
    } catch (e) { toast(errMsg(e)); }
  };
  render();
  timer = setInterval(render, 200);
}

async function copyCode(item, card) {
  if (item.otpType !== 'hotp' && state.status?.config?.expiryGuard !== false) {
    const elapsed = (Date.now() - state.codesAt) / 1000;
    const rem = item.remaining - elapsed;
    if (item.period > 6 && rem <= 2 && rem > 0) {
      toast('验证码即将过期，请等刷新后再复制');
      return;
    }
  }
  try {
    await invoke('copy_text', { text: item.code });
    const secs = state.status?.config?.clipboardClearSecs ?? 30;
    toast(`已复制 ${formatCode(item.code, item.digits)}${secs ? ` · ${secs} 秒后自动清除` : ''}`, 2800);
    const chip = card && $('.copy-chip', card);
    if (chip) {
      chip.classList.add('copied');
      setTimeout(() => chip.classList.remove('copied'), 900);
    }
    invoke('mark_used', { id: item.id }).then(() => refreshCodes()).catch(() => {});
  } catch (e) {
    toast('复制失败：' + errMsg(e));
  }
}

function setSelected(id) {
  state.selectedId = id;
  for (const [cardId, ref] of state.cards) {
    ref.el.classList.toggle('selected', cardId === id);
  }
}

function visibleCardIds() {
  return $$('#list .card')
    .filter((el) => !el.classList.contains('hidden'))
    .map((el) => el.dataset.id);
}

function selectRelative(delta) {
  if (state.page !== 'codes' || !state.codes.length) return;
  const visible = visibleCardIds();
  if (!visible.length) return;
  let idx = visible.indexOf(state.selectedId);
  if (idx < 0) idx = 0;
  else idx = (idx + delta + visible.length) % visible.length;
  setSelected(visible[idx]);
  const ref = state.cards.get(state.selectedId);
  if (ref) ref.el.scrollIntoView({ block: 'nearest' });
}

async function copySelectedCode() {
  if (!state.selectedId) return;
  const item = state.codes.find((c) => c.id === state.selectedId);
  if (!item) return;
  const ref = state.cards.get(state.selectedId);
  await copyCode(item, ref ? ref.el : null);
}

async function copySelectedUsername() {
  if (!state.selectedId) { toast('请先选择账户'); return; }
  const item = state.codes.find((c) => c.id === state.selectedId);
  if (!item || !item.name) { toast('该账户没有用户名'); return; }
  try {
    await invoke('copy_text', { text: item.name });
    toast(`已复制用户名：${item.name}`);
  } catch (e) { toast(errMsg(e)); }
}

// ---------------------------------------------------------------------------
// 弹窗框架
// ---------------------------------------------------------------------------

const modalStack = [];

function openModal(innerHTML, opts = {}) {
  const root = $('#modal-root');
  const backdrop = document.createElement('div');
  backdrop.className = 'modal-backdrop';
  backdrop.innerHTML = `<div class="modal${opts.small ? ' small' : ''}${opts.wide ? ' wide' : ''}${opts.className ? ' ' + escAttr(opts.className) : ''}" role="dialog" aria-modal="true">${innerHTML}</div>`;
  root.appendChild(backdrop);
  const modal = backdrop.firstElementChild;
  const entry = {
    backdrop,
    modal,
    close: () => {
      if (!backdrop.isConnected) return;
      backdrop.remove();
      const i = modalStack.indexOf(entry);
      if (i >= 0) modalStack.splice(i, 1);
      if (opts.onClose) opts.onClose();
    },
  };
  backdrop.addEventListener('mousedown', (e) => {
    if (e.target === backdrop) entry.close();
  });
  $$('[data-close]', modal).forEach((b) => b.addEventListener('click', entry.close));
  modalStack.push(entry);
  applyI18n();
  return entry;
}

function confirmDialog({ title, bodyHtml, confirmText = '确定', cancelText = '取消', danger = false }) {
  return new Promise((resolve) => {
    const m = openModal(
      `<div class="modal-head">
         <h2>${esc(title)}</h2>
         <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
       </div>
       <div class="modal-body">${bodyHtml}</div>
       <div class="modal-foot">
         <button type="button" class="ghost" data-act="cancel">${esc(cancelText)}</button>
         <button type="button" class="primary${danger ? ' danger-primary' : ''}" data-act="ok">${esc(confirmText)}</button>
       </div>`,
      { small: true, onClose: () => resolve(false) }
    );
    $('[data-act="cancel"]', m.modal).onclick = () => { resolve(false); m.close(); };
    $('[data-act="ok"]', m.modal).onclick = () => { resolve(true); m.close(); };
  });
}

function askText(title, label, value = '', placeholder = '', hint = '', opts = {}) {
  return new Promise((resolve) => {
    const m = openModal(
      `<div class="modal-head">
         <h2>${esc(title)}</h2>
         <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
       </div>
       <div class="form-stack">
         <label class="field">${esc(label)}<input type="${opts.password ? 'password' : 'text'}" id="ask-input" value="${escAttr(value)}" placeholder="${escAttr(placeholder)}" autocomplete="off" spellcheck="false"></label>
         ${hint ? `<p class="muted small">${esc(hint)}</p>` : ''}
       </div>
       <div class="modal-foot">
         <button type="button" class="ghost" data-act="cancel">取消</button>
         <button type="button" class="primary" data-act="ok">确定</button>
       </div>`,
      { small: true, onClose: () => resolve(null) }
    );
    const input = $('#ask-input', m.modal);
    setTimeout(() => { input.focus(); input.select(); }, 30);
    const ok = () => { const v = input.value; resolve(v); m.close(); };
    $('[data-act="ok"]', m.modal).onclick = ok;
    $('[data-act="cancel"]', m.modal).onclick = () => { resolve(null); m.close(); };
    input.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); ok(); } });
  });
}

function askPasswordOptional(title, note) {
  return new Promise((resolve) => {
    const m = openModal(
      `<div class="modal-head">
         <h2>${esc(title)}</h2>
         <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
       </div>
       <div class="form-stack">
         <p class="muted small">${esc(note)}</p>
         <label class="field">新主密码（可选，至少 8 位）<input type="password" id="ask-pw" autocomplete="new-password"></label>
       </div>
       <div class="modal-foot">
         <button type="button" class="ghost" data-act="cancel">取消</button>
         <button type="button" class="primary" data-act="ok">继续</button>
       </div>`,
      { small: true, onClose: () => resolve(null) }
    );
    const input = $('#ask-pw', m.modal);
    setTimeout(() => input.focus(), 30);
    const ok = () => { const v = input.value; resolve(v); m.close(); };
    $('[data-act="ok"]', m.modal).onclick = ok;
    $('[data-act="cancel"]', m.modal).onclick = () => { resolve(null); m.close(); };
    input.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); ok(); } });
  });
}

function renderQrSvg(text) {
  try {
    if (typeof qrcode !== 'function') return '<div class="error">二维码组件未加载</div>';
    const q = qrcode(0, 'M');
    q.addData(text);
    q.make();
    return q.createSvgTag(4, 2);
  } catch (e) {
    return `<div class="error">${esc(errMsg(e))}</div>`;
  }
}

function qrPayloadId(text) {
  let h = 0x811c9dc5 >>> 0;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h.toString(16).padStart(8, '0');
}

function splitQrFrames(text, size = 600) {
  const s = String(text || '');
  if (s.length <= size) return [s];
  const id = qrPayloadId(s);
  const total = Math.ceil(s.length / size);
  const frames = [];
  for (let i = 0; i < total; i++) {
    frames.push(`twofa-qr:v1:${id}:${i + 1}:${total}:${s.slice(i * size, (i + 1) * size)}`);
  }
  return frames;
}

function parseQrFrame(text) {
  const m = /^twofa-qr:v1:([0-9a-f]{8}):(\d+):(\d+):([\s\S]*)$/.exec(String(text || ''));
  if (!m) return null;
  const index = Number(m[2]);
  const total = Number(m[3]);
  if (!(total >= 2 && total <= 500) || index < 1 || index > total) return null;
  return { id: m[1], index, total, chunk: m[4] };
}

let qrFrameTimer = null;
function stopQrFrameTimer() {
  if (qrFrameTimer) { clearInterval(qrFrameTimer); qrFrameTimer = null; }
}

function renderQrInto(container, text, boxClass = 'qr-box', intervalMs = 1200) {
  stopQrFrameTimer();
  if (!container) return;
  const frames = splitQrFrames(text);
  if (frames.length === 1) {
    container.innerHTML = `<div class="${boxClass}">${renderQrSvg(text)}</div>`;
    return;
  }
  container.innerHTML = `<div class="${boxClass}" data-qr-frame></div><div class="muted small qr-frame-meta" data-qr-frame-meta></div>`;
  const box = container.querySelector('[data-qr-frame]');
  const meta = container.querySelector('[data-qr-frame-meta]');
  let idx = 0;
  const draw = () => {
    if (!document.body.contains(box)) { stopQrFrameTimer(); return; }
    box.innerHTML = renderQrSvg(frames[idx]);
    if (meta) meta.textContent = `多帧动态二维码：第 ${idx + 1} / ${frames.length} 帧（约每 ${(intervalMs / 1000).toFixed(1)} 秒切换；扫码端需连续扫描直到收集完成）`;
  };
  draw();
  qrFrameTimer = setInterval(() => {
    idx = (idx + 1) % frames.length;
    draw();
  }, intervalMs);
}

function showQrModal(title, text) {
  const m = openModal(
    `<div class="modal-head">
       <h2>${esc(title)}</h2>
       <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
     </div>
     <div id="show-qr-slot"></div>
     <div class="code-path qr-uri">${esc(text)}</div>
     <div class="modal-foot">
       <button type="button" class="ghost" data-act="copy">复制链接</button>
       <button type="button" class="primary" data-close>关闭</button>
     </div>`,
    { small: true, onClose: () => stopQrFrameTimer() }
  );
  renderQrInto($('#show-qr-slot', m.modal), text);
  $('[data-act="copy"]', m.modal).onclick = () => invoke('copy_text', { text }).then(() => toast('已复制链接')).catch((e) => toast(errMsg(e)));
}

// ---------------------------------------------------------------------------
// 添加 / 编辑账户
// ---------------------------------------------------------------------------

function selectOptions(values, current, labelFn) {
  const set = new Set(values.map(String));
  if (current !== undefined && current !== null && current !== '') set.add(String(current));
  return Array.from(set)
    .sort((a, b) => {
      const na = Number(a); const nb = Number(b);
      if (!Number.isNaN(na) && !Number.isNaN(nb)) return na - nb;
      return a.localeCompare(b);
    })
    .map((v) => `<option value="${escAttr(v)}"${String(v) === String(current) ? ' selected' : ''}>${esc(labelFn ? labelFn(v) : v)}</option>`)
    .join('');
}

function setSelectValue(sel, value, labelFn, root = document) {
  const el = $(sel, root);
  if (!el) return;
  const v = String(value);
  if (!Array.from(el.options).some((o) => o.value === v)) {
    const opt = document.createElement('option');
    opt.value = v;
    opt.textContent = labelFn ? labelFn(v) : v;
    el.appendChild(opt);
  }
  el.value = v;
}

const ACCOUNT_PRESETS = [
  { id: 'github', label: 'GitHub', issuer: 'GitHub', url: 'https://github.com', otpType: 'totp', algorithm: 'SHA1', digits: '6', period: '30' },
  { id: 'google', label: 'Google', issuer: 'Google', url: 'https://accounts.google.com', otpType: 'totp', algorithm: 'SHA1', digits: '6', period: '30' },
  { id: 'microsoft', label: 'Microsoft', issuer: 'Microsoft', url: 'https://account.microsoft.com', otpType: 'totp', algorithm: 'SHA1', digits: '6', period: '30' },
  { id: 'apple', label: 'Apple', issuer: 'Apple', url: 'https://account.apple.com', otpType: 'totp', algorithm: 'SHA1', digits: '6', period: '30' },
  { id: 'gitlab', label: 'GitLab', issuer: 'GitLab', url: 'https://gitlab.com', otpType: 'totp', algorithm: 'SHA1', digits: '6', period: '30' },
  { id: 'aws', label: 'Amazon AWS', issuer: 'Amazon Web Services', url: 'https://aws.amazon.com', otpType: 'totp', algorithm: 'SHA1', digits: '6', period: '30' },
  { id: 'cloudflare', label: 'Cloudflare', issuer: 'Cloudflare', url: 'https://dash.cloudflare.com', otpType: 'totp', algorithm: 'SHA1', digits: '6', period: '30' },
  { id: 'dropbox', label: 'Dropbox', issuer: 'Dropbox', url: 'https://www.dropbox.com', otpType: 'totp', algorithm: 'SHA1', digits: '6', period: '30' },
  { id: 'bitwarden', label: 'Bitwarden', issuer: 'Bitwarden', url: 'https://vault.bitwarden.com', otpType: 'totp', algorithm: 'SHA1', digits: '6', period: '30' },
  { id: 'facebook', label: 'Facebook', issuer: 'Facebook', url: 'https://www.facebook.com', otpType: 'totp', algorithm: 'SHA1', digits: '6', period: '30' },
  { id: 'steam', label: 'Steam Guard', issuer: 'Steam', url: '', otpType: 'steam', algorithm: 'SHA1', digits: '5', period: '30' },
];

async function openAccountModal(editId = null, initialTab = null) {
  let account = null;
  if (editId) {
    try {
      account = await invoke('get_account', { id: editId });
    } catch (e) {
      toast(errMsg(e));
      return;
    }
  }
  const isEdit = !!account;
  const digits = account ? account.digits : 6;
  const period = account ? account.period : 30;
  const algo = account ? account.algorithm : 'SHA1';
  const otpType = account?.otpType || 'totp';
  let camStream = null;
  let camTimer = null;
  let previewTimer = null;
  const stopCamera = () => {
    if (camTimer) { clearInterval(camTimer); camTimer = null; }
    if (camStream) {
      camStream.getTracks().forEach((t) => t.stop());
      camStream = null;
    }
  };

  const m = openModal(
    `<div class="modal-head">
       <h2>${isEdit ? '编辑账户' : '添加账户'}</h2>
       <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
     </div>
     ${isEdit ? '' : `
     <div class="tabs" id="acct-tabs">
       <button type="button" class="tab is-active" data-tab="clip">剪贴板</button>
       <button type="button" class="tab" data-tab="image">图片文件</button>
       <button type="button" class="tab" data-tab="camera">摄像头</button>
       <button type="button" class="tab" data-tab="batch">批量导入</button>
       <button type="button" class="tab" data-tab="steam">Steam 登录</button>
       <button type="button" class="tab" data-tab="form">手动输入</button>
     </div>
     <div class="tab-panel" data-panel="clip">
       <div class="scan-box">
         ${ICONS.clipboard}
         <strong>读取剪贴板里的二维码</strong>
         <span>在手机上打开要绑定的二维码，按 <b>Win</b> + <b>Shift</b> + <b>S</b> 截图，再点下面的按钮。也可以直接复制 <b>otpauth://</b> 链接或迁移链接。</span>
       </div>
       <button type="button" class="primary wide" id="acct-clip">${ICONS.clipboard} 读取剪贴板</button>
       <div class="muted small" id="scan-status-clip"></div>
     </div>
     <div class="tab-panel hidden" data-panel="image">
       <div class="scan-box">
         ${ICONS.image}
         <strong>从图片文件识别</strong>
         <span>选择一张包含二维码的截图或图片，应用会自动识别；模糊二维码也能重试放大识别。</span>
       </div>
       <button type="button" class="ghost wide" id="acct-img">${ICONS.image} 选择图片…</button>
       <div class="muted small" id="scan-status-image"></div>
     </div>
     <div class="tab-panel hidden" data-panel="camera">
       <div class="camera-box">
         <video id="cam-video" playsinline muted autoplay></video>
       </div>
       <div class="row">
         <button type="button" class="ghost" id="acct-cam-start">${ICONS.camera} 打开摄像头扫码</button>
         <button type="button" class="ghost hidden" id="acct-cam-stop">停止</button>
       </div>
       <p class="muted small">浏览器/WebView 会请求摄像头权限；识别在本机完成，画面不会上传。</p>
       <div class="muted small" id="scan-status-camera"></div>
     </div>
     <div class="tab-panel hidden" data-panel="batch">
       <label class="field">粘贴链接、迁移数据、Aegis / 2FAS / Bitwarden JSON 或 CSV
         <textarea id="batch-text" rows="6" spellcheck="false" placeholder="每行一条 otpauth://totp/... 链接，&#10;或粘贴 otpauth-migration://offline?data=... 迁移链接 / JSON / CSV"></textarea>
       </label>
       <p class="hint">支持一次粘贴多条链接、Google Authenticator 迁移二维码内容、Aegis / 2FAS / Bitwarden JSON，以及 Bitwarden / LastPass / 1Password / 通用 CSV（支持引号、多行字段与逗号 / 分号 / 制表符分隔）；重复账户自动去重，HOTP 与 Steam 也会一并识别。</p>
       <button type="button" class="primary wide" id="batch-parse">解析账户</button>
       <div class="muted small" id="batch-status"></div>
     </div>
     <div class="tab-panel hidden" data-panel="steam">
       <div id="steam-flow"></div>
     </div>
     <div class="tab-panel hidden" data-panel="preview" id="pane-preview">
       <div class="batch-head">
         <strong id="batch-summary">找到 0 个账户</strong>
         <span class="muted small">勾选要导入的条目，可直接修改发行方 / 账户名</span>
       </div>
       <div class="batch-list" id="batch-list"></div>
       <div class="batch-policy-row">
         <label class="field inline-field">遇到重复账户
           <select id="batch-policy">
             <option value="skip">跳过已有</option>
             <option value="overwrite">覆盖已有</option>
             <option value="merge">合并（补充备注/网址/标签）</option>
           </select>
         </label>
       </div>
       <div class="error hidden" id="batch-warnings"></div>
       <div class="modal-foot batch-foot">
         <button type="button" class="ghost" id="batch-back">返回</button>
         <button type="button" class="primary" id="batch-import">导入所选</button>
       </div>
     </div>`}
     <div class="tab-panel${isEdit ? '' : ' hidden'}" data-panel="form" id="pane-form">
       ${isEdit ? '' : '<div class="hidden" id="parsed-banner"><span class="badge">已识别，请确认信息后保存</span></div>'}
       <div class="form-grid">
         ${isEdit ? '' : `<label class="field span-2">常用服务模板（可选）<select id="f-preset"><option value="">自定义 / 不套用模板</option>${ACCOUNT_PRESETS.map((p) => `<option value="${p.id}">${esc(p.label)}</option>`).join('')}</select></label>`}
         <label class="field">发行方<input id="f-issuer" type="text" placeholder="例如 GitHub / 腾讯 / Steam" value="${escAttr(account ? account.issuer : '')}"></label>
         <label class="field">账户名<input id="f-name" type="text" placeholder="例如 you@example.com" value="${escAttr(account ? account.name : '')}"></label>
         <label class="field span-2">密钥（Base32）<input id="f-secret" type="text" placeholder="JBSWY3DPEHPK3PXP" spellcheck="false" autocomplete="off" value="${escAttr(account ? account.secret : '')}"></label>
         <div class="live-preview span-2" id="f-preview-box"><span class="muted small" id="f-preview">输入有效密钥后可预览当前动态码</span></div>
         <details class="adv span-2">
           <summary>高级选项（类型 / 算法 / 位数 / 周期 / 计数器）</summary>
           <div class="adv-grid">
             <label class="field">类型<select id="f-otp-type">${selectOptions(['totp', 'hotp', 'steam'], otpType, (v) => v === 'hotp' ? 'HOTP（计数器）' : v === 'steam' ? 'Steam Guard' : 'TOTP（基于时间）')}</select></label>
             <label class="field">算法<select id="f-algorithm">${selectOptions(['SHA1', 'SHA256', 'SHA512'], algo)}</select></label>
             <label class="field">位数<select id="f-digits">${selectOptions(['5', '6', '7', '8', '9', '10'], String(digits), (v) => v + ' 位')}</select></label>
             <label class="field">周期<select id="f-period">${selectOptions(['30', '60', '15'], String(period), (v) => v + ' 秒')}</select></label>
             <label class="field${otpType === 'hotp' ? '' : ' hidden'}" id="f-counter-wrap">计数器<input id="f-counter" type="number" min="0" step="1" value="${account ? account.counter : 0}"></label>
           </div>
         </details>
         ${isEdit ? '' : `<div class="steam-form-hint hidden span-2" id="steam-form-hint">
           <span>没有密钥？Steam 令牌需要通过 Steam 账号登录后由 Steam 生成。</span>
           <button type="button" class="ghost small-btn" id="steam-goto-tab">用 Steam 账号登录添加</button>
         </div>`}
         <label class="field"><span>网址（可选）</span><input id="f-url" type="text" placeholder="https://example.com" value="${escAttr(account?.url || '')}"></label>
         <label class="field"><span>分组（可选）</span><input id="f-group" type="text" placeholder="工作 / 个人 / 游戏" value="${escAttr(account?.group || '')}"></label>
         <label class="field"><span>标签（逗号分隔，可选）</span><input id="f-tags" type="text" placeholder="重要, 常用" value="${escAttr(account ? (account.tags || []).join(', ') : '')}"></label>
         <label class="field"><span>自定义图标（可选，短文字 / emoji）</span>
           <div class="icon-pick-row">
             <input id="f-icon" type="text" maxlength="8" placeholder="自动" value="${escAttr(account && !account.icon.startsWith('data:') ? account.icon : '')}">
             <input id="f-icon-color" type="color" value="${escAttr(account?.iconColor || '#ff3b5c')}" title="图标颜色">
             <label class="ghost small-btn file-btn">图片<input id="f-icon-file" type="file" accept="image/*" hidden></label>
             <button type="button" class="ghost small-btn" id="f-icon-clear">清除图片</button>
           </div>
         </label>
         <label class="field span-2">备注（可选）<input id="f-note" type="text" placeholder="可选" value="${escAttr(account ? account.note : '')}"></label>
         <label class="field span-2">加密备忘（可选，仅保存在本机加密保险库）<textarea id="f-secure-note" rows="2" maxlength="2000" placeholder="可保存恢复码等敏感信息，随保险库一起加密">${esc(account?.secureNote || '')}</textarea></label>
         <label class="field">时间偏移（秒，-30 ~ 30）<input id="f-offset" type="number" min="-30" max="30" step="1" value="${account?.offsetSecs || 0}"></label>
         <label class="field">密钥轮换提醒（天，0 = 不提醒）<input id="f-rotate" type="number" min="0" max="3650" step="1" value="${account?.rotateDays || 0}"></label>
         <label class="field checkbox-field span-2"><input id="f-pinned" type="checkbox" ${account?.pinned ? 'checked' : ''}> 置顶显示</label>
       </div>
     </div>
     <div class="error hidden" id="acct-error"></div>
     <div class="modal-foot" id="acct-foot">
       <button type="button" class="ghost" data-close>取消</button>
       <button type="button" class="primary" id="acct-save">${isEdit ? '保存修改' : '保存'}</button>
     </div>`,
    { onClose: () => { stopCamera(); stopSteamFlow(true); if (previewTimer) { clearInterval(previewTimer); previewTimer = null; } } }
  );

  const errEl = $('#acct-error', m.modal);
  let batchDrafts = [];
  let previewOrigin = 'batch';
  let customIconData = account?.icon?.startsWith('data:') ? account.icon : '';
  let steamInit = false;
  let steamPollTimer = null;
  let steamStarted = false;
  let steamAccount = '';
  let steamSessionId = 0;
  let steamInterval = 2000;

  const switchTab = (tab) => {
    if (isEdit) return;
    $$('.tab', m.modal).forEach((t) => t.classList.toggle('is-active', t.dataset.tab === tab));
    $$('.tab-panel', m.modal).forEach((p) => p.classList.toggle('hidden', p.dataset.panel !== tab));
    const foot = $('#acct-foot', m.modal);
    if (foot) foot.classList.toggle('hidden', tab === 'preview' || tab === 'steam');
    if (tab === 'steam' && !steamInit) {
      steamInit = true;
      renderSteamLogin();
    }
    if (tab !== 'camera') stopCamera();
  };

  const otpTypeSel = $('#f-otp-type', m.modal);
  if (otpTypeSel) {
    const syncType = () => {
      const t = otpTypeSel.value;
      $('#f-counter-wrap', m.modal)?.classList.toggle('hidden', t !== 'hotp');
      $('#steam-form-hint', m.modal)?.classList.toggle('hidden', t !== 'steam');
      if (t === 'steam') {
        setSelectValue('#f-algorithm', 'SHA1', null, m.modal);
        setSelectValue('#f-digits', '5', (v) => v + ' 位', m.modal);
        setSelectValue('#f-period', '30', (v) => v + ' 秒', m.modal);
      }
    };
    otpTypeSel.addEventListener('change', syncType);
    if (otpType === 'steam') syncType();
  }
  const presetSel = $('#f-preset', m.modal);
  if (presetSel && otpTypeSel) {
    presetSel.addEventListener('change', () => {
      const p = ACCOUNT_PRESETS.find((x) => x.id === presetSel.value);
      if (!p) return;
      const issuerEl = $('#f-issuer', m.modal);
      if (issuerEl) issuerEl.value = p.issuer;
      const urlEl = $('#f-url', m.modal);
      if (urlEl && p.url) urlEl.value = p.url;
      if (otpTypeSel.value !== p.otpType) {
        otpTypeSel.value = p.otpType;
        otpTypeSel.dispatchEvent(new Event('change'));
      }
      if (p.otpType !== 'steam') {
        setSelectValue('#f-algorithm', p.algorithm, null, m.modal);
        setSelectValue('#f-digits', p.digits, (v) => v + ' 位', m.modal);
        setSelectValue('#f-period', p.period, (v) => v + ' 秒', m.modal);
      }
    });
  }
  $('#steam-goto-tab', m.modal)?.addEventListener('click', () => switchTab('steam'));

  function clearSteamTimer() {
    if (steamPollTimer) {
      clearTimeout(steamPollTimer);
      steamPollTimer = null;
    }
  }

  function stopSteamFlow(cancelRemote = true) {
    steamSessionId++;
    clearSteamTimer();
    if (cancelRemote && steamStarted) {
      steamStarted = false;
      invoke('steam_login_cancel').catch(() => {});
    }
  }

  function steamCard(inner) {
    const root = $('#steam-flow', m.modal);
    if (!root) return;
    root.innerHTML = `<div class="steam-card">${inner}</div>`;
  }

  function steamBrand(sub) {
    return `<div class="steam-brand">
      <div class="avatar" style="--brand:#1b2838">ST</div>
      <div><strong>Steam 令牌</strong><span class="muted small">${sub || '通过 Steam 账号登录添加 Steam Guard'}</span></div>
    </div>`;
  }

  function renderSteamLogin(error = '') {
    stopSteamFlow(false);
    steamCard(`
      ${steamBrand('登录后由 Steam 生成令牌并自动保存到本机')}
      <label class="field">Steam 账号名<input id="steam-user" type="text" spellcheck="false" autocomplete="username" placeholder="例如 your_steam_name" value="${escAttr(steamAccount)}"></label>
      <label class="field">Steam 密码<input id="steam-pw" type="password" autocomplete="current-password" placeholder="只发送给 Steam 官方服务器"></label>
      <p class="hint">账号和密码只用于本次登录请求，会直接发送到 Steam 官方接口（api.steampowered.com），不会保存到本机，也不会写入任何日志。若账号绑定了邮箱或手机令牌，下一步会要求输入验证码或确认登录。</p>
      <div class="error${error ? '' : ' hidden'}" id="steam-error">${esc(error)}</div>
      <button type="button" class="primary wide" id="steam-login-btn">登录 Steam</button>
    `);
    const userEl = $('#steam-user', m.modal);
    const pwEl = $('#steam-pw', m.modal);
    $('#steam-login-btn', m.modal).addEventListener('click', () => steamLogin());
    pwEl.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); steamLogin(); } });
    userEl.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); pwEl.focus(); } });
    setTimeout(() => (userEl.value ? pwEl : userEl).focus(), 30);
  }

  async function steamLogin() {
    const userEl = $('#steam-user', m.modal);
    const pwEl = $('#steam-pw', m.modal);
    const btn = $('#steam-login-btn', m.modal);
    const errBox = $('#steam-error', m.modal);
    if (!userEl || !pwEl || !btn) return;
    const user = userEl.value.trim();
    const pw = pwEl.value;
    if (!user) { showErr(errBox, '请填写 Steam 账号名'); userEl.focus(); return; }
    if (!pw) { showErr(errBox, '请填写 Steam 密码'); pwEl.focus(); return; }
    errBox.classList.add('hidden');
    steamAccount = user;
    pwEl.value = '';
    setBusy(btn, true, '正在登录 Steam…');
    const sid = ++steamSessionId;
    try {
      const res = await invoke('steam_login_begin', { accountName: user, password: pw });
      if (sid !== steamSessionId || !m.modal.isConnected) {
        invoke('steam_login_cancel').catch(() => {});
        return;
      }
      steamStarted = true;
      steamAccount = res.accountName || user;
      steamInterval = Math.max(1000, Math.round((Number(res.interval) || 2) * 1000));
      renderSteamConfirmations(res.confirmations || [], sid);
    } catch (e) {
      if (sid === steamSessionId && m.modal.isConnected) renderSteamLogin(errMsg(e));
    }
  }

  function renderSteamConfirmations(list, sid) {
    const options = [];
    const seen = new Set();
    for (const c of list) {
      if (!c || !c.kind || seen.has(c.kind)) continue;
      seen.add(c.kind);
      options.push(c);
    }
    const actionable = options.filter((c) => c.kind !== 'none');
    if (!actionable.length) {
      renderSteamWaiting('正在等待 Steam 完成登录…');
      startSteamPolling(sid);
      return;
    }
    const parts = [];
    for (const c of options) {
      if (c.kind === 'email_code') {
        parts.push(`<div class="steam-method">
          <strong>邮箱验证码</strong>
          <p class="muted small">${esc(c.message ? `Steam 已向 ${c.message} 发送验证码。` : 'Steam 已向该账号的邮箱发送验证码，请查看邮件。')}</p>
          <div class="steam-inline">
            <input id="steam-code-email" class="text-input" type="text" autocomplete="one-time-code" placeholder="输入邮箱验证码" maxlength="12">
            <button type="button" class="primary" id="steam-submit-email">提交</button>
          </div>
        </div>`);
      } else if (c.kind === 'device_code') {
        parts.push(`<div class="steam-method">
          <strong>Steam 令牌验证码</strong>
          <p class="muted small">输入你现有 Steam 令牌（或手机 Steam App）里的 5 位字符。</p>
          <div class="steam-inline">
            <input id="steam-code-device" class="text-input" type="text" autocomplete="one-time-code" placeholder="输入 5 位令牌" maxlength="12">
            <button type="button" class="primary" id="steam-submit-device">提交</button>
          </div>
        </div>`);
      } else if (c.kind === 'device_confirmation') {
        parts.push(`<div class="steam-method">
          <strong>在 Steam 手机令牌上确认</strong>
          <p class="muted small">${esc(c.message || '请打开已登录该账号的 Steam 手机令牌 / Steam 手机 App，确认本次登录。')}</p>
          <button type="button" class="primary wide" id="steam-confirm-device">我已在手机上确认</button>
        </div>`);
      } else if (c.kind === 'email_confirmation') {
        parts.push(`<div class="steam-method">
          <strong>邮箱确认链接</strong>
          <p class="muted small">${esc(c.message ? `Steam 已向 ${c.message} 发送确认邮件。` : 'Steam 已发送确认邮件。')}请打开邮件并点击确认链接。</p>
          <button type="button" class="primary wide" id="steam-confirm-email">我已完成邮箱确认</button>
        </div>`);
      }
    }
    if (!parts.length) {
      renderSteamWaiting('正在等待 Steam 完成登录…');
      startSteamPolling(sid);
      return;
    }
    steamCard(`
      ${steamBrand(`正在登录：${esc(steamAccount)}`)}
      <p class="muted small">Steam 要求完成以下身份确认（任选一种可用的方式）：</p>
      <div class="steam-methods">${parts.join('')}</div>
      <div class="error hidden" id="steam-error"></div>
      <button type="button" class="ghost wide" id="steam-restart">重新开始</button>
    `);
    const onConfirm = () => {
      if (sid !== steamSessionId) return;
      renderSteamWaiting('正在等待 Steam 确认登录…');
      startSteamPolling(sid);
    };
    const subEmail = $('#steam-submit-email', m.modal);
    if (subEmail) {
      const input = $('#steam-code-email', m.modal);
      subEmail.addEventListener('click', () => submitSteamCode('email_code', input, subEmail, sid));
      input.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); submitSteamCode('email_code', input, subEmail, sid); } });
    }
    const subDevice = $('#steam-submit-device', m.modal);
    if (subDevice) {
      const input = $('#steam-code-device', m.modal);
      subDevice.addEventListener('click', () => submitSteamCode('device_code', input, subDevice, sid));
      input.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); submitSteamCode('device_code', input, subDevice, sid); } });
    }
    $('#steam-confirm-device', m.modal)?.addEventListener('click', onConfirm);
    $('#steam-confirm-email', m.modal)?.addEventListener('click', onConfirm);
    $('#steam-restart', m.modal)?.addEventListener('click', () => { stopSteamFlow(true); renderSteamLogin(); });
  }

  async function submitSteamCode(kind, input, btn, sid) {
    if (!input || !btn) return;
    const errBox = $('#steam-error', m.modal);
    const code = input.value.trim();
    if (!code) { showErr(errBox, '请输入验证码'); input.focus(); return; }
    errBox.classList.add('hidden');
    setBusy(btn, true, '验证中…');
    try {
      await invoke('steam_login_submit_code', { guardType: kind, code });
      if (sid !== steamSessionId || !m.modal.isConnected) return;
      renderSteamWaiting('验证码已提交，正在等待 Steam 完成登录…');
      startSteamPolling(sid);
    } catch (e) {
      if (sid === steamSessionId && document.body.contains(errBox)) {
        showErr(errBox, errMsg(e));
        setBusy(btn, false);
      }
    }
  }

  function renderSteamWaiting(text) {
    clearSteamTimer();
    steamCard(`
      ${steamBrand(`正在登录：${esc(steamAccount)}`)}
      <div class="steam-status"><span class="spinner"></span><span>${esc(text)}</span></div>
      <p class="hint">请不要关闭窗口；在手机或邮箱确认后会自动进入下一步。</p>
      <div class="error hidden" id="steam-error"></div>
      <button type="button" class="ghost wide" id="steam-restart">重新开始</button>
    `);
    $('#steam-restart', m.modal)?.addEventListener('click', () => { stopSteamFlow(true); renderSteamLogin(); });
  }

  function startSteamPolling(sid) {
    clearSteamTimer();
    const tick = async () => {
      steamPollTimer = null;
      if (sid !== steamSessionId || !m.modal.isConnected) return;
      let res;
      try {
        res = await invoke('steam_login_poll');
      } catch (e) {
        if (sid === steamSessionId && m.modal.isConnected) renderSteamLogin(errMsg(e));
        return;
      }
      if (sid !== steamSessionId || !m.modal.isConnected) return;
      if (res && res.state === 'await_email_confirm') {
        renderSteamEmailConfirm(res, sid);
      } else if (res && res.state === 'await_finalize') {
        renderSteamFinalize(res, sid);
      } else {
        steamPollTimer = setTimeout(tick, steamInterval);
      }
    };
    steamPollTimer = setTimeout(tick, 300);
  }

  function renderSteamEmailConfirm(res, sid) {
    clearSteamTimer();
    steamCard(`
      ${steamBrand(`正在登录：${esc(steamAccount)}`)}
      <div class="steam-step-icon">✉</div>
      <p class="steam-lead">${esc(res.message || 'Steam 要求先确认邮箱。')}</p>
      <p class="hint">请打开该 Steam 账号绑定的邮箱，找到 Steam 发来的确认邮件并点击其中的确认链接，然后回到这里点击下面的按钮。</p>
      <div class="error hidden" id="steam-error"></div>
      <button type="button" class="primary wide" id="steam-email-done">我已完成邮箱确认</button>
      <button type="button" class="ghost wide" id="steam-restart">重新开始</button>
    `);
    const btn = $('#steam-email-done', m.modal);
    const errBox = $('#steam-error', m.modal);
    btn.addEventListener('click', async () => {
      errBox.classList.add('hidden');
      setBusy(btn, true, '检查中…');
      try {
        const r = await invoke('steam_login_retry_link');
        if (sid !== steamSessionId || !m.modal.isConnected) return;
        if (r && r.state === 'await_email_confirm') {
          renderSteamEmailConfirm(r, sid);
          if (r.message) toast(r.message, 3600);
        } else if (r && r.state === 'await_finalize') {
          renderSteamFinalize(r, sid);
        } else if (r && r.state === 'pending') {
          renderSteamWaiting('正在等待 Steam 完成登录…');
          startSteamPolling(sid);
        } else {
          setBusy(btn, false);
        }
      } catch (e) {
        if (sid === steamSessionId && document.body.contains(errBox)) {
          showErr(errBox, errMsg(e));
          setBusy(btn, false);
        }
      }
    });
    $('#steam-restart', m.modal)?.addEventListener('click', () => { stopSteamFlow(true); renderSteamLogin(); });
  }

  function renderSteamFinalize(res, sid) {
    clearSteamTimer();
    const kindText = res.confirmType === 'email'
      ? 'Steam 已把确认验证码发送到该账号的邮箱，请查看邮件并填写。'
      : res.confirmType === 'sms'
        ? `Steam 已把确认短信发送到手机号 ${res.phoneHint || '（已绑定手机）'}，请填写短信中的验证码。`
        : 'Steam 已发送确认验证码，请填写。';
    steamCard(`
      ${steamBrand(`账号：${esc(res.accountName || steamAccount)}`)}
      <div class="steam-step-icon">🔐</div>
      <p class="steam-lead">最后一步：输入 Steam 确认码</p>
      <p class="muted small">${esc(kindText)}</p>
      <label class="field">Steam 确认验证码<input id="steam-final-code" class="text-input" type="text" autocomplete="one-time-code" placeholder="输入邮件 / 短信里的验证码" maxlength="16"></label>
      <div class="error hidden" id="steam-error"></div>
      <button type="button" class="primary wide" id="steam-final-btn">完成绑定并添加到验证器</button>
      <p class="hint">完成绑定后，Steam 会给出一次性的「撤销代码（R 开头）」，用于以后移除令牌，请务必抄写或离线保存。</p>
      <button type="button" class="ghost wide" id="steam-restart">重新开始</button>
    `);
    const input = $('#steam-final-code', m.modal);
    const btn = $('#steam-final-btn', m.modal);
    const errBox = $('#steam-error', m.modal);
    const doFinalize = async () => {
      const code = input.value.trim();
      if (!code) { showErr(errBox, '请输入 Steam 确认验证码'); input.focus(); return; }
      errBox.classList.add('hidden');
      setBusy(btn, true, '正在完成绑定…');
      try {
        const r = await invoke('steam_link_finalize', { code });
        if (sid !== steamSessionId || !m.modal.isConnected) return;
        steamStarted = false;
        if (r && r.report) await afterMutation(r.report);
        if (sid !== steamSessionId || !m.modal.isConnected) return;
        renderSteamDone(r || {});
      } catch (e) {
        if (sid === steamSessionId && document.body.contains(errBox)) {
          showErr(errBox, errMsg(e));
          setBusy(btn, false);
        }
      }
    };
    btn.addEventListener('click', doFinalize);
    input.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); doFinalize(); } });
    $('#steam-restart', m.modal)?.addEventListener('click', () => { stopSteamFlow(true); renderSteamLogin(); });
    setTimeout(() => input.focus(), 30);
  }

  function renderSteamDone(res) {
    clearSteamTimer();
    steamCard(`
      <div class="steam-step-icon ok">${ICONS.check}</div>
      <p class="steam-lead">Steam 令牌已添加</p>
      <p class="muted small">「${esc(res.accountName || steamAccount)}」已保存到本机保险库，加密备份已同步更新。</p>
      <div class="steam-revoke">
        <span>撤销代码（请立即保存）</span>
        <div class="steam-revoke-row">
          <code id="steam-revoke-code">${esc(res.revocationCode || '')}</code>
          <button type="button" class="ghost small-btn" id="steam-copy-revoke">复制</button>
        </div>
      </div>
      <p class="hint">撤销代码只在绑定时显示这一次，应用不会保存它。以后要移除令牌或在其他设备上恢复时需要用到，请抄写或保存到安全的地方。</p>
      <button type="button" class="primary wide" id="steam-done-btn">完成</button>
    `);
    $('#steam-copy-revoke', m.modal)?.addEventListener('click', async () => {
      try {
        await invoke('copy_text', { text: res.revocationCode || '' });
        toast('已复制撤销代码');
      } catch (e) {
        toast(errMsg(e));
      }
    });
    $('#steam-done-btn', m.modal)?.addEventListener('click', () => {
      m.close();
      toast('Steam 令牌已添加，备份已更新');
    });
  }

  if (!isEdit) {
    $$('.tab', m.modal).forEach((t) => t.addEventListener('click', () => switchTab(t.dataset.tab)));

    const fillDraft = (draft) => {
      $('#f-issuer', m.modal).value = draft.issuer || '';
      $('#f-name', m.modal).value = draft.name || '';
      $('#f-secret', m.modal).value = draft.secret || '';
      setSelectValue('#f-algorithm', draft.algorithm || 'SHA1', null, m.modal);
      setSelectValue('#f-digits', String(draft.digits || 6), (v) => v + ' 位', m.modal);
      setSelectValue('#f-period', String(draft.period || 30), (v) => v + ' 秒', m.modal);
      setSelectValue('#f-otp-type', draft.otpType || 'totp', (v) => v === 'hotp' ? 'HOTP（计数器）' : v === 'steam' ? 'Steam Guard' : 'TOTP（基于时间）', m.modal);
      $('#f-counter', m.modal).value = String(draft.counter || 0);
      $('#f-url', m.modal).value = draft.url || '';
      $('#f-group', m.modal).value = draft.group || '';
      $('#f-note', m.modal).value = draft.note || '';
      if ($('#f-secure-note', m.modal)) $('#f-secure-note', m.modal).value = draft.secureNote || '';
      $('#f-tags', m.modal).value = (draft.tags || []).join(', ');
      $('#f-pinned', m.modal).checked = !!draft.pinned;
      otpTypeSel?.dispatchEvent(new Event('change'));
    };

    const showPreview = (drafts, warnings, origin) => {
      batchDrafts = drafts.map((d) => ({ ...d, _include: true }));
      previewOrigin = origin;
      const renderBatch = () => {
        const included = batchDrafts.filter((d) => d._include).length;
        $('#batch-summary', m.modal).textContent = `找到 ${batchDrafts.length} 个账户 · 已选 ${included} 个`;
        $('#batch-list', m.modal).innerHTML = batchDrafts.map((d, i) => {
          const title = d.issuer || d.name || '未命名';
          const brand = brandFor({ issuer: d.issuer, name: d.name });
          return `<div class="batch-item" data-idx="${i}">
            <input type="checkbox" class="batch-check" ${d._include ? 'checked' : ''}>
            <div class="avatar" style="--brand:${escAttr(brand.color)}">${brand.html}</div>
            <div class="account-block">
              <input class="batch-issuer" value="${escAttr(d.issuer || '')}" placeholder="发行方">
              <input class="batch-name" value="${escAttr(d.name || '')}" placeholder="账户名">
            </div>
            <div class="batch-meta">${esc((d.otpType || 'totp').toUpperCase())} · ${esc(d.algorithm || 'SHA1')} · ${d.digits || 6} 位${d.otpType === 'hotp' ? ` · #${d.counter || 0}` : ` · ${d.period || 30} 秒`}</div>
            <button type="button" class="mini batch-remove" title="排除">${ICONS.close}</button>
          </div>`;
        }).join('');
        $$('.batch-check', m.modal).forEach((cb) => cb.addEventListener('change', () => {
          const idx = Number(cb.closest('.batch-item').dataset.idx);
          batchDrafts[idx]._include = cb.checked;
          renderBatch();
        }));
        $$('.batch-issuer', m.modal).forEach((inp) => inp.addEventListener('input', () => {
          const idx = Number(inp.closest('.batch-item').dataset.idx);
          batchDrafts[idx].issuer = inp.value;
        }));
        $$('.batch-name', m.modal).forEach((inp) => inp.addEventListener('input', () => {
          const idx = Number(inp.closest('.batch-item').dataset.idx);
          batchDrafts[idx].name = inp.value;
        }));
        $$('.batch-remove', m.modal).forEach((btn) => btn.addEventListener('click', () => {
          const idx = Number(btn.closest('.batch-item').dataset.idx);
          batchDrafts[idx]._include = false;
          renderBatch();
        }));
      };
      renderBatch();
      const warnEl = $('#batch-warnings', m.modal);
      if (warnings && warnings.length) {
        warnEl.textContent = warnings.join('\n');
        warnEl.classList.remove('hidden');
      } else {
        warnEl.classList.add('hidden');
      }
      errEl.classList.add('hidden');
      switchTab('preview');
      applyI18n();
    };

    const applyDraft = async (fn, btn, statusSel, origin) => {
      errEl.classList.add('hidden');
      const statusEl = $(statusSel, m.modal);
      if (statusEl) statusEl.textContent = '识别中…';
      setBusy(btn, true, '识别中…');
      try {
        const res = await fn();
        if (!res) {
          if (statusEl) statusEl.textContent = '';
          return;
        }
        const drafts = res.drafts || [];
        if (!drafts.length) {
          showErr(errEl, '没有解析到可导入的账户');
          return;
        }
        if (res.warnings && res.warnings.length) toast(res.warnings[0], 3600);
        if (drafts.length === 1) {
          fillDraft(drafts[0]);
          $('#parsed-banner', m.modal).classList.remove('hidden');
          switchTab('form');
          $('#f-issuer', m.modal).focus();
        } else {
          showPreview(drafts, res.warnings || [], origin);
        }
      } catch (e) {
        showErr(errEl, errMsg(e));
      } finally {
        setBusy(btn, false);
        if (statusEl) statusEl.textContent = '';
      }
    };

    const btnClip = $('#acct-clip', m.modal);
    const btnImg = $('#acct-img', m.modal);
    btnClip.addEventListener('click', () =>
      applyDraft(() => invoke('parse_imports_from_clipboard'), btnClip, '#scan-status-clip', 'clip'));
    btnImg.addEventListener('click', () =>
      applyDraft(() => invoke('parse_imports_from_image_dialog'), btnImg, '#scan-status-image', 'image'));

    // 摄像头扫码
    const video = $('#cam-video', m.modal);
    const camStart = $('#acct-cam-start', m.modal);
    const camStop = $('#acct-cam-stop', m.modal);
    const camStatus = $('#scan-status-camera', m.modal);
    let camCollect = null;
    const stopCamUI = () => {
      stopCamera();
      camCollect = null;
      camStart?.classList.remove('hidden');
      camStop?.classList.add('hidden');
    };
    camStart?.addEventListener('click', async () => {
      errEl.classList.add('hidden');
      if (camStatus) camStatus.textContent = '正在打开摄像头…';
      try {
        if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
          throw new Error('当前环境不支持摄像头访问');
        }
        camStream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: 'environment' }, audio: false });
        video.srcObject = camStream;
        await video.play().catch(() => {});
        camStart.classList.add('hidden');
        camStop.classList.remove('hidden');
        if (camStatus) camStatus.textContent = '对准二维码…';
        const canvas = document.createElement('canvas');
        const ctx = canvas.getContext('2d', { willReadFrequently: true });
        let busy = false;
        camTimer = setInterval(async () => {
          if (busy || !camStream || !video.videoWidth) return;
          busy = true;
          try {
            const w = 480;
            const h = Math.max(1, Math.round(w * video.videoHeight / video.videoWidth));
            canvas.width = w; canvas.height = h;
            ctx.drawImage(video, 0, 0, w, h);
            const img = ctx.getImageData(0, 0, w, h);
            const text = await invoke('decode_qr_frame', { width: w, height: h, rgba: Array.from(img.data) });
            let fullText = text;
            const frame = parseQrFrame(text.trim());
            if (frame) {
              if (!camCollect || camCollect.id !== frame.id || camCollect.total !== frame.total) {
                camCollect = { id: frame.id, total: frame.total, parts: new Array(frame.total).fill(null) };
              }
              camCollect.parts[frame.index - 1] = frame.chunk;
              const got = camCollect.parts.filter((p) => p !== null).length;
              if (got < frame.total) {
                if (camStatus) camStatus.textContent = `多帧二维码：已收集 ${got} / ${frame.total} 帧，请继续对准屏幕…`;
                busy = false;
                return;
              }
              fullText = camCollect.parts.join('');
              camCollect = null;
            }
            stopCamUI();
            if (camStatus) camStatus.textContent = '';
            const clean = fullText.trim();
            if (clean.startsWith('twofa-enc:v1:')) {
              const pw = await askText('解密加密分享', '输入分享者设置的临时密码', '', '临时密码', '', { password: true });
              if (pw === null) { busy = false; return; }
              let uris;
              try {
                uris = await invoke('decrypt_share', { text: clean, password: pw });
              } catch (e) { showErr(errEl, errMsg(e)); busy = false; return; }
              const parsed = await invoke('parse_imports_from_text', { text: uris.join('\n') });
              updateFromCamera(parsed);
            } else {
              const parsed = await invoke('parse_imports_from_text', { text: fullText });
              updateFromCamera(parsed);
            }
          } catch {
            /* 这一帧没有识别到，继续 */
          } finally {
            busy = false;
          }
        }, 450);
      } catch (e) {
        stopCamUI();
        if (camStatus) camStatus.textContent = '';
        showErr(errEl, '无法打开摄像头：' + errMsg(e));
      }
    });
    camStop?.addEventListener('click', () => { stopCamUI(); if (camStatus) camStatus.textContent = ''; });
    const updateFromCamera = (parsed) => {
      const drafts = parsed.drafts || [];
      if (!drafts.length) return;
      if (drafts.length === 1) {
        fillDraft(drafts[0]);
        $('#parsed-banner', m.modal).classList.remove('hidden');
        switchTab('form');
        $('#f-issuer', m.modal).focus();
      } else {
        showPreview(drafts, parsed.warnings || [], 'batch');
      }
    };

    const btnBatch = $('#batch-parse', m.modal);
    btnBatch.addEventListener('click', async () => {
      const text = $('#batch-text', m.modal).value;
      if (!text.trim()) {
        showErr(errEl, '请先粘贴 otpauth:// 链接、迁移数据、JSON、CSV 或 TwoFA 加密分享内容');
        return;
      }
      if (text.trim().startsWith('twofa-enc:v1:')) {
        const pw = await askText('解密加密分享', '输入分享者设置的临时密码', '', '临时密码', '', { password: true });
        if (pw === null) return;
        setBusy(btnBatch, true, '解密中…');
        let uris;
        try {
          uris = await invoke('decrypt_share', { text: text.trim(), password: pw });
        } catch (e) {
          showErr(errEl, errMsg(e));
          setBusy(btnBatch, false);
          return;
        }
        applyDraft(() => invoke('parse_imports_from_text', { text: uris.join('\n') }), btnBatch, '#batch-status', 'batch');
        return;
      }
      applyDraft(() => invoke('parse_imports_from_text', { text }), btnBatch, '#batch-status', 'batch');
    });

    $('#batch-back', m.modal).addEventListener('click', () => switchTab(previewOrigin));
    $('#batch-import', m.modal).addEventListener('click', async () => {
      errEl.classList.add('hidden');
      const chosen = batchDrafts.filter((d) => d._include);
      if (!chosen.length) { showErr(errEl, '请至少勾选一个账户'); return; }
      const btn = $('#batch-import', m.modal);
      const policy = $('#batch-policy', m.modal)?.value || 'skip';
      setBusy(btn, true, '导入中…');
      try {
        const inputs = chosen.map((d) => {
          const { _include, ...rest } = d;
          return rest;
        });
        const res = await invoke('import_accounts_ex', { inputs, policy });
        m.close();
        const parts = [];
        if (res.imported) parts.push(`新增 ${res.imported}`);
        if (res.updated) parts.push(`更新 ${res.updated}`);
        if (res.skipped) parts.push(`跳过 ${res.skipped}`);
        toast(`导入完成：${parts.join('，') || '没有变化'}，备份已更新`);
        await afterMutation(res.report);
      } catch (e) {
        showErr(errEl, errMsg(e));
        setBusy(btn, false);
      }
    });
  }

  // 自定义图标
  const iconFile = $('#f-icon-file', m.modal);
  const iconClear = $('#f-icon-clear', m.modal);
  iconFile?.addEventListener('change', () => {
    const f = iconFile.files && iconFile.files[0];
    if (!f) return;
    if (f.size > 60 * 1024) { showErr(errEl, '图标图片不能超过约 60 KB'); iconFile.value = ''; return; }
    const reader = new FileReader();
    reader.onload = () => {
      customIconData = String(reader.result || '');
      if ($('#f-icon', m.modal)) $('#f-icon', m.modal).value = '';
    };
    reader.readAsDataURL(f);
  });
  iconClear?.addEventListener('click', () => {
    customIconData = '';
    if (iconFile) iconFile.value = '';
  });

  // 实时动态码预览
  const previewEl = $('#f-preview', m.modal);
  let previewSeq = 0;
  const refreshPreview = async () => {
    if (!previewEl || !m.modal.isConnected) return;
    const secret = $('#f-secret', m.modal)?.value.trim() || '';
    if (!secret) {
      previewEl.textContent = '输入有效密钥后可预览当前动态码';
      previewEl.classList.remove('preview-code');
      return;
    }
    const seq = ++previewSeq;
    try {
      const res = await invoke('preview_code', {
        secret,
        algorithm: $('#f-algorithm', m.modal)?.value || 'SHA1',
        digits: Number($('#f-digits', m.modal)?.value) || 6,
        period: Number($('#f-period', m.modal)?.value) || 30,
        otpType: $('#f-otp-type', m.modal)?.value || 'totp',
        counter: Number($('#f-counter', m.modal)?.value) || 0,
        offsetSecs: Number($('#f-offset', m.modal)?.value) || 0,
      });
      if (seq !== previewSeq) return;
      const code = formatCode(res.code, res.digits);
      const meta = res.remaining ? ` · ${res.remaining} 秒后刷新` : ' · HOTP 当前计数';
      previewEl.textContent = `预览：${code}${meta}`;
      previewEl.classList.add('preview-code');
    } catch (e) {
      if (seq !== previewSeq) return;
      previewEl.textContent = '密钥无效：' + errMsg(e);
      previewEl.classList.remove('preview-code');
    }
  };
  ['#f-secret', '#f-algorithm', '#f-digits', '#f-period', '#f-otp-type', '#f-counter', '#f-offset'].forEach((sel) => {
    const el = $(sel, m.modal);
    if (!el) return;
    el.addEventListener('input', refreshPreview);
    el.addEventListener('change', refreshPreview);
  });
  refreshPreview();
  previewTimer = setInterval(refreshPreview, 1000);

  const saveBtn = $('#acct-save', m.modal);
  saveBtn.addEventListener('click', async () => {
    errEl.classList.add('hidden');
    let secretRaw = $('#f-secret', m.modal).value.trim();
    const cleaned = secretRaw.replace(/[\s-]/g, '').toUpperCase().replace(/=+$/, '');
    if (cleaned && !/^[A-Z2-7]+$/.test(cleaned)) {
      const fixed = cleaned.replace(/0/g, 'O').replace(/1/g, 'I').replace(/8/g, 'B').replace(/9/g, 'G');
      if (/^[A-Z2-7]+$/.test(fixed)) {
        const tips = [];
        if (/0/.test(cleaned)) tips.push('0 → O');
        if (/1/.test(cleaned)) tips.push('1 → I');
        if (/8/.test(cleaned)) tips.push('8 → B');
        if (/9/.test(cleaned)) tips.push('9 → G');
        const yes = await confirmDialog({
          title: '修正可能的 OCR 误识别字符',
          bodyHtml: `<p>密钥中含有 Base32 不允许的字符，可能是截图识别或手输混淆。是否按常见规则修正（${esc(tips.join('、'))}）？</p><div class="restore-path">${esc(fixed)}</div>`,
          confirmText: '使用修正后的密钥',
        });
        if (yes) {
          secretRaw = fixed;
          const f = $('#f-secret', m.modal);
          if (f) f.value = fixed;
        }
      }
    }
    const type = $('#f-otp-type', m.modal)?.value || 'totp';
    const tags = ($('#f-tags', m.modal)?.value || '').split(/[,，;；]/).map((s) => s.trim()).filter(Boolean);
    const iconText = $('#f-icon', m.modal)?.value.trim() || '';
    const input = {
      id: isEdit ? account.id : null,
      issuer: $('#f-issuer', m.modal).value.trim(),
      name: $('#f-name', m.modal).value.trim(),
      secret: secretRaw,
      algorithm: $('#f-algorithm', m.modal).value,
      digits: Number($('#f-digits', m.modal).value) || 6,
      period: Number($('#f-period', m.modal).value) || 30,
      note: $('#f-note', m.modal).value.trim(),
      secureNote: $('#f-secure-note', m.modal)?.value.trim() || '',
      offsetSecs: Math.max(-30, Math.min(30, Number($('#f-offset', m.modal)?.value) || 0)),
      rotateDays: Math.max(0, Math.min(3650, Number($('#f-rotate', m.modal)?.value) || 0)),
      otpType: type,
      counter: Number($('#f-counter', m.modal)?.value) || 0,
      url: $('#f-url', m.modal).value.trim(),
      group: $('#f-group', m.modal).value.trim(),
      tags,
      pinned: !!$('#f-pinned', m.modal)?.checked,
      icon: customIconData || iconText,
      iconColor: $('#f-icon-color', m.modal)?.value || '',
    };
    if (!input.secret) {
      showErr(errEl, '请填写密钥（Base32），或先通过二维码 / 链接导入');
      if (!isEdit) switchTab('form');
      return;
    }
    if (!input.issuer && !input.name) {
      showErr(errEl, '请至少填写发行方或账户名');
      if (!isEdit) switchTab('form');
      return;
    }
    setBusy(saveBtn, true, '保存中…');
    try {
      const report = await invoke('save_account', { input });
      m.close();
      toast(isEdit ? '已保存修改，备份已更新' : '已添加，备份已更新');
      await afterMutation(report);
    } catch (e) {
      showErr(errEl, errMsg(e));
      setBusy(saveBtn, false);
    }
  });

  if (isEdit) setTimeout(() => $('#f-issuer', m.modal).focus(), 30);
  else if (initialTab) {
    switchTab(initialTab);
  }
}

async function confirmDelete(item) {
  const label = [item.issuer, item.name].filter(Boolean).join(' · ') || '未命名';
  const ok = await confirmDialog({
    title: '移到回收站',
    bodyHtml: `确定把「<b>${esc(label)}</b>」移到回收站吗？删除会立即同步到所有备份；可在「回收站」里恢复，或彻底清除。`,
    confirmText: '移到回收站',
    danger: true,
  });
  if (!ok) return;
  try {
    const report = await invoke('delete_account', { id: item.id });
    toast('已移到回收站，备份已更新');
    await afterMutation(report);
  } catch (e) {
    toast('删除失败：' + errMsg(e));
  }
}

function openTrashModal() {
  const m = openModal(
    `<div class="modal-head">
       <h2>回收站</h2>
       <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
     </div>
     <div class="modal-body" id="trash-body">加载中…</div>
     <div class="modal-foot">
       <button type="button" class="ghost" id="trash-empty">清空回收站</button>
       <button type="button" class="primary" data-close>关闭</button>
     </div>`,
    { wide: true }
  );
  const render = async () => {
    const list = await invoke('list_trash').catch(() => []);
    const body = $('#trash-body', m.modal);
    if (!list.length) {
      body.innerHTML = '<p class="muted small">回收站是空的。删除账户后会先移到这里，30 天内可恢复。</p>';
      return;
    }
    body.innerHTML = `<div class="trash-list">${list.map((t) => {
      const a = t.account;
      const label = [a.issuer, a.name].filter(Boolean).join(' · ') || '未命名';
      return `<div class="trash-item">
        <div class="account-block"><div class="issuer">${esc(label)}</div><div class="name muted small">删除于 ${esc(formatTime(t.deletedAt))} · ${esc(a.otpType || 'totp')}</div></div>
        <button type="button" class="ghost small-btn" data-restore="${escAttr(a.id)}">恢复</button>
        <button type="button" class="ghost small-btn danger-btn" data-purge="${escAttr(a.id)}">彻底删除</button>
      </div>`;
    }).join('')}</div>`;
    $$('[data-restore]', body).forEach((b) => b.onclick = async () => {
      try {
        const report = await invoke('restore_trash', { id: b.dataset.restore });
        toast('已恢复账户');
        await afterMutation(report);
        render();
      } catch (e) { toast(errMsg(e)); }
    });
    $$('[data-purge]', body).forEach((b) => b.onclick = async () => {
      try {
        const report = await invoke('purge_trash', { id: b.dataset.purge });
        toast('已彻底删除');
        await afterMutation(report);
        render();
      } catch (e) { toast(errMsg(e)); }
    });
  };
  render();
  $('#trash-empty', m.modal).onclick = async () => {
    const ok = await confirmDialog({ title: '清空回收站', bodyHtml: '<p>所有回收站中的账户将被彻底删除，无法恢复。</p>', confirmText: '清空', danger: true });
    if (!ok) return;
    try {
      const report = await invoke('purge_trash', { id: null });
      toast('回收站已清空');
      await afterMutation(report);
      render();
    } catch (e) { toast(errMsg(e)); }
  };
}

function openDuplicatesModal() {
  const groups = state.duplicates || [];
  const m = openModal(
    `<div class="modal-head">
       <h2>重复密钥检测</h2>
       <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
     </div>
     <div class="modal-body">
       ${groups.length ? groups.map((g, i) => `<div class="dup-group">
         <strong>第 ${i + 1} 组（${g.labels.length} 个账户共用同一密钥）</strong>
         <div class="muted small">${g.labels.map((l) => esc(l)).join('、')}</div>
       </div>`).join('') : '<p class="muted small">没有发现共用同一密钥的账户。</p>'}
     </div>
     <div class="modal-foot"><button type="button" class="primary" data-close>知道了</button></div>`,
    { small: true }
  );
  return m;
}

// ---------------------------------------------------------------------------
// 导出（二维码 / 迁移 / 加密子集 / 明文 CSV·JSON）
// ---------------------------------------------------------------------------

async function openExportModal(presetIds = null) {
  const ids = presetIds && presetIds.length
    ? presetIds
    : (state.multiMode && state.checked.size ? [...state.checked] : []);
  const scopeLabel = ids.length ? `已选 ${ids.length} 个账户` : `全部 ${state.codes.length} 个账户`;
  const m = openModal(
    `<div class="modal-head">
       <h2>导出账户</h2>
       <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
     </div>
     <p class="muted small">导出范围：<b>${esc(scopeLabel)}</b>（在列表开启「多选」可只导出勾选的账户）</p>
     <div class="export-grid">
       <button type="button" class="ghost" data-exp="qr-accounts">${ICONS.qr} 每个账户二维码</button>
       <button type="button" class="ghost" data-exp="qr-migration">${ICONS.qr} 聚合迁移二维码</button>
       <button type="button" class="ghost" data-exp="subset">${ICONS.download} 导出加密子集 .2fa</button>
       <button type="button" class="ghost" data-exp="csv">${ICONS.download} 导出明文 CSV</button>
       <button type="button" class="ghost" data-exp="json">${ICONS.download} 导出明文 JSON</button>
       <button type="button" class="ghost" data-exp="share-enc">${ICONS.qr} 加密分享二维码</button>
       <button type="button" class="ghost" data-exp="aegis">${ICONS.download} 导出 Aegis JSON</button>
       <button type="button" class="ghost" data-exp="2fas">${ICONS.download} 导出 2FAS JSON</button>
       <button type="button" class="ghost" data-exp="print-sheet">${ICONS.qr} 打印 A4 二维码迁移单</button>
     </div>
     <div id="export-qr-area" class="export-qr-area"></div>
     <p class="muted small">二维码包含可直接生成验证码的密钥，请勿截图分享给他人。明文 CSV / JSON 需要二次确认，导出后请妥善保管。</p>
     <div class="modal-foot"><button type="button" class="ghost" data-close>关闭</button></div>`,
    { wide: true, onClose: () => stopQrFrameTimer() }
  );
  const area = $('#export-qr-area', m.modal);
  const err = (e) => { area.innerHTML = `<div class="error">${esc(errMsg(e))}</div>`; };
  $$('[data-exp]', m.modal).forEach((btn) => btn.addEventListener('click', async () => {
    const act = btn.dataset.exp;
    stopQrFrameTimer();
    try {
      if (act === 'qr-accounts') {
        const uris = await invoke('get_export_uris', { ids });
        area.innerHTML = `<div class="qr-grid">${uris.map((u, i) => `<div class="qr-card">
          <div class="qr-box">${renderQrSvg(u.uri)}</div>
          <strong>${esc(u.label || '未命名')}</strong>
          <div class="qr-actions">
            <button type="button" class="ghost small-btn" data-copy-uri="${escAttr(u.uri)}">复制链接</button>
            <button type="button" class="ghost small-btn" data-save-qr="${i}">保存 PNG</button>
          </div>
        </div>`).join('')}</div>`;
        $$('[data-copy-uri]', area).forEach((b) => b.onclick = () => invoke('copy_text', { text: b.dataset.copyUri }).then(() => toast('已复制 otpauth 链接')));
        $$('[data-save-qr]', area).forEach((b) => b.onclick = async () => {
          const u = uris[Number(b.dataset.saveQr)];
          try { await saveQrPng(u.uri, (u.label || 'twofa').replace(/[\\/:*?"<>|]+/g, '_') + '.png'); toast('二维码 PNG 已保存'); }
          catch (e) { toast(errMsg(e)); }
        });
      } else if (act === 'print-sheet') {
        await openPrintSheet(ids);
      } else if (act === 'qr-migration') {
        const uri = await invoke('build_migration_qr', { ids });
        if (!uri) { area.innerHTML = '<p class="muted small">没有可生成的账户</p>'; return; }
        area.innerHTML = `<div class="qr-single"><div id="qr-mig-slot"></div>
          <div class="muted small">可在 Google Authenticator「转移账号 → 导入二维码」或其他兼容验证器扫描；内容较长时自动显示多帧动态二维码，请连续扫描；Steam 或非 6/8 位账户请使用每个账户二维码。</div>
          <button type="button" class="ghost small-btn" id="copy-mig">复制迁移链接</button></div>`;
        renderQrInto($('#qr-mig-slot', area), uri);
        $('#copy-mig', area).onclick = () => invoke('copy_text', { text: uri }).then(() => toast('已复制迁移链接'));
      } else if (act === 'subset') {
        const pw = await askPasswordOptional('导出加密子集', '给子集设置一个新主密码（留空则使用当前保险库主密码）。生成的文件仍是 .2fa 加密格式，可用「从备份恢复」导入。');
        if (pw === null) return;
        const path = await invoke('export_subset_dialog', { ids, password: pw || null });
        if (path) toast('已导出加密子集：' + path);
      } else if (act === 'csv' || act === 'json') {
        if (!(await requireSudo('导出明文密钥'))) return;
        const ok = await confirmDialog({
          title: '导出明文数据',
          bodyHtml: `<p>明文 ${act.toUpperCase()} 包含可直接生成验证码的密钥，任何拿到文件的人都能登录你的账号。</p><p>确定继续吗？</p>`,
          confirmText: '继续导出明文',
          danger: true,
        });
        if (!ok) return;
        const path = act === 'csv'
          ? await invoke('export_csv_dialog', { ids, confirm: true })
          : await invoke('export_json_dialog', { ids, confirm: true });
        if (path) toast('已导出明文文件：' + path, 4000);
      } else if (act === 'share-enc') {
        const pw = await askText('加密分享二维码', '设置临时分享密码（至少 6 个字符）', '', '例如 share-2026', '对方在 TwoFA 的导入页粘贴二维码内容并输入此密码即可导入；二维码内容本身用 Argon2id + AES-256-GCM 加密，最多 10 个账户。', { password: true });
        if (pw === null) return;
        const payload = await invoke('encrypt_share', { ids, password: pw });
        area.innerHTML = `<div class="qr-single"><div id="qr-share-slot"></div>
          <div class="muted small">用 TwoFA「添加账户 → 批量导入」扫描 / 粘贴此内容，并输入临时密码即可导入（需 TwoFA 本版本或更新版本）；内容较长时自动显示多帧动态二维码，摄像头扫码会显示已收集帧数，请连续扫描直到收集完成。</div>
          <button type="button" class="ghost small-btn" id="copy-share-enc">复制加密分享内容</button></div>`;
        renderQrInto($('#qr-share-slot', area), payload);
        $('#copy-share-enc', area).onclick = () => invoke('copy_text', { text: payload }).then(() => toast('已复制加密分享内容'));
      } else if (act === 'aegis' || act === '2fas') {
        if (!(await requireSudo('导出明文互操作文件'))) return;
        const ok = await confirmDialog({
          title: '导出明文互操作文件',
          bodyHtml: `<p>导出为 ${act === 'aegis' ? 'Aegis' : '2FAS'} 原生 JSON，文件内是明文密钥，任何拿到文件的人都能登录你的账号。</p><p>确定继续吗？</p>`,
          confirmText: '继续导出',
          danger: true,
        });
        if (!ok) return;
        const path = await invoke('export_interop_dialog', { format: act, ids, confirm: true });
        if (path) toast(`已导出：${path}`, 4000);
      }
    } catch (e) { err(e); }
  }));
}

async function openAccountQr(id) {
  try {
    const uris = await invoke('get_export_uris', { ids: [id] });
    if (!uris.length) return;
    const u = uris[0];
    const m = openModal(
      `<div class="modal-head">
         <h2>账户二维码</h2>
         <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
       </div>
       <div class="qr-box">${renderQrSvg(u.uri)}</div>
       <p class="muted small" style="text-align:center">${esc(u.label)}</p>
       <div class="code-path qr-uri">${esc(u.uri)}</div>
       <div class="modal-foot">
         <button type="button" class="ghost" data-act="copy">复制 otpauth 链接</button>
         <button type="button" class="primary" data-close>关闭</button>
       </div>`,
      { small: true }
    );
    $('[data-act="copy"]', m.modal).onclick = () => invoke('copy_text', { text: u.uri }).then(() => toast('已复制 otpauth 链接'));
  } catch (e) { toast(errMsg(e)); }
}

// ---------------------------------------------------------------------------
// 设置页面（侧栏导航）
// ---------------------------------------------------------------------------

function renderSettingsPages() {
  const st = state.status;
  if (!st) return;
  const backup = $('#page-backup');
  const security = $('#page-security');
  const about = $('#page-about');
  if (!backup || !security || !about) return;
  backup.innerHTML = backupPageHtml(st);
  if (isDecoyActive()) {
    backup.querySelector("#webdav-panel")?.remove();
    backup.querySelector("#s3-panel")?.remove();
  }
  security.innerHTML = securityPageHtml(st);
  about.innerHTML = aboutPageHtml(st);
  bindPageActions();
  applyI18n();
}

function toggleRow(key, title, desc, checked) {
  return `<div class="setting-row">
    <div class="setting-copy"><strong>${esc(title)}</strong>${desc ? `<span class="muted">${esc(desc)}</span>` : ''}</div>
    <label class="switch"><input type="checkbox" data-setting="${key}" ${checked ? 'checked' : ''}><span></span></label>
  </div>`;
}

function numRow(key, title, desc, value, min, max, suffix = '') {
  return `<div class="setting-row">
    <div class="setting-copy"><strong>${esc(title)}</strong>${desc ? `<span class="muted">${esc(desc)}</span>` : ''}</div>
    <div class="num-wrap"><input type="number" class="num-input" data-setting-num="${key}" value="${value}" min="${min}" max="${max}"><span class="muted small">${suffix}</span></div>
  </div>`;
}

function backupPageHtml(st) {
  const cfg = st.config || {};
  const extra = st.extraBackupDirs || [];
  const dirs = extra.length
    ? `<div class="dir-list">${extra.map((d) => `<div class="dir-item"><span class="path">${esc(d)}</span><button type="button" class="mini" data-remove-dir="${escAttr(d)}" title="移除">${ICONS.close}</button></div>`).join('')}</div>`
    : '<p class="muted small">尚未添加。建议选择一个 OneDrive 等云同步目录或移动硬盘，否则电脑损坏时本机备份也会一起丢失。</p>';

  const health = state.backupHealth;
  const healthHtml = !health ? '<p class="muted small">检查中…</p>' : health.map((h) => {
    const ok = h.exists && h.writable;
    return `<div class="health-item ${ok ? '' : 'bad'}">
      <span class="pill-${ok ? 'ok' : 'warn'}"><i class="dot ${ok ? 'ok' : 'warn'}"></i>${ok ? '正常' : '异常'}</span>
      <div class="health-copy">
        <div class="path">${esc(h.path)} ${h.isDefault ? '<span class="badge">默认</span>' : ''}${h.pending ? '<span class="badge warn-badge">待重试</span>' : ''}</div>
        <div class="muted small">latest：${h.latestExists ? `${formatSize(h.latestSize)} · ${formatTime(h.latestAt)}` : '不存在'}${h.isDefault ? ` · 快照 ${h.snapshotCount} 份` : ''}${h.error ? ` · ${esc(h.error)}` : ''}</div>
      </div>
    </div>`;
  }).join('');

  const snaps = state.snapshots;
  const snapHtml = !snaps ? '<p class="muted small">加载中…</p>' : (snaps.length ? snaps.slice(0, 15).map((s) => `<div class="snap-item">
      <div class="snap-copy">
        <strong>${esc(formatTime(s.modified))}</strong>
        <span class="muted small">${esc(s.name)} · ${formatSize(s.size)}</span>
      </div>
      <span class="pill-${s.formatOk ? 'ok' : 'warn'}"><i class="dot ${s.formatOk ? 'ok' : 'warn'}"></i>${s.currentKeyOk ? '可恢复' : s.formatOk ? '旧密码' : '损坏'}</span>
      <button type="button" class="ghost small-btn" data-snap-diff="${escAttr(s.path)}">对比</button>
      <button type="button" class="ghost small-btn" data-snap-restore="${escAttr(s.path)}" data-snap-key="${s.currentKeyOk ? '1' : '0'}">恢复</button>
    </div>`).join('') : '<p class="muted small">还没有历史快照。</p>');

  const checks = state.backupChecks;
  const checkHtml = !checks ? '' : `<div class="check-result">
    <strong>完整性校验结果（${checks.filter((c) => c.formatOk && (st.locked || c.decryptOk)).length} / ${checks.length} 通过）</strong>
    ${checks.slice(0, 30).map((c) => `<div class="check-row ${c.formatOk && (!c.decryptOk && !st.locked && c.error) ? 'bad' : ''}">
      <span class="pill-${c.formatOk && (st.locked || c.decryptOk) ? 'ok' : 'warn'}"><i class="dot ${c.formatOk && (st.locked || c.decryptOk) ? 'ok' : 'warn'}"></i>${c.formatOk ? (c.decryptOk || st.locked ? '有效' : '格式正常') : '损坏'}</span>
      <span class="path">${esc(c.path)}</span>
      <span class="muted small">${formatSize(c.size)}${c.error && st.locked === false ? ` · ${esc(c.error)}` : ''}</span>
    </div>`).join('')}
  </div>`;

  const ext = state.externalBackups;
  const extHtml = !ext ? '<p class="muted small">点击「扫描外部备份」检查备份目录里的其他备份是否更新或可合并。</p>' : (ext.length ? ext.map((e) => `<div class="snap-item">
      <div class="snap-copy">
        <strong>${esc(e.path)}</strong>
        <span class="muted small">${formatTime(e.modified)} · ${e.readable ? `${e.accountCount} 个账户` : '无法用当前主密码解密'}${e.newer ? ' · 比本地更新' : ''}</span>
      </div>
      <button type="button" class="ghost small-btn" data-ext-merge="${escAttr(e.path)}" data-ext-readable="${e.readable ? '1' : '0'}">合并…</button>
    </div>`).join('') : '<p class="muted small">没有发现其他备份文件。</p>');

  const drillDue = !cfg.lastDrillAt || (Date.now() / 1000 - cfg.lastDrillAt) > (cfg.drillIntervalDays || 30) * 86400;
  const webdavInitStatus = cfg.webdavRetryAttempts > 0 && cfg.webdavLastError
    ? `失败 ${cfg.webdavRetryAttempts} 次：${cfg.webdavLastError}${cfg.webdavRetryAt ? ` · 计划 ${formatTime(cfg.webdavRetryAt)} 自动重试` : ''}`
    : (cfg.webdavLastUploadAt ? `上次成功上传：${formatTime(cfg.webdavLastUploadAt)}` : '');
  const s3InitStatus = cfg.s3RetryAttempts > 0 && cfg.s3LastError
    ? `失败 ${cfg.s3RetryAttempts} 次：${cfg.s3LastError}${cfg.s3RetryAt ? ` · 计划 ${formatTime(cfg.s3RetryAt)} 自动重试` : ''}`
    : (cfg.s3LastUploadAt ? `上次成功上传：${formatTime(cfg.s3LastUploadAt)}` : '');

  const warn = (st.locationWarnings || []).length
    ? `<div class="error">⚠ ${st.locationWarnings.map((w) => esc(w)).join('；')}</div>` : '';
  const ageHours = st.lastBackupAt ? (Date.now() / 1000 - st.lastBackupAt) / 3600 : null;
  const freshWarn = ageHours === null
    ? '<div class="error">⚠ 尚未完成首次备份，建议立即点击「立即备份」。</div>'
    : ageHours > 24 ? `<div class="error">⚠ 最近一次备份已过去 ${Math.floor(ageHours)} 小时，建议检查备份目录是否可写。</div>` : '';
  return `
    <div class="page-content">
      <section class="glass-panel">
        <div class="section-head">
          <div><h2>实时备份</h2><p class="muted small">添加、编辑、删除账户后都会立即写入加密备份；失败的备份目录会进入离线重试队列。</p></div>
          <span class="badge">自动</span>
        </div>
        <div class="setting-rows">
          <div class="setting-row">
            <div class="setting-copy"><strong>最近备份</strong><span class="muted">${esc(formatTime(st.lastBackupAt))}${st.backupLastError ? ` · ${esc(st.backupLastError)}` : ''}</span></div>
            <span class="pill-${st.backupLastError ? 'warn' : 'ok'}"><i class="dot ${st.backupLastError ? 'warn' : 'ok'}"></i>${st.backupLastError ? '部分失败' : '正常'}</span>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>备份位置</strong><span class="muted">${1 + extra.length} 处（本机默认 + 额外目录） · 历史快照保留 ${st.keepSnapshots} 份 · 保留 ${cfg.retentionDays || '不限'} 天</span></div>
            <div class="row">
              <button type="button" class="ghost small-btn" data-act="refresh-health">刷新巡检</button>
              <button type="button" class="ghost small-btn" data-act="backup-now">立即备份</button>
            </div>
          </div>
        </div>
        <div class="health-list">${healthHtml}</div>
        ${warn}${freshWarn}
        ${st.pendingBackups?.length ? `<div class="row" style="margin-top:8px"><span class="muted small">待重试目录：${st.pendingBackups.map(esc).join('、')}</span><button type="button" class="ghost small-btn" data-act="backup-now">立即重试全部备份</button></div>` : ''}
        <p class="muted small">时间显示为本地时区（UTC${-new Date().getTimezoneOffset() / 60 >= 0 ? '+' : ''}${-new Date().getTimezoneOffset() / 60}）；备份新鲜度以本机时钟判断。</p>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>备份目录</h2><p class="muted small">备份文件本身用主密码加密，可以安全地放进云盘。${st.pendingBackups?.length ? `有 ${st.pendingBackups.length} 个目录将在下次备份时自动重试。` : ''}</p></div>
        </div>
        <div class="setting-rows">
          <div class="setting-row column">
            <div class="setting-copy"><strong>默认备份目录（本机）</strong></div>
            <div class="code-path">${esc(st.backupDir)}</div>
            <div class="row">
              <button type="button" class="ghost small-btn" data-act="open-default">打开目录</button>
              <button type="button" class="ghost small-btn" data-act="verify">完整性校验</button>
            </div>
          </div>
          <div class="setting-row column">
            <div class="setting-copy"><strong>额外备份目录</strong><span class="muted">云同步盘或移动硬盘，换电脑时靠它恢复</span></div>
            ${dirs}
            <div class="row">
              <button type="button" class="ghost small-btn" data-act="add-dir">＋ 添加备份目录…</button>
              <button type="button" class="ghost small-btn" data-act="scan-external">扫描外部备份</button>
            </div>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>保留天数（按天清理旧快照）</strong><span class="muted">0 表示只按份数保留；修改后下次备份时生效</span></div>
            <div class="num-wrap"><input type="number" class="num-input" data-setting-num="retentionDays" value="${cfg.retentionDays || 0}" min="0" max="3650"><span class="muted small">天</span></div>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>定时自动快照</strong><span class="muted">即使没有改动账户，也按固定间隔自动写入一份本机加密快照（0 = 关闭）</span></div>
            <div class="num-wrap"><input type="number" class="num-input" data-setting-num="autoSnapshotHours" value="${cfg.autoSnapshotHours || 0}" min="0" max="168"><span class="muted small">小时</span></div>
          </div>
          ${toggleRow('syncSettingsWithBackup', '设置随备份一起加密保存', '恢复备份时自动带入便携设置（不含本机路径与令牌）', cfg.syncSettingsWithBackup !== false)}
          ${toggleRow('verifyBackupAfterWrite', '备份写入后自动校验', '每次写备份后读回并尝试解密校验，发现问题立即提示', cfg.verifyBackupAfterWrite !== false)}
          ${toggleRow('gfsRetention', 'GFS 保留策略', '按「最近 / 每日 / 每月」分层保留快照，而不是只保留最近 N 份', cfg.gfsRetention)}
          <div class="setting-row">
            <div class="setting-copy"><strong>快照清理预览</strong><span class="muted">清理前先列出将被删除的快照和占用空间；不勾选不会删除任何文件</span></div>
            <button type="button" class="ghost small-btn" data-act="preview-cleanup">预览可清理快照</button>
          </div>
        </div>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>历史快照与完整性</h2><p class="muted small">每 10 分钟留一份历史快照；恢复前会自动为当前保险库创建 pre-restore 快照。修改主密码时会重新加密全部历史备份。</p></div>
          <button type="button" class="ghost small-btn" data-act="refresh-snaps">刷新</button>
        </div>
        <div class="snap-list">${snapHtml}</div>
        ${checkHtml}
        <div class="setting-row">
          <div class="setting-copy"><strong>恢复演练提醒</strong><span class="muted">上次演练：${cfg.lastDrillAt ? esc(formatTime(cfg.lastDrillAt)) : '从未'} · ${drillDue ? '建议现在做一次恢复演练' : '状态正常'}</span></div>
          <div class="row">
            <div class="num-wrap"><input type="number" class="num-input" data-setting-num="drillIntervalDays" value="${cfg.drillIntervalDays || 30}" min="0" max="365"><span class="muted small">天</span></div>
            <button type="button" class="ghost small-btn" data-act="drill-done">运行恢复演练</button>
          </div>
        </div>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>外部备份检测与合并</h2><p class="muted small">检查云盘 / 移动硬盘里的备份是否比本地更新，可按账户更新时间合并缺失或更新的条目。</p></div>
        </div>
        <div class="snap-list">${extHtml}</div>
      </section>

      <section class="glass-panel" id="webdav-panel">
        <div class="section-head">
          <div><h2>WebDAV 异地加密备份（可选）</h2><p class="muted small">手动把已加密的保险库上传到 WebDAV（坚果云 / Nextcloud 等）。上传的是 .2fa 密文；密码由本机 DPAPI 加密保存，不会显示在页面或日志中。未配置时绝不联网。</p></div>
        </div>
        <div class="form-grid">
          <label class="field span-2">WebDAV 目录 URL<input id="webdav-url" type="text" placeholder="https://dav.jianguoyun.com/dav/TwoFA/" value="${escAttr(cfg.webdavUrl || '')}"></label>
          <label class="field">用户名<input id="webdav-user" type="text" autocomplete="off" value="${escAttr(cfg.webdavUsername || '')}"></label>
          <label class="field">密码 / 应用密码<input id="webdav-pw" type="password" autocomplete="new-password" placeholder="${cfg.webdavPasswordEnc ? '已保存，留空表示不修改' : '尚未设置'}"></label>
        </div>
        ${toggleRow('webdavAutoBackup', '每次保存后自动上传 WebDAV', '仅在上方 WebDAV 地址非空且保险库已解锁时生效；上传的是 .2fa 密文，失败会在面板状态中提示', cfg.webdavAutoBackup)}
        <div class="row" style="margin-top:10px">
          <button type="button" class="ghost small-btn" data-act="webdav-save">保存设置</button>
          <button type="button" class="ghost small-btn" data-act="webdav-test">测试连接</button>
          <button type="button" class="ghost small-btn" data-act="webdav-upload">立即上传加密备份</button>
          <button type="button" class="ghost small-btn" data-act="webdav-restore">从 WebDAV 恢复…</button>
          <button type="button" class="ghost small-btn" data-act="webdav-cleanup">清理远端旧快照…</button>
        </div>
        <div class="muted small" id="webdav-status">${esc(webdavInitStatus)}</div>
      </section>

      <section class="glass-panel" id="s3-panel">
        <div class="section-head">
          <div><h2>S3 兼容对象存储加密备份（可选）</h2><p class="muted small">支持 AWS S3 / Cloudflare R2 / MinIO 等 S3 兼容服务，使用 AWS Signature V4 签名。只上传 .2fa 密文；Secret Key 由本机 DPAPI 加密保存，不会显示在页面或日志中。未配置时绝不联网。</p></div>
        </div>
        <div class="form-grid">
          <label class="field span-2">Endpoint URL<input id="s3-endpoint" type="text" placeholder="https://s3.us-east-1.amazonaws.com 或 http://127.0.0.1:9000" value="${escAttr(cfg.s3Endpoint || '')}"></label>
          <label class="field">Region<input id="s3-region" type="text" placeholder="us-east-1" value="${escAttr(cfg.s3Region || 'us-east-1')}"></label>
          <label class="field">Bucket<input id="s3-bucket" type="text" placeholder="my-twofa-backup" value="${escAttr(cfg.s3Bucket || '')}"></label>
          <label class="field">对象前缀<input id="s3-prefix" type="text" placeholder="twofa/" value="${escAttr(cfg.s3Prefix || 'twofa/')}"></label>
          <label class="field">Access Key<input id="s3-access" type="text" autocomplete="off" value="${escAttr(cfg.s3AccessKey || '')}"></label>
          <label class="field">Secret Key<input id="s3-secret" type="password" autocomplete="new-password" placeholder="${cfg.s3SecretEnc ? '已保存，留空表示不修改' : '尚未设置'}"></label>
        </div>
        ${toggleRow('s3PathStyle', '使用路径寻址（Path Style）', 'MinIO 等自建服务通常需要开启；AWS S3 / R2 可关闭改用虚拟主机寻址', cfg.s3PathStyle !== false)}
        ${toggleRow('s3AutoBackup', '每次保存后自动上传 S3', '仅在 S3 配置完整且保险库已解锁时生效；上传的是 .2fa 密文，失败会在面板状态中提示', cfg.s3AutoBackup)}
        <div class="row" style="margin-top:10px">
          <button type="button" class="ghost small-btn" data-act="s3-save">保存设置</button>
          <button type="button" class="ghost small-btn" data-act="s3-test">测试连接</button>
          <button type="button" class="ghost small-btn" data-act="s3-upload">立即上传加密备份</button>
          <button type="button" class="ghost small-btn" data-act="s3-restore">从 S3 恢复…</button>
          <button type="button" class="ghost small-btn" data-act="s3-cleanup">清理远端旧快照…</button>
        </div>
        <div class="muted small" id="s3-status">${esc(s3InitStatus)}</div>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>导出与恢复</h2><p class="muted small">恢复会覆盖当前保险库（恢复前自动留快照）；导出可把备份文件复制到任意位置。</p></div>
        </div>
        <div class="row">
          <button type="button" class="ghost" data-act="export">导出备份文件…</button>
          <button type="button" class="ghost" data-act="restore">从备份文件恢复…</button>
          <button type="button" class="ghost" data-act="export-accounts">导出账户（二维码 / CSV / JSON）…</button>
        </div>
        <div class="setting-row">
          <div class="setting-copy"><strong>回收站保留天数</strong><span class="muted">删除的账户先进入回收站，超期自动清理</span></div>
          <div class="num-wrap"><input type="number" class="num-input" data-setting-num="trashDays" value="${cfg.trashDays || 30}" min="0" max="3650"><span class="muted small">天</span></div>
        </div>
      </section>
    </div>`;
}

function securityPageHtml(st) {
  const cfg = st.config || {};
  const autoOpts = [
    [60, '1 分钟'], [300, '5 分钟'], [900, '15 分钟'], [1800, '30 分钟'],
    [3600, '1 小时'], [0, '从不（仅关闭/锁屏等事件锁定）'],
  ];
  if (!autoOpts.some(([v]) => v === cfg.autoLockSecs)) autoOpts.push([cfg.autoLockSecs, `${cfg.autoLockSecs} 秒`]);
  autoOpts.sort((a, b) => a[0] - b[0]);
  const clipOpts = [[10, '10 秒'], [30, '30 秒'], [60, '1 分钟'], [120, '2 分钟'], [0, '不自动清除']];
  if (!clipOpts.some(([v]) => v === cfg.clipboardClearSecs)) clipOpts.push([cfg.clipboardClearSecs, `${cfg.clipboardClearSecs} 秒`]);
  clipOpts.sort((a, b) => a[0] - b[0]);
  const hotkeyErr = (st.hotkeyErrors || []).length
    ? `<div class="error">${st.hotkeyErrors.map((e) => esc(e)).join('<br>')}</div>` : '';

  const vaults = st.vaults || [];
  const decoyActive = !!vaults.find((v) => v.active)?.isDecoy;
  const hasDecoy = vaults.some((v) => v.isDecoy);
  const vaultHtml = vaults.map((v) => `<div class="vault-row">
      <div class="snap-copy"><strong>${esc(v.name)}</strong><span class="muted small">${v.exists ? '已创建' : '尚未创建（切换后设置主密码）'}${v.isDecoy ? ' · 诱饵保险库' : ''}${v.active ? ' · 当前' : ''}</span></div>
      ${!v.active ? `<button type="button" class="ghost small-btn" data-vault-switch="${escAttr(v.id)}">切换</button>` : ''}
      <button type="button" class="ghost small-btn" data-vault-rename="${escAttr(v.id)}" data-vault-name="${escAttr(v.name)}">重命名</button>
      ${v.id !== 'default' && !v.active ? `<button type="button" class="ghost small-btn danger-btn" data-vault-delete="${escAttr(v.id)}">删除</button>` : ''}
    </div>`).join('');

  const lan = state.lanInfo;
  const lanUrl = lan ? lan.url : `${cfg.lanHttps ? 'https' : 'http'}://<本机IP>:${cfg.lanPort}`;
  const lanSessions = Array.isArray(state.lanSessions) ? state.lanSessions : [];
  const lanSessionsHtml = !cfg.lanEnabled ? '' : (lanSessions.length
    ? lanSessions.map((s) => `<div class="setting-row">
        <div class="setting-copy"><strong>${esc(s.ip || '局域网设备')} · ${esc(describeUA(s.user_agent))}${s.https ? ' · HTTPS' : ''}</strong><span class="muted" title="${escAttr(s.user_agent || '')}">${esc((s.user_agent || '未知浏览器').slice(0, 90))} · 配对 ${esc(formatTime(s.created_at))} · 有效至 ${esc(formatTime(s.expires_at))}</span></div>
        <button type="button" class="ghost small-btn danger-btn" data-act="lan-kick" data-id="${escAttr(s.id)}">踢出</button>
      </div>`).join('') + `<div class="setting-row">
        <div class="setting-copy"><strong>全部已配对设备</strong><span class="muted">一次性让所有手机 / 浏览器退出局域网看码，需要重新输入配对码</span></div>
        <button type="button" class="ghost small-btn danger-btn" data-act="lan-kick-all">全部踢出</button>
      </div>`
    : `<div class="setting-row">
        <div class="setting-copy"><strong>已配对设备</strong><span class="muted">当前没有已配对设备；手机配对后会显示在这里，可随时单独踢出</span></div>
      </div>`);

  const accent = cfg.accentColor || '#ff3b5c';
  const scale = Number(cfg.uiScale) || 1;

  return `
    <div class="page-content narrow">
      <section class="glass-panel">
        <div class="section-head">
          <div><h2>自动锁定</h2><p class="muted small">无操作、隐藏到托盘、最小化、系统锁屏或睡眠时自动清空内存中的密钥。</p></div>
        </div>
        <div class="form-row-2">
          <label class="field">无操作时限
            <select data-setting-num="autoLockSecs">${autoOpts.map(([v, l]) => `<option value="${v}"${v === cfg.autoLockSecs ? ' selected' : ''}>${l}</option>`).join('')}</select>
          </label>
          <label class="field">保留历史备份份数
            <input type="number" data-setting-num="keepSnapshots" min="1" max="500" value="${st.keepSnapshots}">
          </label>
        </div>
        <div class="setting-rows">
          ${toggleRow('lockOnHide', '窗口隐藏到托盘时锁定', '点击关闭按钮隐藏窗口时立即锁定', cfg.lockOnHide)}
          ${toggleRow('lockOnMinimize', '窗口最小化时锁定', '', cfg.lockOnMinimize)}
          ${toggleRow('lockOnSystemLock', 'Windows 锁屏时锁定', '检测到系统锁屏工作站时锁定', cfg.lockOnSystemLock)}
          ${toggleRow('lockOnSleep', '系统睡眠 / 恢复时锁定', '', cfg.lockOnSleep)}
          ${toggleRow('lockOnExit', '退出前清空密钥与剪贴板', '', cfg.lockOnExit !== false)}
          ${toggleRow('clearClipboardOnLock', '锁定时清空剪贴板', '', cfg.clearClipboardOnLock !== false)}
        </div>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>主密码与解锁</h2><p class="muted small">Argon2id（64 MiB）+ AES-256-GCM；锁定后内存密钥清零并尝试锁定内存页。连续输错会临时锁定。</p></div>
        </div>
        <div class="setting-rows">
          <div class="setting-row">
            <div class="setting-copy"><strong>主密码提示语</strong><span class="muted">经 Windows DPAPI 加密后保存，config.json 不再写明文；仅用于提醒自己</span></div>
            <input type="text" class="text-input" data-setting="passwordHint" value="${escAttr(cfg.passwordHint || '')}" placeholder="例如：大学时用的那句" maxlength="100">
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>连续输错锁定</strong><span class="muted">超过次数后临时拒绝解锁</span></div>
            <div class="row">
              <input type="number" class="num-input" data-setting-num="maxFailedAttempts" value="${cfg.maxFailedAttempts || 5}" min="1" max="20">
              <span class="muted small">次 /</span>
              <input type="number" class="num-input" data-setting-num="failedLockoutSecs" value="${cfg.failedLockoutSecs || 30}" min="1" max="3600">
              <span class="muted small">秒</span>
            </div>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>Windows Hello 解锁</strong><span class="muted">${cfg.helloEnabled ? '已启用（密钥由 Windows DPAPI 保护，换电脑/账户后需主密码）' : '使用 PIN / 指纹 / 人脸解锁，仍需本机 Windows 账户'}</span></div>
            <button type="button" class="ghost small-btn" data-act="${cfg.helloEnabled ? 'hello-disable' : 'hello-enable'}">${cfg.helloEnabled ? '关闭' : '启用'}</button>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>一次性恢复密钥</strong><span class="muted">${st.hasRecovery ? '已生成（修改主密码后会失效，需要重新生成）' : '24 位离线恢复密钥，忘记主密码时可解锁；只显示一次'}</span></div>
            <div class="row">
              <button type="button" class="ghost small-btn" data-act="recovery-card">应急恢复卡</button>
              <button type="button" class="ghost small-btn" data-act="${st.hasRecovery ? 'recovery-regen' : 'recovery-enable'}">${st.hasRecovery ? '重新生成' : '生成'}</button>
            </div>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>恢复密钥分片（Shamir）</strong><span class="muted">把恢复密钥拆成多份交给多人 / 设备保管，集齐门槛份数才能拼回</span></div>
            <div class="row">
              <button type="button" class="ghost small-btn" data-act="shamir-split">拆分</button>
              <button type="button" class="ghost small-btn" data-act="shamir-combine">合并恢复</button>
            </div>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>修改主密码</strong><span class="muted">会用新密码重新加密本地保险库和全部历史备份；恢复密钥会被清除</span></div>
            <button type="button" class="ghost" id="set-change-pw">修改主密码…</button>
          </div>
        </div>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>离线生成器</h2><p class="muted small">在本机生成强密码、恢复码或 Base32 随机密钥，不联网、不保存（除非你主动保存）。</p></div>
        </div>
        <div class="row">
          <button type="button" class="ghost small-btn" data-act="gen-password">生成强密码</button>
          <button type="button" class="ghost small-btn" data-act="gen-recovery">生成恢复码（10 组）</button>
          <button type="button" class="ghost small-btn" data-act="gen-base32">生成 Base32 密钥</button>
        </div>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>剪贴板与隐私</h2><p class="muted small">复制验证码后可在指定时间自动清空，并尽量排除在 Windows 剪贴板历史和云剪贴板之外。</p></div>
        </div>
        <div class="setting-rows">
          <div class="setting-row">
            <div class="setting-copy"><strong>剪贴板自动清空</strong><span class="muted">若期间剪贴板被替换则不会清空</span></div>
            <select data-setting-num="clipboardClearSecs">${clipOpts.map(([v, l]) => `<option value="${v}"${v === cfg.clipboardClearSecs ? ' selected' : ''}>${l}</option>`).join('')}</select>
          </div>
          ${toggleRow('clipboardExcludeHistory', '不写入 Windows 剪贴板历史 / 云剪贴板', '设置 CanIncludeInClipboardHistory 等格式标记', cfg.clipboardExcludeHistory !== false)}
          ${toggleRow('privacyMode', '隐私模式遮住验证码', '鼠标悬停或点击眼睛按钮才显示，离开后重新遮住', cfg.privacyMode)}
          ${toggleRow('expiryGuard', '验证码即将过期时禁止复制', '最后 2 秒内先等待刷新，避免复制出刚失效的码', cfg.expiryGuard !== false)}
          ${toggleRow('preventScreenshots', '防截屏保护', 'Windows 10 2004+ 使用 SetWindowDisplayAffinity 从录屏与截图中隐藏窗口', cfg.preventScreenshots)}
        </div>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>全局快捷键</h2><p class="muted small">应用缩到托盘或后台时也能使用；支持 Ctrl / Alt / Shift / Win 组合，例如 Ctrl+Alt+T。注册失败会在下方提示。</p></div>
        </div>
        <div class="shortcut-list">
          <div class="shortcut-row"><span>呼出 / 聚焦主窗口</span><div class="shortcut-keys"><input type="text" class="hotkey-input" data-setting="hotkeyShow" value="${escAttr(cfg.hotkeyShow || '')}" placeholder="Ctrl+Alt+T" spellcheck="false"></div></div>
          <div class="shortcut-row"><span>立即锁定保险库</span><div class="shortcut-keys"><input type="text" class="hotkey-input" data-setting="hotkeyLock" value="${escAttr(cfg.hotkeyLock || '')}" placeholder="Ctrl+Alt+L" spellcheck="false"></div></div>
          <div class="shortcut-row"><span>全局快速搜索</span><div class="shortcut-keys"><input type="text" class="hotkey-input" data-setting="hotkeySearch" value="${escAttr(cfg.hotkeySearch || '')}" placeholder="Ctrl+Alt+F" spellcheck="false"></div></div>
          <div class="shortcut-row"><span>应用内搜索账户</span><div class="shortcut-keys"><kbd>/</kbd><em>或</em><kbd>Ctrl</kbd><kbd>F</kbd></div></div>
          <div class="shortcut-row"><span>添加账户 / 锁定 / 复制用户名</span><div class="shortcut-keys"><kbd>Ctrl</kbd><kbd>N</kbd><em>·</em><kbd>Ctrl</kbd><kbd>L</kbd><em>·</em><kbd>Ctrl</kbd><kbd>B</kbd></div></div>
          <div class="shortcut-row"><span>选择 / 复制验证码</span><div class="shortcut-keys"><kbd>↑</kbd><kbd>↓</kbd><em>或</em><kbd>Enter</kbd></div></div>
          <div class="shortcut-row"><span>界面缩放</span><div class="shortcut-keys"><kbd>Ctrl</kbd><kbd>+</kbd><em>·</em><kbd>Ctrl</kbd><kbd>-</kbd><em>·</em><kbd>Ctrl</kbd><kbd>0</kbd></div></div>
        </div>
        ${hotkeyErr}
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>开机自启与窗口</h2><p class="muted small">开机自启会写入当前用户注册表 Run 项，以 --start-minimized 启动到托盘。窗口位置与大小会自动记忆。</p></div>
        </div>
        <div class="setting-rows">
          ${toggleRow('autoStart', '开机自启到托盘', '', cfg.autoStart)}
          ${toggleRow('startMinimized', '启动时最小化到托盘', '', cfg.startMinimized)}
          ${toggleRow('alwaysOnTop', '主窗口始终置顶', '', cfg.alwaysOnTop)}
          <div class="setting-row">
            <div class="setting-copy"><strong>迷你悬浮窗</strong><span class="muted">始终置顶的小面板，可从托盘或这里打开</span></div>
            <div class="row">
              <button type="button" class="ghost small-btn" data-act="open-mini">打开迷你窗</button>
              <button type="button" class="ghost small-btn" data-act="reset-window">重置窗口位置</button>
            </div>
          </div>
        </div>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>多保险库</h2><p class="muted small">每个保险库有独立的主密码、备份目录和加密文件；切换后需要重新解锁。</p></div>
          <div class="row">
            ${decoyActive ? '' : `<button type="button" class="ghost small-btn" data-act="vault-create">＋ 新建保险库</button>`}
            ${!decoyActive && !hasDecoy ? `<button type="button" class="ghost small-btn" data-act="decoy-create">＋ 创建诱饵保险库</button>` : ''}
          </div>
        </div>
        ${decoyActive ? '<div class="error">⚠ 当前为诱饵保险库：真实保险库列表与异地备份已隐藏。锁定后输入真实主密码即可返回真实保险库。</div>' : ''}
        <p class="muted small">诱饵保险库使用独立的密码与加密文件；锁定后在解锁界面输入诱饵密码即可进入，输入真实主密码则返回真实保险库。诱饵保险库不会写入额外备份目录，也不会自动上传 WebDAV / S3。</p>
        <div class="vault-list">${vaultHtml}</div>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>审计与诊断</h2><p class="muted small">审计日志只记录操作类型与账户发行方，不记录密钥或动态码。诊断日志写入本地 logs 目录。</p></div>
        </div>
        <div class="setting-rows">
          ${toggleRow('auditEnabled', '启用本地审计日志', '记录解锁、加解密、备份、恢复、导出等操作', cfg.auditEnabled)}
          <div class="setting-row">
            <div class="setting-copy"><strong>审计日志</strong><span class="muted">${st.crashRecovered ? '检测到上次异常退出，可查看日志排查' : '本地 audit.log · SHA256 哈希链防篡改'}</span></div>
            <div class="row">
              <button type="button" class="ghost small-btn" data-act="audit-view">查看</button>
              <button type="button" class="ghost small-btn" data-act="audit-verify">校验链</button>
              <button type="button" class="ghost small-btn" data-act="audit-export">导出</button>
              <button type="button" class="ghost small-btn" data-act="audit-clear">清空</button>
            </div>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>密钥健康检查</strong><span class="muted">检查过短 / 非常规密钥、长期未使用账户与重复密钥</span></div>
            <button type="button" class="ghost small-btn" data-act="health-check">开始体检</button>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>诊断日志</strong><span class="muted">不含敏感信息，可随问题反馈</span></div>
            <div class="row">
              <button type="button" class="ghost small-btn" data-act="logs-view">查看</button>
              <button type="button" class="ghost small-btn" data-act="open-logs">打开目录</button>
            </div>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>系统时间偏差检测</strong><span class="muted">与 time.windows.com 比对，偏差过大会导致 TOTP 验证失败</span></div>
            <button type="button" class="ghost small-btn" data-act="check-time">检测时间</button>
          </div>
        </div>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>Steam 账号工具</h2><p class="muted small">管理已绑定的 Steam 令牌：移除令牌（撤销代码 R#####）、转移已有手机令牌（短信验证码）、批准 Steam 登录（登录二维码里的 s.team 链接）、查看并处理交易确认。所有操作都需要再次用 Steam 账号密码登录确认身份；密码只发送给 Steam 官方接口，不保存。</p></div>
          <button type="button" class="ghost small-btn" data-act="steam-tools">打开 Steam 工具…</button>
        </div>
        <p class="muted small">交易确认使用绑定时加密保存的 identity_secret 与 device_id（随保险库加密）。旧版本添加或手动导入的 Steam 账户缺少这些信息，需要重新通过「Steam 登录」绑定。</p>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>本地 API 与局域网</h2><p class="muted small">默认全部关闭。本地 API 供浏览器扩展自动填充（仅 127.0.0.1 + token）；局域网看码用 6 位配对码在手机浏览器查看验证码或下载加密备份。</p></div>
        </div>
        <div class="setting-rows">
          ${toggleRow('apiEnabled', '启用本地 API（127.0.0.1）', `GET /api/codes?q=… · 端口 ${cfg.apiPort || 17632} · 管理令牌 / 只读令牌`, cfg.apiEnabled)}
          <div class="setting-row">
            <div class="setting-copy"><strong>API 端口</strong><span class="muted">仅监听 127.0.0.1；推荐使用 Authorization: Bearer &lt;令牌&gt;（兼容 X-TwoFA-Token / ?token=）</span></div>
            <div class="row">
              <input type="number" class="num-input" data-setting-num="apiPort" value="${cfg.apiPort || 17632}" min="1024" max="65535">
            </div>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>管理令牌（完全权限）</strong><span class="muted">可读取验证码、锁定保险库、立即备份、查看保险库列表；泄露后请立即重置</span></div>
            <div class="row">
              <button type="button" class="ghost small-btn" data-act="copy-api-token">复制管理令牌</button>
              <button type="button" class="ghost small-btn" data-act="regen-api-token">重置管理令牌</button>
            </div>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>只读令牌（仅动态码 / 状态 / 版本）</strong><span class="muted">适合浏览器扩展与只读脚本；调用 /api/lock、/api/backup-now、/api/vaults 会返回 403 insufficient scope</span></div>
            <div class="row">
              <button type="button" class="ghost small-btn" data-act="copy-api-read-token">复制只读令牌</button>
              <button type="button" class="ghost small-btn" data-act="regen-api-read-token">重置只读令牌</button>
            </div>
          </div>
          ${toggleRow('lanEnabled', '启用局域网看码 / 迁移', `手机打开 ${lanUrl}，输入配对码即可看码；仅限私网来源`, cfg.lanEnabled)}
          ${toggleRow('lanHttps', '局域网上启用 HTTPS（自签名证书）', '证书含本机 IP / localhost SAN，首次访问需在手机浏览器确认继续；启用后配对码与会话加密传输，浏览器 Service Worker 也可用', cfg.lanHttps)}
          ${toggleRow('lanPairConfirm', '局域网新设备配对需要电脑端确认', '开启后手机输入正确配对码后，电脑会弹出确认窗口（约 60 秒内有效）；拒绝、关闭或超时都不会建立会话', cfg.lanPairConfirm)}
          <div class="setting-row">
            <div class="setting-copy"><strong>局域网地址 / 配对码</strong><span class="muted">URL：${esc(lanUrl)} · 配对码：<b>${esc(cfg.lanCode || '未生成')}</b>${lan && lan.https ? ` · HTTPS 指纹：<code>${esc(lan.fingerprint)}</code>` : ''}</span></div>
            <div class="row">
              <input type="number" class="num-input" data-setting-num="lanPort" value="${cfg.lanPort || 17633}" min="1024" max="65535">
              <button type="button" class="ghost small-btn" data-act="copy-lan-url">复制地址</button>
              <button type="button" class="ghost small-btn" data-act="lan-qr">地址二维码</button>
              <button type="button" class="ghost small-btn" data-act="lan-pair-qr">配对二维码</button>
              <button type="button" class="ghost small-btn" data-act="copy-lan-fp">复制证书指纹</button>
              <button type="button" class="ghost small-btn" data-act="export-lan-cert">导出证书…</button>
              <button type="button" class="ghost small-btn" data-act="regen-lan-code">重置配对码</button>
            </div>
          </div>
          ${lanSessionsHtml}
        </div>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>界面与语言</h2><p class="muted small">主题色、背景、界面缩放、减少动画与高对比度；切换语言后界面即时生效。</p></div>
        </div>
        <div class="setting-rows">
          <div class="setting-row">
            <div class="setting-copy"><strong>主题</strong><span class="muted">跟随系统 / 浅色 / 深色</span></div>
            <select data-setting="theme">
              <option value="system"${cfg.theme === 'system' ? ' selected' : ''}>跟随系统</option>
              <option value="light"${cfg.theme === 'light' ? ' selected' : ''}>浅色</option>
              <option value="dark"${cfg.theme === 'dark' ? ' selected' : ''}>深色</option>
            </select>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>主题色</strong><span class="muted">强调色（按钮、选中条、动态码）</span></div>
            <input type="color" class="color-input" data-setting="accentColor" value="${escAttr(/^#[0-9a-fA-F]{6}$/.test(accent) ? accent : '#ff3b5c')}">
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>背景风格</strong><span class="muted">纯色 / 柔和渐变 / 网格；可上传自定义背景图</span></div>
            <div class="row">
              <select data-setting="bgStyle">
                <option value="plain"${(!cfg.bgStyle || cfg.bgStyle === 'plain') ? ' selected' : ''}>纯色</option>
                <option value="soft"${cfg.bgStyle === 'soft' ? ' selected' : ''}>柔和渐变</option>
                <option value="grid"${cfg.bgStyle === 'grid' ? ' selected' : ''}>网格</option>
              </select>
              <label class="ghost small-btn file-btn">背景图<input id="bg-file" type="file" accept="image/*" hidden></label>
              <button type="button" class="ghost small-btn" data-act="clear-bg">清除背景</button>
            </div>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>界面缩放</strong><span class="muted">也可用 Ctrl + / Ctrl - / Ctrl 0 调整</span></div>
            <select data-setting-num="uiScale">
              ${[['0.9', '90%'], ['1', '100%'], ['1.1', '110%'], ['1.25', '125%'], ['1.4', '140%']].map(([v, l]) => `<option value="${v}"${Math.abs(scale - Number(v)) < 0.01 ? ' selected' : ''}>${l}</option>`).join('')}
            </select>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>列表密度</strong><span class="muted">舒适 / 紧凑 / 网格（大屏多列）</span></div>
            <select data-setting="listDensity">
              <option value="comfortable"${(!cfg.listDensity || cfg.listDensity === 'comfortable') ? ' selected' : ''}>舒适</option>
              <option value="compact"${cfg.listDensity === 'compact' ? ' selected' : ''}>紧凑</option>
              <option value="grid"${cfg.listDensity === 'grid' ? ' selected' : ''}>网格</option>
            </select>
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>语言</strong><span class="muted">简体中文 / English</span></div>
            <select data-setting="language">
              <option value="zh"${(cfg.language || 'zh') === 'zh' ? ' selected' : ''}>简体中文</option>
              <option value="en"${cfg.language === 'en' ? ' selected' : ''}>English</option>
            </select>
          </div>
          ${toggleRow('reduceMotion', '减少动画', '关闭过渡与动画效果', cfg.reduceMotion)}
          ${toggleRow('highContrast', '高对比度 / 无障碍', '增强边框与焦点轮廓，便于低视力使用', cfg.highContrast)}
        </div>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>数据安全</h2><p class="muted small">密钥以 Argon2id 派生密钥 + AES-256-GCM 加密后保存在本机；不上传任何密钥或验证码。除启动时向 GitHub 检查更新（可用「跳过这个版本」关闭本次提示）外，只有你主动使用 WebDAV / S3 / Steam 功能时才会联网。恢复密钥和 Windows Hello 数据只保存在本机配置中。当前安装包未做代码签名，更新包会校验 SHA256。</p></div>
        </div>
      </section>

      <section class="glass-panel danger-panel">
        <div class="section-head">
          <div><h2>紧急销毁 / 恐慌模式</h2><p class="muted small">在设备可能被他人控制时，擦除本机保险库、全部备份（含额外备份目录里的 TwoFA 备份）、配置、审计与诊断日志，并清空内存密钥。</p></div>
          <button type="button" class="ghost small-btn danger-btn" data-act="panic-wipe">紧急销毁…</button>
        </div>
        <p class="muted small">此操作不可撤销，务必确认你已经保留了其他地方的加密备份。需要二次确认并手动输入「永久销毁」短语。</p>
      </section>
    </div>`;
}

function aboutPageHtml(st) {
  const cfg = st.config || {};
  const diag = state.diagInfo;
  return `
    <div class="page-content narrow">
      <section class="glass-panel">
        <div class="about-head">
          <div class="logo"><svg viewBox="0 0 24 24"><path d="M4 10v4M8 7v10M12 4v16M16 8v8M20 10v4"/></svg></div>
          <div><h2>TwoFA</h2><p class="muted small">本地 2FA 验证器 · ${esc(st.version || '0.1.0')}</p></div>
          <span class="badge">纯本地</span>
        </div>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>数据位置</h2><p class="muted small">备份与保险库都是同一种加密格式，可以独立恢复。便携模式可用启动参数 <code>--portable</code> 或 <code>--data-dir=&lt;目录&gt;</code>。</p></div>
        </div>
        <div class="setting-rows">
          <div class="setting-row column">
            <div class="setting-copy"><strong>加密保险库</strong></div>
            <div class="code-path">${esc(st.dataDir)}\\${st.vaultId === 'default' ? 'vault.2fa' : `vault-${esc(st.vaultId)}.2fa`}</div>
          </div>
          <div class="setting-row column">
            <div class="setting-copy"><strong>默认备份目录</strong></div>
            <div class="code-path">${esc(st.backupDir)}</div>
          </div>
          <div class="setting-row column">
            <div class="setting-copy"><strong>当前保险库</strong><span class="muted">${esc((st.vaults || []).find((v) => v.active)?.name || '默认保险库')} · 共 ${st.vaults?.length || 1} 个</span></div>
          </div>
        </div>
        ${(st.locationWarnings || []).length ? `<div class="error">⚠ ${st.locationWarnings.map((w) => esc(w)).join('；')}</div>` : ''}
        ${st.lastCrash ? `<div class="error">上次异常退出摘要：${esc(st.lastCrash)}</div>` : ''}
        <div class="row">
          <button type="button" class="ghost" data-act="open-data">打开数据目录</button>
          <button type="button" class="ghost" data-act="open-default">打开备份目录</button>
          <button type="button" class="ghost" data-act="clean-temp">清理临时文件</button>
          <button type="button" class="ghost" data-act="reset-window">重置窗口位置</button>
        </div>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>功能与兼容性</h2><p class="muted small">支持 TOTP（SHA1/256/512、4–10 位、周期 1–300 秒）、HOTP（计数器可推进）、Steam Guard；支持 Google 迁移链接、otpauth 链接、Aegis / 2FAS / Bitwarden JSON、CSV、二维码图片、剪贴板与摄像头扫码。</p></div>
        </div>
        <ul class="about-list">
          <li>二维码导出使用本地 JS 库生成，密钥不会离开本机。</li>
          <li>当前构建主要面向 Windows；已提供 macOS / Linux 的 CI 交叉构建配置与文档，但本机未实测。</li>
          <li>手机伴侣形态为局域网 PWA（手机浏览器添加到主屏幕）；原生移动 App 未包含在此构建中。</li>
          <li>FIDO2 / YubiKey hmac-secret 涉及硬件与 WebAuthn 扩展，本机无设备可验证，暂未启用；设计评估见 docs/fido2-yubikey.md。</li>
          <li>安装包代码签名需要你自己的代码签名证书，已提供 scripts/sign-release.ps1 与文档，当前构建未签名。</li>
        </ul>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>浏览器扩展 / 命令行 / API</h2><p class="muted small">全部默认关闭，在「安全 → 本地 API 与局域网」启用本地 API 后使用（仅 127.0.0.1 + 令牌）。</p></div>
        </div>
        <ul class="about-list">
          <li><b>浏览器扩展（Chrome / Edge）</b>：打开 <code>chrome://extensions</code> 或 <code>edge://extensions</code> → 打开「开发者模式」→「加载已解压的扩展程序」→ 选择项目里的 <code>browser-extension</code> 目录；在扩展选项里填入 API 端口与只读令牌（或管理令牌）即可在登录页自动填充验证码。</li>
          <li><b>命令行</b>：<code>powershell -ExecutionPolicy Bypass -File scripts\\twofa-cli.ps1 -Query GitHub -Copy</code>（支持 <code>-Json</code> 输出、<code>-Query</code> 过滤、<code>-Copy</code> 复制到剪贴板）。</li>
          <li><b>本地 API 接口</b>：<code>GET /api/codes?q=…</code> 返回动态码；<code>GET /api/status</code> 返回锁定状态与账户数；推荐请求头 <code>Authorization: Bearer &lt;令牌&gt;</code>（兼容 <code>X-TwoFA-Token</code> / <code>?token=</code>）。管理令牌拥有全部权限，只读令牌仅允许 <code>/api/codes</code>、<code>/api/status</code>、<code>/api/version</code>，<code>/api/lock</code>、<code>/api/backup-now</code>、<code>/api/vaults</code> 需管理令牌。</li>
          <li><b>局域网 PWA</b>：手机打开局域网地址并配对后，可在浏览器菜单选择「添加到主屏幕」；页面支持手动刷新、点击复制验证码与倒计时进度条。开启「局域网上启用 HTTPS」后配对码与会话加密传输，Service Worker 也可在手机浏览器中生效（自签名证书需按浏览器提示手动信任，可导出证书安装）。</li>
        </ul>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>检查更新</h2><p class="muted small">默认从 GitHub（kaynai1/twofa）的 Releases 检查更新，发现新版本会在启动时弹窗提示下载。更新包会校验 SHA256，来源不是本仓库时可自填更新源覆盖。</p></div>
        </div>
        <div class="setting-rows">
          <div class="setting-row">
            <div class="setting-copy"><strong>更新源地址</strong><span class="muted">留空使用内置 GitHub 源</span></div>
            <input type="text" class="text-input" data-setting="updateUrl" value="${escAttr(cfg.updateUrl || '')}" placeholder="https://github.com/kaynai1/twofa/releases/latest">
          </div>
          <div class="setting-row">
            <div class="setting-copy"><strong>当前版本</strong><span class="muted">${esc(st.version || '0.1.0')}</span></div>
            <button type="button" class="ghost small-btn" data-act="check-update">检查更新</button>
          </div>
        </div>
        <div id="update-result" class="muted small"></div>
      </section>

      <section class="glass-panel">
        <div class="section-head">
          <div><h2>诊断信息</h2><p class="muted small">${diag ? `平台：${esc(diag.runningPlatform)} · 日志目录：${esc(diag.logDir)}${diag.crashRecovered ? ' · 上次异常退出' : ''}` : '加载中…'}</p></div>
        </div>
        <div class="row">
          <button type="button" class="ghost small-btn" data-act="copy-diag">复制诊断信息</button>
          <button type="button" class="ghost small-btn" data-act="open-logs">打开日志目录</button>
          <button type="button" class="ghost small-btn" data-act="logs-view">查看日志</button>
        </div>
      </section>
    </div>`;
}

function bindPageActions() {
  const st = state.status;
  if (!st) return;
  const backup = $('#page-backup');
  const security = $('#page-security');
  const about = $('#page-about');

  $$('[data-act]', backup).forEach((btn) => {
    btn.addEventListener('click', () => handleBackupAction(btn.dataset.act, btn));
  });
  $$('[data-remove-dir]', backup).forEach((btn) => {
    btn.addEventListener('click', async () => {
      try {
        const st2 = await invoke('remove_backup_dir', { path: btn.dataset.removeDir });
        renderStatus(st2);
        toast('已移除该备份目录（不影响已存在的文件）');
      } catch (e) { toast(errMsg(e)); }
    });
  });
  $$('[data-snap-restore]', backup).forEach((btn) => {
    btn.addEventListener('click', () => restoreSnapshotFlow(btn.dataset.snapRestore, btn.dataset.snapKey === '1'));
  });
  $$('[data-snap-diff]', backup).forEach((btn) => {
    btn.addEventListener('click', () => showSnapshotDiff(btn.dataset.snapDiff, btn.dataset.snapKey === '1'));
  });
  $$('[data-ext-merge]', backup).forEach((btn) => {
    btn.addEventListener('click', () => mergeExternalFlow(btn.dataset.extMerge, btn.dataset.extReadable === '1'));
  });

  $('#set-change-pw')?.addEventListener('click', openChangePassword);

  $$('[data-act]', security).forEach((btn) => {
    btn.addEventListener('click', () => handleSecurityAction(btn.dataset.act, btn));
  });
  $$('[data-vault-switch]', security).forEach((btn) => {
    btn.addEventListener('click', () => switchVaultFlow(btn.dataset.vaultSwitch));
  });
  $$('[data-vault-rename]', security).forEach((btn) => {
    btn.addEventListener('click', async () => {
      const name = await askText('重命名保险库', '新的名称', btn.dataset.vaultName || '', '例如 工作 / 个人', '最多 40 字');
      if (name === null) return;
      try {
        const st2 = await invoke('rename_vault', { id: btn.dataset.vaultRename, name });
        renderStatus(st2);
        toast('已重命名');
      } catch (e) { toast(errMsg(e)); }
    });
  });
  $$('[data-vault-delete]', security).forEach((btn) => {
    btn.addEventListener('click', async () => {
      const ok = await confirmDialog({ title: '删除保险库', bodyHtml: '<p>将删除该保险库的本地加密文件和它的备份目录，无法撤销。</p>', confirmText: '删除', danger: true });
      if (!ok) return;
      try {
        const st2 = await invoke('delete_vault', { id: btn.dataset.vaultDelete });
        renderStatus(st2);
        toast('已删除保险库');
      } catch (e) { toast(errMsg(e)); }
    });
  });
  $('#bg-file')?.addEventListener('change', (ev) => {
    const f = ev.target.files && ev.target.files[0];
    if (!f) return;
    if (f.size > 1.5 * 1024 * 1024) { toast('背景图请不要超过 1.5 MB'); ev.target.value = ''; return; }
    const reader = new FileReader();
    reader.onload = () => saveConfig({ customBackground: String(reader.result || '') }, '已设置自定义背景');
    reader.readAsDataURL(f);
  });

  $$('[data-act]', about).forEach((btn) => {
    btn.addEventListener('click', () => handleAboutAction(btn.dataset.act, btn));
  });

  // 通用设置绑定（复选框 / 下拉 / 文本）
  $$('[data-setting]', document).forEach((el) => {
    if (el.dataset.setting === 'accentColor' || el.type === 'color') {
      el.addEventListener('change', () => saveConfig({ [el.dataset.setting]: el.value }, null));
      return;
    }
    const evt = el.tagName === 'SELECT' || el.type === 'checkbox' ? 'change' : 'change';
    el.addEventListener(evt, () => {
      const key = el.dataset.setting;
      const val = el.type === 'checkbox' ? el.checked : el.value;
      saveConfig({ [key]: val }, null);
    });
  });
  $$('[data-setting-num]', document).forEach((el) => {
    el.addEventListener('change', () => {
      const key = el.dataset.settingNum;
      const val = Number(el.value);
      if (Number.isNaN(val)) return;
      saveConfig({ [key]: val }, null);
    });
  });
}

async function saveConfig(patch, msg) {
  try {
    const st = await invoke('update_config', { patch });
    renderStatus(st);
    if (msg) toast(msg);
    if (Object.prototype.hasOwnProperty.call(patch, 'language')) {
      setTimeout(() => location.reload(), 120);
    }
    if (Object.prototype.hasOwnProperty.call(patch, 'lanHttps') || Object.prototype.hasOwnProperty.call(patch, 'lanEnabled') || Object.prototype.hasOwnProperty.call(patch, 'lanPort')) {
      state.lanInfo = await invoke('get_lan_info').catch(() => null);
      if (state.page === 'security') renderSettingsPages();
    }
  } catch (e) {
    toast(errMsg(e), 3600);
    const st = await refreshStatus();
    if (st) renderStatus(st);
  }
}

async function loadBackupData() {
  try {
    const [health, snaps, ext] = await Promise.all([
      invoke('get_backup_health').catch(() => []),
      invoke('list_snapshots').catch(() => []),
      invoke('scan_external').catch(() => []),
    ]);
    state.backupHealth = health;
    state.snapshots = snaps;
    state.externalBackups = ext;
    if (state.page === 'backup') renderSettingsPages();
  } catch { /* ignore */ }
}

async function loadSecurityExtras() {
  if (!state.diagInfo) {
    state.diagInfo = await invoke('get_diag_info').catch(() => null);
  }
  if (state.status?.config?.lanEnabled || state.status?.config?.apiEnabled) {
    state.lanInfo = await invoke('get_lan_info').catch(() => null);
  }
  if (state.status?.config?.lanEnabled) {
    state.lanSessions = await invoke('list_lan_sessions').catch(() => []);
  }
  if (state.page === 'security') renderSettingsPages();
}

async function loadAboutExtras() {
  if (!state.diagInfo) {
    state.diagInfo = await invoke('get_diag_info').catch(() => null);
  }
  if (state.page === 'about') renderSettingsPages();
}

async function handleBackupAction(act, btn) {
  const st = state.status;
  if (!st) return;
  if (act === 'open-default') {
    invoke('open_dir', { path: st.backupDir }).catch((e) => toast(errMsg(e)));
    return;
  }
  if (act === 'backup-now') {
    setBusy(btn, true, '备份中…');
    try {
      const report = await invoke('backup_now');
      await refreshStatus();
      await loadBackupData();
      if (report.warnings && report.warnings.length) toast(`部分备份目录失败：${report.warnings[0]}`, 4200);
      else toast(`已备份到 ${Math.max(1, (report.files || []).length)} 个文件`);
    } catch (e) { toast('备份失败：' + errMsg(e)); }
    finally { setBusy(btn, false); }
    return;
  }
  if (act === 'add-dir') {
    try {
      const dir = await invoke('pick_backup_dir');
      if (!dir) return;
      const st2 = await invoke('add_backup_dir', { path: dir });
      renderStatus(st2);
      await loadBackupData();
      toast('已添加备份目录，并立即同步了一份备份');
    } catch (e) { toast(errMsg(e), 3600); }
    return;
  }
  if (act === 'export') {
    try {
      const path = await invoke('export_backup');
      if (path) toast('已导出备份文件');
    } catch (e) { toast('导出失败：' + errMsg(e)); }
    return;
  }
  if (act === 'restore') { restoreFlow(); return; }
  if (act === 'export-accounts') { openExportModal(null); return; }
  if (act === 'refresh-health' || act === 'refresh-snaps' || act === 'scan-external') {
    await loadBackupData();
    toast('已刷新');
    return;
  }
  if (act === 'verify') {
    setBusy(btn, true, '校验中…');
    try {
      state.backupChecks = await invoke('verify_backups');
      renderSettingsPages();
      const ok = state.backupChecks.filter((c) => c.formatOk && (st.locked || c.decryptOk)).length;
      toast(`校验完成：${ok} / ${state.backupChecks.length} 个备份有效`);
    } catch (e) { toast(errMsg(e)); }
    finally { setBusy(btn, false); }
    return;
  }
  if (act === 'drill-done') {
    setBusy(btn, true, '演练中…');
    try {
      const res = await invoke('restore_drill');
      await refreshStatus();
      await loadBackupData();
      openModal(
        `<div class="modal-head"><h2>恢复演练通过</h2><button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button></div>
         <p class="muted small">${esc(res.message || '最新备份可用当前密钥完整解密')} · ${esc(formatTime(res.at))}</p>
         <div class="restore-path">${esc(res.file || '')}</div>
         <p class="muted small">已实际验证备份内容可解密（${res.accounts} 个账户），无需手动记录演练时间。</p>
         <div class="modal-foot"><button type="button" class="primary" data-close>关闭</button></div>`, { small: true });
      toast('恢复演练通过');
    } catch (e) { toast(errMsg(e), 4200); }
    finally { setBusy(btn, false); }
    return;
  }
  if (act === 'preview-cleanup') {
    try {
      const list = await invoke('preview_snapshot_cleanup');
      const total = list.reduce((sum, x) => sum + (x.size || 0), 0);
      const rows = list.map((x) => `<div class="audit-row"><span class="path">${esc(x.path)}</span><span class="muted small">${formatSize(x.size)}</span></div>`).join('');
      const m = openModal(
        `<div class="modal-head"><h2>快照清理预览</h2><button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button></div>
         <p class="muted small">按当前保留策略将清理 ${list.length} 份旧快照，共 ${formatSize(total)}；最新快照不会受影响。</p>
         <div class="modal-body audit-list">${rows || '<p class="muted small">没有需要清理的快照。</p>'}</div>
         <div class="modal-foot">
           <button type="button" class="ghost" data-close>取消</button>
           <button type="button" class="primary" id="do-cleanup" ${list.length ? '' : 'disabled'}>确认清理</button>
         </div>`, { wide: true });
      const go = $('#do-cleanup', m.modal);
      if (go) go.onclick = async () => {
        setBusy(go, true, '清理中…');
        try {
          const res = await invoke('cleanup_snapshots_now');
          m.close();
          await loadBackupData();
          toast(`已清理 ${res.removed} 份快照，释放 ${formatSize(res.freed)}`);
        } catch (e) { toast(errMsg(e)); setBusy(go, false); }
      };
    } catch (e) { toast(errMsg(e)); }
    return;
  }
  if (act === 'webdav-cleanup' || act === 's3-cleanup') {
    const isS3 = act === 's3-cleanup';
    const statusEl = $(isS3 ? '#s3-status' : '#webdav-status');
    const listCmd = isS3 ? 's3_list_snapshots' : 'webdav_list_snapshots';
    const cleanupCmd = isS3 ? 's3_cleanup_remote' : 'webdav_cleanup_remote';
    const label = isS3 ? 'S3' : 'WebDAV';
    setBusy(btn, true, '读取远端…');
    try {
      let files = [];
      try {
        const res = await invoke(listCmd);
        files = res.files || [];
      } catch (e) {
        toast('列出远端备份失败：' + errMsg(e), 4200);
        return;
      }
      const snaps = files.filter((n) => n !== 'twofa-latest.2fa');
      if (!snaps.length) { toast('远端没有可清理的历史快照'); return; }
      const defaultKeep = Math.min(7, snaps.length);
      const preview = snaps.slice(0, 8).map((n) => `<div class="snap-item"><div class="snap-copy"><strong>${esc(n)}</strong><span class="muted small">加密密文</span></div></div>`).join('') + (snaps.length > 8 ? `<div class="muted small">…等共 ${snaps.length} 份时间戳快照</div>` : '');
      const m = openModal(
        `<div class="modal-head"><h2>清理 ${label} 远端旧快照</h2><button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button></div>
         <p class="muted small">远端共有 ${snaps.length} 份时间戳快照（twofa-latest.2fa 始终保留）。将保留最新 <b id="remote-keep-echo">${defaultKeep}</b> 份，永久删除更早的快照，无法撤销。</p>
         <div class="modal-body snap-list">${preview}</div>
         <div class="form-grid" style="margin-top:10px">
           <label class="field">保留最新快照数量<input id="remote-keep" type="number" min="0" max="500" step="1" value="${defaultKeep}"></label>
         </div>
         <div class="error hidden" id="remote-cleanup-err"></div>
         <div class="modal-foot">
           <button type="button" class="ghost" data-close>取消</button>
           <button type="button" class="primary" id="remote-cleanup-go">确认清理</button>
         </div>`, { wide: true });
      const keepInput = $('#remote-keep', m.modal);
      keepInput?.addEventListener('input', () => {
        const v = Math.max(0, Math.min(500, parseInt(keepInput.value, 10) || 0));
        const echo = $('#remote-keep-echo', m.modal);
        if (echo) echo.textContent = String(v);
      });
      const go = $('#remote-cleanup-go', m.modal);
      if (go) go.onclick = async () => {
        const keep = Math.max(0, Math.min(500, parseInt(keepInput?.value || '0', 10) || 0));
        setBusy(go, true, '清理中…');
        try {
          const res = await invoke(cleanupCmd, { keep });
          m.close();
          const failed = res.failed || [];
          const msg = `已清理 ${(res.removed || []).length} 份 ${label} 远端旧快照` + (failed.length ? `，${failed.length} 份删除失败` : '');
          if (statusEl) statusEl.textContent = msg;
          toast(msg, failed.length ? 4800 : 3000);
        } catch (e) {
          const errEl = $('#remote-cleanup-err', m.modal);
          if (errEl) { errEl.textContent = errMsg(e); errEl.classList.remove('hidden'); }
          toast('清理失败：' + errMsg(e), 4200);
          setBusy(go, false);
        }
      };
    } finally { setBusy(btn, false); }
    return;
  }
  if (act === 's3-restore') {
    const statusEl = $('#s3-status');
    setBusy(btn, true, '读取远端…');
    try {
      let files = [];
      try {
        const res = await invoke('s3_list_snapshots');
        files = res.files || [];
      } catch (e) {
        toast('列出 S3 备份失败，将尝试下载 twofa-latest.2fa：' + errMsg(e), 4200);
      }
      const list = files.length ? files : ['twofa-latest.2fa'];
      const rows = list.map((name) => `<div class="snap-item"><div class="snap-copy"><strong>${esc(name)}</strong><span class="muted small">${name === 'twofa-latest.2fa' ? '最新上传 · 加密密文' : '历史快照 · 加密密文'}</span></div><button type="button" class="ghost small-btn" data-s3-pick="${escAttr(name)}">下载并恢复…</button></div>`).join('');
      const m = openModal(
        `<div class="modal-head"><h2>从 S3 恢复</h2><button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button></div>
         <p class="muted small">远端只保存用主密码加密的 .2fa 文件；下载后先存在本机备份目录的 s3 子目录，再输入备份密码恢复。</p>
         <div class="modal-body snap-list">${rows}</div>
         <div class="modal-foot"><button type="button" class="ghost" data-close>取消</button></div>`, { wide: true });
      $$('[data-s3-pick]', m.modal).forEach((b) => {
        b.onclick = async () => {
          const name = b.dataset.s3Pick;
          setBusy(b, true, '下载中…');
          try {
            const res = await invoke('s3_download_latest', { name });
            m.close();
            if (statusEl) statusEl.textContent = `已下载 ${res.name}（${formatSize(res.size)}）到 ${res.path}`;
            toast(`已下载远端备份（${formatSize(res.size)}），请输入备份密码`, 3200);
            await restoreFlow(res.path);
          } catch (e) {
            if (statusEl) statusEl.textContent = '下载失败：' + errMsg(e);
            toast(errMsg(e), 4200);
            setBusy(b, false);
          }
        };
      });
    } catch (e) { toast(errMsg(e), 4200); }
    finally { setBusy(btn, false); }
    return;
  }
  if (act === 's3-save' || act === 's3-test' || act === 's3-upload') {
    const statusEl = $('#s3-status');
    try {
      const endpoint = $('#s3-endpoint')?.value.trim() || '';
      const region = $('#s3-region')?.value.trim() || 'us-east-1';
      const bucket = $('#s3-bucket')?.value.trim() || '';
      const prefix = $('#s3-prefix')?.value.trim() || '';
      const access = $('#s3-access')?.value.trim() || '';
      const secret = $('#s3-secret')?.value || '';
      const patch = { s3Endpoint: endpoint, s3Region: region, s3Bucket: bucket, s3Prefix: prefix, s3AccessKey: access };
      if (secret) patch.s3SecretKey = secret;
      const st2 = await invoke('update_config', { patch });
      renderStatus(st2);
      const secretInput = $('#s3-secret');
      if (secretInput) secretInput.value = '';
      if (act === 's3-save') { if (statusEl) statusEl.textContent = '设置已保存'; toast('S3 设置已保存'); return; }
      if (act === 's3-test') {
        setBusy(btn, true, '测试中…');
        try {
          const res = await invoke('s3_test');
          if (statusEl) statusEl.textContent = `连接成功：已写入测试对象 ${res.key}`;
          toast('S3 连接测试成功');
        } finally { setBusy(btn, false); }
      } else {
        setBusy(btn, true, '上传中…');
        try {
          const res = await invoke('s3_backup_now');
          if (statusEl) statusEl.textContent = `已上传 ${res.file}（${formatSize(res.size)}）`;
          toast('已上传加密备份到 S3');
        } finally { setBusy(btn, false); }
      }
    } catch (e) {
      if (statusEl) statusEl.textContent = '失败：' + errMsg(e);
      toast(errMsg(e), 4200);
    }
    return;
  }
  if (act === 'webdav-restore') {
    const statusEl = $('#webdav-status');
    setBusy(btn, true, '读取远端…');
    try {
      let files = [];
      try {
        const res = await invoke('webdav_list_snapshots');
        files = res.files || [];
      } catch (e) {
        toast('列出远端备份失败，将尝试下载 twofa-latest.2fa：' + errMsg(e), 4200);
      }
      const list = files.length ? files : ['twofa-latest.2fa'];
      const rows = list.map((name) => `<div class="snap-item"><div class="snap-copy"><strong>${esc(name)}</strong><span class="muted small">${name === 'twofa-latest.2fa' ? '最新上传 · 加密密文' : '历史快照 · 加密密文'}</span></div><button type="button" class="ghost small-btn" data-webdav-pick="${escAttr(name)}">下载并恢复…</button></div>`).join('');
      const m = openModal(
        `<div class="modal-head"><h2>从 WebDAV 恢复</h2><button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button></div>
         <p class="muted small">远端只保存用主密码加密的 .2fa 文件；下载后先存在本机备份目录的 webdav 子目录，再输入备份密码恢复。</p>
         <div class="modal-body snap-list">${rows}</div>
         <div class="modal-foot"><button type="button" class="ghost" data-close>取消</button></div>`, { wide: true });
      $$('[data-webdav-pick]', m.modal).forEach((b) => {
        b.onclick = async () => {
          const name = b.dataset.webdavPick;
          setBusy(b, true, '下载中…');
          try {
            const res = await invoke('webdav_download_latest', { name });
            m.close();
            if (statusEl) statusEl.textContent = `已下载 ${res.name}（${formatSize(res.size)}）到 ${res.path}`;
            toast(`已下载远端备份（${formatSize(res.size)}），请输入备份密码`, 3200);
            await restoreFlow(res.path);
          } catch (e) {
            if (statusEl) statusEl.textContent = '下载失败：' + errMsg(e);
            toast(errMsg(e), 4200);
            setBusy(b, false);
          }
        };
      });
    } catch (e) { toast(errMsg(e), 4200); }
    finally { setBusy(btn, false); }
    return;
  }
  if (act === 'webdav-save' || act === 'webdav-test' || act === 'webdav-upload') {
    const statusEl = $('#webdav-status');
    try {
      if (act === 'webdav-save' || act === 'webdav-test' || act === 'webdav-upload') {
        const url = $('#webdav-url')?.value.trim() || '';
        const user = $('#webdav-user')?.value.trim() || '';
        const pw = $('#webdav-pw')?.value || '';
        const patch = { webdavUrl: url, webdavUsername: user };
        if (pw) patch.webdavPassword = pw;
        if (act !== 'webdav-upload' || pw || url !== (st.config?.webdavUrl || '') || user !== (st.config?.webdavUsername || '')) {
          const st2 = await invoke('update_config', { patch });
          renderStatus(st2);
        }
        const pwInput = $('#webdav-pw');
        if (pwInput) pwInput.value = '';
        if (act === 'webdav-save') { if (statusEl) statusEl.textContent = '设置已保存'; toast('WebDAV 设置已保存'); return; }
      }
      setBusy(btn, true, act === 'webdav-test' ? '测试中…' : '上传中…');
      try {
        if (act === 'webdav-test') {
          await invoke('webdav_test');
          if (statusEl) statusEl.textContent = '连接成功：已成功写入测试文件';
          toast('WebDAV 连接测试成功');
        } else {
          const res = await invoke('webdav_backup_now');
          if (statusEl) statusEl.textContent = `已上传 ${res.file}（${formatSize(res.size)}）`;
          toast('已上传加密备份到 WebDAV');
        }
      } finally { setBusy(btn, false); }
    } catch (e) {
      if (statusEl) statusEl.textContent = '失败：' + errMsg(e);
      toast(errMsg(e), 4200);
    }
    return;
  }
}

async function handleSecurityAction(act, btn) {
  const st = state.status;
  if (!st) return;
  try {
    if (act === 'open-mini') {
      await invoke('open_mini_window');
      return;
    }
    if (act === 'reset-window') {
      await invoke('reset_window_position');
      toast('窗口位置已重置');
      return;
    }
    if (act === 'gen-password' || act === 'gen-recovery' || act === 'gen-base32') {
      const kind = act === 'gen-password' ? 'password' : act === 'gen-recovery' ? 'recovery_codes' : 'base32';
      const length = act === 'gen-password' ? 20 : act === 'gen-recovery' ? 10 : 32;
      const out = await invoke('generate_random_secret', { kind, length });
      const m = openModal(
        `<div class="modal-head"><h2>${kind === 'password' ? '随机强密码' : kind === 'recovery_codes' ? '随机恢复码' : '随机 Base32 密钥'}</h2><button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button></div>
         <pre class="gen-output" id="gen-output">${esc(out)}</pre>
         <p class="muted small">仅在本机生成，关闭后不会保存。请复制到密码管理器或离线保存。</p>
         <div class="modal-foot"><button type="button" class="ghost" id="gen-copy">复制</button><button type="button" class="primary" data-close>关闭</button></div>`, { small: true });
      $('#gen-copy', m.modal).onclick = () => invoke('copy_text', { text: out }).then(() => toast('已复制')).catch((e) => toast(errMsg(e)));
      return;
    }
    if (act === 'hello-enable') {
      setBusy(btn, true, '等待验证…');
      try {
        const st2 = await invoke('enable_hello');
        renderStatus(st2);
        toast('已启用 Windows Hello 解锁');
      } finally { setBusy(btn, false); }
      return;
    }
    if (act === 'hello-disable') {
      const ok = await confirmDialog({ title: '关闭 Windows Hello', bodyHtml: '<p>关闭后只能使用主密码或恢复密钥解锁。</p>', confirmText: '关闭' });
      if (!ok) return;
      const st2 = await invoke('disable_hello');
      renderStatus(st2);
      toast('已关闭 Windows Hello 解锁');
      return;
    }
    if (act === 'recovery-enable' || act === 'recovery-regen') {
      setBusy(btn, true, '生成中…');
      try {
        const res = await invoke('enable_recovery');
        renderStatus(res.status);
        const m = openModal(
          `<div class="modal-head">
             <h2>一次性恢复密钥</h2>
             <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
           </div>
           <p class="muted small">请立刻把下面的 24 位恢复密钥抄写或保存在离线安全位置（例如纸上 / 离线密码管理器）。它<b>只显示这一次</b>，忘记主密码时可用它解锁。修改主密码或恢复备份后该密钥会失效，需要重新生成。</p>
           <div class="recovery-code" id="recovery-code">${esc(res.code)}</div>
           <div class="modal-foot">
             <button type="button" class="ghost" data-act="copy-code">复制恢复密钥</button>
             <button type="button" class="ghost" data-act="recovery-card-live">生成应急恢复卡</button>
             <button type="button" class="primary" data-close>我已保存</button>
           </div>`,
          { small: true }
        );
        $('[data-act="copy-code"]', m.modal).onclick = () => invoke('copy_text', { text: res.code }).then(() => toast('已复制恢复密钥')).catch((e) => toast(errMsg(e)));
        $('[data-act="recovery-card-live"]', m.modal).onclick = () => { m.close(); openRecoveryCard(res.code); };
      } finally { setBusy(btn, false); }
      return;
    }
    if (act === 'recovery-card') {
      openRecoveryCard('');
      return;
    }
    if (act === 'steam-tools') {
      openSteamTools();
      return;
    }
    if (act === 'lan-pair-qr') {
      const info = state.lanInfo || await invoke('get_lan_info');
      state.lanInfo = info;
      openModal(
        `<div class="modal-head">
           <h2>局域网配对二维码</h2>
           <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
         </div>
         <div class="qr-box">${renderQrSvg(info.url)}</div>
         <p class="muted small" style="text-align:center">手机扫码打开 ${esc(info.url)}，输入下方 6 位配对码</p>
         <div class="recovery-code">${esc(info.code || '未生成')}</div>
         <p class="muted small">手机浏览器中可「添加到主屏幕」当作 PWA 使用（局域网使用 HTTP 时，部分浏览器只添加为快捷方式；验证码功能不受影响）。</p>
         <div class="modal-foot"><button type="button" class="primary" data-close>关闭</button></div>`,
        { small: true }
      );
      return;
    }
    if (act === 'audit-verify') {
      const res = await invoke('verify_audit_chain');
      openModal(
        `<div class="modal-head">
           <h2>审计日志哈希链校验</h2>
           <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
         </div>
         <p><span class="pill-${res.ok ? 'ok' : 'warn'}"><i class="dot ${res.ok ? 'ok' : 'warn'}"></i>${res.ok ? '完整' : '发现异常'}</span></p>
         <p class="muted small">共 ${res.entries} 条记录${res.ok ? '，未发现被删除、插入或改写。' : `；第 ${res.brokenAt} 条异常：${esc(res.message)}`}</p>
         <div class="modal-foot"><button type="button" class="primary" data-close>关闭</button></div>`,
        { small: true }
      );
      return;
    }
    if (act === 'audit-export') {
      const path = await invoke('export_audit_dialog');
      if (path) toast('已导出审计日志：' + path, 4000);
      return;
    }
    if (act === 'health-check') {
      setBusy(btn, true, '体检中…');
      try {
        const r = await invoke('health_check');
        const sev = { warn: '需注意', info: '提示' };
        const rows = r.issues.map((it) => `<div class="audit-row"><span class="pill-${it.severity === 'warn' ? 'warn' : 'ok'}"><i class="dot ${it.severity === 'warn' ? 'warn' : 'ok'}"></i>${sev[it.severity] || it.severity}</span><strong>${esc(it.label)}</strong><span class="muted small">${esc(it.message)}</span></div>`).join('');
        const dup = r.duplicateGroups.length ? `<p class="muted small">另有 ${r.duplicateGroups.length} 组账户共用同一个密钥，可在列表顶部横幅查看。</p>` : '';
        openModal(
          `<div class="modal-head">
             <h2>密钥健康检查</h2>
             <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
           </div>
           <p class="muted small">已检查 ${r.accounts} 个账户，发现 ${r.issues.length} 条提示。</p>
           <div class="modal-body audit-list">${rows || '<p class="muted small">未发现问题，所有账户看起来都很健康。</p>'}</div>
           ${dup}
           <div class="modal-foot"><button type="button" class="primary" data-close>关闭</button></div>`,
          { wide: true }
        );
      } finally { setBusy(btn, false); }
      return;
    }
    if (act === 'shamir-split') {
      const secret = await askText('拆分恢复密钥', '要拆分的恢复密钥 / 秘密文本', '', '例如 24 位恢复密钥', '分片使用 GF(256) Shamir 秘密分享；请把分片分别交给不同的人或设备。');
      if (secret === null || !secret.trim()) return;
      const t = await askText('拆分恢复密钥', '门槛份数（至少几份才能拼回）', '3', '例如 3', '至少 2 份，且不能超过总分片数。');
      if (t === null) return;
      const n = await askText('拆分恢复密钥', '总分片数', '5', '例如 5', '最多 255 份。');
      if (n === null) return;
      const parts = await invoke('shamir_split', { secret: secret.trim(), threshold: Number(t), shares: Number(n) });
      const m = openModal(
        `<div class="modal-head">
           <h2>恢复密钥分片</h2>
           <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
         </div>
         <p class="muted small">共 ${parts.length} 份，任意 ${esc(String(t))} 份可恢复。请分别离线保存，不要把它们放在同一处。</p>
         <div class="share-grid">${parts.map((p, i) => `<div class="share-card">
             <div class="share-head"><span class="share-no">分片 #${i + 1}</span><span class="share-th">门槛 ${esc(String(t))} / 共 ${parts.length} 份</span></div>
             <code class="share-code">${esc(p)}</code>
             <div class="share-foot"><span class="muted small">任一 ${esc(String(t))} 份可拼回；请离线单独保管</span><button type="button" class="ghost small-btn" data-copy-share="${escAttr(p)}">复制</button></div>
           </div>`).join('')}</div>
         <div class="modal-foot">
           <button type="button" class="ghost" id="shamir-print">打印分片卡片…</button>
           <button type="button" class="primary" data-close>我已保存</button>
         </div>`,
        { wide: true }
      );
      $$('[data-copy-share]', m.modal).forEach((b) => { b.onclick = () => invoke('copy_text', { text: b.dataset.copyShare }).then(() => toast('已复制分片')).catch((e) => toast(errMsg(e))); });
      $('#shamir-print', m.modal).onclick = () => printInPage(`<div class="share-grid">${parts.map((p, i) => `<div class="share-card"><div class="share-head"><span class="share-no">TwoFA 恢复密钥分片 #${i + 1}</span><span class="share-th">门槛 ${esc(String(t))} / 共 ${parts.length} 份</span></div><code class="share-code">${esc(p)}</code><div class="share-foot"><span class="muted small">任一 ${esc(String(t))} 份可拼回；请离线单独保管</span></div></div>`).join('')}</div>`);
      return;
    }
    if (act === 'shamir-combine') {
      const m = openModal(
        `<div class="modal-head">
           <h2>合并恢复密钥分片</h2>
           <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
         </div>
         <p class="muted small">每行粘贴一个分片（TFS1-…），至少达到门槛份数。</p>
         <textarea id="shamir-input" class="text-input" rows="6" placeholder="TFS1-1-3-...&#10;TFS1-2-3-...&#10;TFS1-5-3-..."></textarea>
         <div class="error hidden" id="shamir-err"></div>
         <div class="modal-foot">
           <button type="button" class="ghost" data-close>取消</button>
           <button type="button" class="primary" id="shamir-do">合并恢复</button>
         </div>`,
        { wide: true }
      );
      const btn2 = $('#shamir-do', m.modal);
      btn2.onclick = async () => {
        const errBox = $('#shamir-err', m.modal);
        errBox.classList.add('hidden');
        const shares = $('#shamir-input', m.modal).value.split(/\n+/).map((x) => x.trim()).filter(Boolean);
        setBusy(btn2, true, '恢复中…');
        try {
          const secret = await invoke('shamir_combine', { shares });
          m.close();
          openModal(
            `<div class="modal-head">
               <h2>分片恢复结果</h2>
               <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
             </div>
             <p class="muted small">拼接出的秘密：</p>
             <div class="recovery-code">${esc(secret)}</div>
             <div class="modal-foot">
               <button type="button" class="ghost" id="shamir-copy">复制</button>
               <button type="button" class="primary" data-close>关闭</button>
             </div>`,
            { small: true }
          );
          $('#shamir-copy')?.addEventListener('click', () => invoke('copy_text', { text: secret }).then(() => toast('已复制')).catch((e) => toast(errMsg(e))));
        } catch (e) {
          showErr(errBox, errMsg(e));
          setBusy(btn2, false);
        }
      };
      return;
    }
    if (act === 'panic-wipe') {
      if (!(await requireSudo('紧急销毁所有数据'))) return;
      const ok = await confirmDialog({
        title: '紧急销毁所有数据',
        bodyHtml: '<p><b>将会永久擦除：</b>本地保险库文件、全部备份目录里的 TwoFA 备份、配置、恢复密钥、Windows Hello 数据、审计与诊断日志。</p><p>此操作<b>无法撤销</b>，也无法再恢复本机数据。请确认你已在其他设备保留了加密备份。</p>',
        confirmText: '我了解风险，继续',
        danger: true,
      });
      if (!ok) return;
      const phrase = await askText('最后确认', '请输入「永久销毁」以继续', '', '永久销毁', '输入不匹配时不会执行任何销毁操作。');
      if (phrase === null) return;
      const st2 = await invoke('panic_wipe', { phrase });
      renderStatus(st2);
      toast('已销毁本地数据');
      state.page = 'codes';
      showSetup();
      return;
    }
    if (act === 'copy-api-token') {
      if (!st.config.apiToken) { toast('令牌尚未生成，请先启用本地 API'); return; }
      await invoke('copy_text', { text: st.config.apiToken });
      toast('已复制 API 令牌');
      return;
    }
    if (act === 'copy-api-read-token') {
      if (!st.config.apiReadToken) { toast('只读令牌尚未生成，请先启用本地 API'); return; }
      await invoke('copy_text', { text: st.config.apiReadToken });
      toast('已复制只读令牌');
      return;
    }
    if (act === 'regen-api-token') {
      const st2 = await invoke('regenerate_api_token');
      renderStatus(st2);
      toast('管理令牌已重置，旧令牌立即失效');
      return;
    }
    if (act === 'regen-api-read-token') {
      const st2 = await invoke('regenerate_api_read_token');
      renderStatus(st2);
      toast('只读令牌已重置，旧令牌立即失效');
      return;
    }
    if (act === 'copy-lan-url') {
      const info = state.lanInfo || await invoke('get_lan_info');
      state.lanInfo = info;
      await invoke('copy_text', { text: info.url });
      toast('已复制局域网地址');
      return;
    }
    if (act === 'lan-qr') {
      const info = state.lanInfo || await invoke('get_lan_info');
      state.lanInfo = info;
      showQrModal('局域网看码地址', info.url);
      return;
    }
    if (act === 'copy-lan-fp') {
      const info = state.lanInfo || await invoke('get_lan_info');
      state.lanInfo = info;
      if (!info.fingerprint) { toast('请先启用 HTTPS 生成证书'); return; }
      await invoke('copy_text', { text: info.fingerprint });
      toast('已复制 HTTPS 证书指纹');
      return;
    }
    if (act === 'export-lan-cert') {
      const saved = await invoke('export_lan_cert');
      if (saved) toast('证书已导出：' + saved, 3200);
      return;
    }
    if (act === 'lan-kick') {
      const id = btn?.dataset?.id;
      if (!id) return;
      try {
        await invoke('revoke_lan_session', { id });
        state.lanSessions = await invoke('list_lan_sessions').catch(() => []);
        renderSettingsPages();
        toast('已踢出该设备');
      } catch (e) { toast(errMsg(e)); }
      return;
    }
    if (act === 'lan-kick-all') {
      const ok = await confirmDialog({ title: '踢出全部局域网设备', bodyHtml: '<p>所有已配对的手机 / 浏览器都需要重新输入 6 位配对码才能继续看码。</p>', confirmText: '全部踢出' });
      if (!ok) return;
      try {
        const n = await invoke('revoke_all_lan_sessions');
        state.lanSessions = await invoke('list_lan_sessions').catch(() => []);
        renderSettingsPages();
        toast(`已踢出 ${n} 个已配对设备`);
      } catch (e) { toast(errMsg(e)); }
      return;
    }
    if (act === 'regen-lan-code') {
      const st2 = await invoke('regenerate_lan_code');
      renderStatus(st2);
      state.lanInfo = await invoke('get_lan_info').catch(() => null);
      renderSettingsPages();
      toast('已重置局域网配对码');
      return;
    }
    if (act === 'audit-view') {
      const log = await invoke('get_audit_log', { limit: 300 });
      const names = {
        setup: '创建保险库', unlock: '解锁', 'unlock-failed': '解锁失败', lock: '锁定',
        'add-account': '添加账户', 'edit-account': '编辑账户', trash: '移到回收站',
        import: '导入账户', 'change-password': '修改主密码', restore: '从备份恢复',
        'restore-snapshot': '恢复快照', 'export-csv': '导出明文 CSV', 'export-json': '导出明文 JSON',
        'export-subset': '导出加密子集', 'recovery': '恢复密钥', hello: 'Windows Hello',
        'merge-external': '合并外部备份', settings: '修改设置', drill: '恢复演练',
        'restore-drill': '恢复演练', 'rotate-secret': '轮换密钥', 'restore-account-from-backup': '从备份恢复单个账户',
        undo: '撤销操作', 'webdav-backup': 'WebDAV 上传备份', 'webdav-download': 'WebDAV 下载备份', 'vault-rollback': '检测到保险库回滚',
        'hotp-advance': '推进 HOTP', 'snapshot-cleanup': '清理旧快照', 'restore-account': '恢复单个账户',
        'vault-create': '新建保险库', 'vault-switch': '切换保险库', 'vault-delete': '删除保险库', 'move-vault': '移动账户到其他保险库',
      };
      const rows = log.slice().reverse().map((e) => `<div class="audit-row"><span class="muted small">${esc(formatTime(e.at))}</span><strong>${esc(names[e.event] || e.event)}</strong><span class="muted small">${esc(e.detail || '')}</span></div>`).join('');
      openModal(
        `<div class="modal-head">
           <h2>本地审计日志</h2>
           <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
         </div>
         <div class="modal-body audit-list">${rows || '<p class="muted small">暂无记录。启用审计日志后的操作会显示在这里。</p>'}</div>
         <div class="modal-foot"><button type="button" class="primary" data-close>关闭</button></div>`,
        { wide: true }
      );
      return;
    }
    if (act === 'audit-clear') {
      const ok = await confirmDialog({ title: '清空审计日志', bodyHtml: '<p>本地 audit.log 将被清空。</p>', confirmText: '清空', danger: true });
      if (!ok) return;
      await invoke('clear_audit_log');
      toast('审计日志已清空');
      return;
    }
    if (act === 'logs-view') {
      const lines = await invoke('get_logs', { limit: 300 });
      openModal(
        `<div class="modal-head">
           <h2>诊断日志</h2>
           <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
         </div>
         <pre class="log-view">${esc(lines.join('\n') || '暂无日志')}</pre>
         <div class="modal-foot">
           <button type="button" class="ghost" data-act="copy-logs">复制日志</button>
           <button type="button" class="primary" data-close>关闭</button>
         </div>`,
        { wide: true }
      );
      $('[data-act="copy-logs"]', document).onclick = () => invoke('copy_text', { text: lines.join('\n') }).then(() => toast('已复制诊断日志')).catch((e) => toast(errMsg(e)));
      return;
    }
    if (act === 'open-logs') {
      const diag = state.diagInfo || await invoke('get_diag_info');
      state.diagInfo = diag;
      await invoke('open_dir', { path: diag.logDir });
      return;
    }
    if (act === 'check-time') {
      setBusy(btn, true, '检测中…');
      try {
        const res = await invoke('check_time_skew');
        const off = res.offsetSecs == null ? '未知' : `${res.offsetSecs >= 0 ? '+' : ''}${Number(res.offsetSecs).toFixed(2)} 秒`;
        openModal(
          `<div class="modal-head">
             <h2>系统时间偏差</h2>
             <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
           </div>
           <div class="setting-rows">
             <div class="setting-row"><div class="setting-copy"><strong>本地时间</strong><span class="muted">${esc(new Date(res.localTs * 1000).toLocaleString())}</span></div></div>
             <div class="setting-row"><div class="setting-copy"><strong>参考来源</strong><span class="muted">${esc(res.source)}</span></div></div>
             <div class="setting-row"><div class="setting-copy"><strong>偏差</strong><span class="muted">${esc(off)}</span></div></div>
           </div>
           <p class="muted small">${esc(res.note)}</p>
           <div class="modal-foot"><button type="button" class="primary" data-close>知道了</button></div>`,
          { small: true }
        );
      } finally { setBusy(btn, false); }
      return;
    }
    if (act === 'decoy-create') {
      const m = openModal(
        `<div class="modal-head"><h2>创建诱饵保险库</h2><button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button></div>
         <div class="form-stack">
           <label class="field">保险库名称<input type="text" id="decoy-name" value="备用保险库" maxlength="40" autocomplete="off"></label>
           <label class="field">诱饵密码（至少 8 位）<input type="password" id="decoy-pw" autocomplete="new-password"></label>
           <label class="field">确认诱饵密码<input type="password" id="decoy-pw2" autocomplete="new-password"></label>
         </div>
         <p class="muted small">创建后保持当前保险库不变。锁定应用后，在解锁界面输入诱饵密码即可进入诱饵保险库；输入真实主密码仍进入真实保险库。诱饵保险库不写入额外备份目录，也不会自动上传 WebDAV / S3。</p>
         <div class="error hidden" id="decoy-err"></div>
         <div class="modal-foot">
           <button type="button" class="ghost" data-close>取消</button>
           <button type="button" class="primary" id="decoy-go">创建诱饵保险库</button>
         </div>`,
        { small: true }
      );
      const go = $('#decoy-go', m.modal);
      const errEl = $('#decoy-err', m.modal);
      const showErr = (msg) => { errEl.textContent = msg; errEl.classList.remove('hidden'); };
      if (go) go.onclick = async () => {
        const name = ($('#decoy-name', m.modal)?.value || '').trim();
        const pw = $('#decoy-pw', m.modal)?.value || '';
        const pw2 = $('#decoy-pw2', m.modal)?.value || '';
        if (!name) return showErr('请输入保险库名称');
        if (pw.length < 8) return showErr('诱饵密码至少 8 位');
        if (pw !== pw2) return showErr('两次输入的密码不一致');
        setBusy(go, true, '创建中…');
        try {
          await invoke('create_decoy_vault', { name, password: pw });
          m.close();
          toast('诱饵保险库已创建：锁定后输入诱饵密码即可进入');
          const st2 = await invoke('get_status');
          renderStatus(st2);
        } catch (e) {
          showErr(errMsg(e));
          setBusy(go, false);
        }
      };
      return;
    }
    if (act === 'vault-create') {
      const name = await askText('新建保险库', '保险库名称', '', '例如 工作 / 个人', '创建后会立即切换到新保险库，需要为它单独设置主密码。');
      if (name === null || !name.trim()) return;
      const st2 = await invoke('create_vault', { name });
      renderStatus(st2);
      toast('已创建并切换到新保险库，请设置主密码');
      state.page = 'codes';
      showSetup();
      return;
    }
  } catch (e) {
    toast(errMsg(e), 4000);
  }
}

function openSteamTools(presetId = null) {
  const steamAccounts = (state.codes || []).filter((c) => c.otpType === 'steam');
  if (!steamAccounts.length) {
    toast('还没有 Steam 令牌账户，请先在「添加账户 → Steam 登录」中绑定');
    return;
  }
  let sessionId = 0;
  let pollTimer = null;
  let interval = 2200;
  const cleanup = () => {
    sessionId += 1;
    if (pollTimer) clearTimeout(pollTimer);
    pollTimer = null;
    invoke('steam_login_cancel').catch(() => {});
  };
  const m = openModal(
    `<div class="modal-head">
       <h2>Steam 账号工具</h2>
       <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
     </div>
     <div id="steam-tools-body"></div>`,
    { wide: true, onClose: cleanup }
  );
  const root = $('#steam-tools-body', m.modal);
  if (presetId) root.dataset.acc = presetId;
  const header = (acc) => `<div class="steam-brand"><div><strong>Steam 账号工具</strong><span class="muted small">${esc(acc ? `${acc.issuer || 'Steam'} · ${acc.name || ''}` : '')}</span></div></div>`;

  function errScreen(msg) {
    root.innerHTML = `<div class="steam-card">
      ${header(null)}
      <div class="error">${esc(msg)}</div>
      <button type="button" class="ghost wide" id="st-restart">重新开始</button>
    </div>`;
    $('#st-restart', root).onclick = () => { cleanup(); renderPick(); };
  }

  function renderPick() {
    if (pollTimer) clearTimeout(pollTimer);
    const acc = steamAccounts.find((c) => c.id === (root.dataset.acc || '')) || steamAccounts[0];
    root.innerHTML = `<div class="steam-card">
      ${header(acc)}
      <p class="muted small">选择要对哪个 Steam 令牌账户执行操作。所有操作都需要再次输入该 Steam 账号的用户名和密码完成登录确认。</p>
      <label class="field">Steam 令牌账户
        <select id="st-acc">${steamAccounts.map((c) => `<option value="${escAttr(c.id)}"${acc && c.id === acc.id ? ' selected' : ''}>${esc(c.issuer || 'Steam')} · ${esc(c.name || c.id)}</option>`).join('')}</select>
      </label>
      <label class="field">操作
        <select id="st-act">
          <option value="remove">移除 Steam 令牌（需要撤销代码 R#####）</option>
          <option value="transfer">转移已有 Steam 手机令牌（短信验证码）</option>
          <option value="approve">批准一次 Steam 登录（s.team 链接）</option>
          <option value="confirmations">查看并处理交易确认</option>
        </select>
      </label>
      <div class="error hidden" id="st-err"></div>
      <button type="button" class="primary wide" id="st-next">下一步：登录 Steam</button>
    </div>`;
    $('#st-next', root).onclick = () => {
      const selected = steamAccounts.find((c) => c.id === $('#st-acc', root).value) || steamAccounts[0];
      const action = $('#st-act', root).value;
      renderLogin(selected, action);
    };
  }

  function renderLogin(acc, action) {
    const actionLabel = {
      remove: '移除 Steam 令牌',
      transfer: '转移已有 Steam 手机令牌',
      approve: '批准 Steam 登录',
      confirmations: '交易确认',
    }[action] || action;
    const defaultUser = /^steam 账号$/i.test(acc.name || '') ? '' : (acc.name || '');
    root.innerHTML = `<div class="steam-card">
      ${header(acc)}
      <p class="muted small">操作：<b>${esc(actionLabel)}</b>。请输入该 Steam 账号的用户名和密码；密码只发送给 Steam 官方接口，不会保存。</p>
      <label class="field">Steam 账号名<input id="st-user" class="text-input" type="text" autocomplete="username" spellcheck="false" value="${escAttr(defaultUser)}"></label>
      <label class="field">Steam 密码<input id="st-pw" class="text-input" type="password" autocomplete="current-password"></label>
      <div class="error hidden" id="st-err"></div>
      <button type="button" class="primary wide" id="st-login-btn">登录 Steam</button>
      <button type="button" class="ghost wide" id="st-back">返回上一步</button>
    </div>`;
    $('#st-back', root).onclick = () => { invoke('steam_login_cancel').catch(() => {}); renderPick(); };
    $('#st-login-btn', root).onclick = async () => {
      const err = $('#st-err', root);
      const btn = $('#st-login-btn', root);
      const userInput = $('#st-user', root);
      const pwInput = $('#st-pw', root);
      const user = userInput.value.trim();
      const pw = pwInput.value;
      if (!user) { showErr(err, '请填写 Steam 账号名'); userInput.focus(); return; }
      if (!pw) { showErr(err, '请填写 Steam 密码'); pwInput.focus(); return; }
      err.classList.add('hidden');
      setBusy(btn, true, '登录中…');
      const sid = ++sessionId;
      pollTimer && clearTimeout(pollTimer);
      try {
        const res = await invoke('steam_op_begin', { action, accountId: acc.id, accountName: user, password: pw });
        if (sid !== sessionId) return;
        pwInput.value = '';
        interval = Math.max(1, Number(res.interval) || 2) * 1000;
        const opts = (res.confirmations || []).filter((c) => c.kind !== 'none');
        if (opts.length) renderConfirm(opts, sid, action, acc);
        else { renderWaiting('正在等待 Steam 完成登录…'); schedulePoll(sid, action, acc); }
      } catch (e) {
        if (sid === sessionId) { showErr(err, errMsg(e)); setBusy(btn, false); }
      }
    };
  }

  function renderConfirm(list, sid, action, acc) {
    const parts = [];
    for (const c of list) {
      if (c.kind === 'email_code') {
        parts.push(`<div class="steam-method">
          <strong>邮箱验证码</strong>
          <p class="muted small">${esc(c.message ? `Steam 已向 ${c.message} 发送验证码。` : 'Steam 已向该账号邮箱发送验证码。')}</p>
          <div class="steam-inline"><input id="st-code-email" class="text-input" type="text" autocomplete="one-time-code" placeholder="输入邮箱验证码" maxlength="12"><button type="button" class="primary" id="st-sub-email">提交</button></div>
        </div>`);
      } else if (c.kind === 'device_code') {
        parts.push(`<div class="steam-method">
          <strong>Steam 令牌验证码</strong>
          <p class="muted small">输入你现有 Steam 令牌里的 5 位字符。</p>
          <div class="steam-inline"><input id="st-code-device" class="text-input" type="text" autocomplete="one-time-code" placeholder="输入 5 位令牌" maxlength="12"><button type="button" class="primary" id="st-sub-device">提交</button></div>
        </div>`);
      } else if (c.kind === 'device_confirmation') {
        parts.push(`<div class="steam-method"><strong>在 Steam 手机令牌上确认</strong>
          <p class="muted small">${esc(c.message || '请打开 Steam 手机 App 确认本次登录。')}</p>
          <button type="button" class="primary wide" id="st-confirm-device">我已在手机上确认</button></div>`);
      } else if (c.kind === 'email_confirmation') {
        parts.push(`<div class="steam-method"><strong>邮箱确认链接</strong>
          <p class="muted small">${esc(c.message || '请点击 Steam 发来的确认邮件里的链接。')}</p>
          <button type="button" class="primary wide" id="st-confirm-email">我已完成邮箱确认</button></div>`);
      }
    }
    root.innerHTML = `<div class="steam-card">
      ${header(acc)}
      <p class="muted small">Steam 要求完成身份确认：</p>
      <div class="steam-methods">${parts.join('')}</div>
      <div class="error hidden" id="st-err"></div>
      <button type="button" class="ghost wide" id="st-restart">重新开始</button>
    </div>`;
    const submit = async (kind, input, btn) => {
      const err = $('#st-err', root);
      const code = input.value.trim();
      if (!code) { showErr(err, '请输入验证码'); input.focus(); return; }
      err.classList.add('hidden');
      setBusy(btn, true, '验证中…');
      try {
        await invoke('steam_login_submit_code', { guardType: kind, code });
        if (sid !== sessionId) return;
        renderWaiting('验证码已提交，正在等待 Steam 完成登录…');
        schedulePoll(sid, action, acc);
      } catch (e) { if (sid === sessionId) { showErr(err, errMsg(e)); setBusy(btn, false); } }
    };
    const subEmail = $('#st-sub-email', root);
    if (subEmail) {
      const input = $('#st-code-email', root);
      subEmail.onclick = () => submit('email_code', input, subEmail);
      input.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); submit('email_code', input, subEmail); } });
    }
    const subDevice = $('#st-sub-device', root);
    if (subDevice) {
      const input = $('#st-code-device', root);
      subDevice.onclick = () => submit('device_code', input, subDevice);
      input.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); submit('device_code', input, subDevice); } });
    }
    const onConfirm = () => { if (sid !== sessionId) return; renderWaiting('正在等待 Steam 确认登录…'); schedulePoll(sid, action, acc); };
    $('#st-confirm-device', root)?.addEventListener('click', onConfirm);
    $('#st-confirm-email', root)?.addEventListener('click', onConfirm);
    $('#st-restart', root)?.addEventListener('click', () => { cleanup(); renderPick(); });
  }

  function renderWaiting(text) {
    root.innerHTML = `<div class="steam-card">
      ${header(null)}
      <div class="steam-status"><span class="spinner"></span><span>${esc(text)}</span></div>
      <p class="hint">请不要关闭窗口。</p>
      <div class="error hidden" id="st-err"></div>
      <button type="button" class="ghost wide" id="st-restart">重新开始</button>
    </div>`;
    $('#st-restart', root)?.addEventListener('click', () => { cleanup(); renderPick(); });
  }

  function schedulePoll(sid, action, acc) {
    if (pollTimer) clearTimeout(pollTimer);
    pollTimer = setTimeout(async () => {
      pollTimer = null;
      if (sid !== sessionId) return;
      let res;
      try {
        res = await invoke('steam_login_poll');
      } catch (e) {
        if (sid === sessionId) errScreen(errMsg(e));
        return;
      }
      if (sid !== sessionId) return;
      if (res.state === 'await_op') { renderOp(res.action || action, acc); return; }
      if (res.state === 'pending') { schedulePoll(sid, action, acc); return; }
      if (res.state === 'await_email_confirm') {
        root.innerHTML = `<div class="steam-card">
          ${header(acc)}
          <p class="steam-lead">${esc(res.message || 'Steam 要求确认邮箱。')}</p>
          <p class="hint">请在邮箱中点击 Steam 发来的确认链接后点击下方按钮。</p>
          <div class="error hidden" id="st-err"></div>
          <button type="button" class="primary wide" id="st-email-done">我已完成邮箱确认</button>
          <button type="button" class="ghost wide" id="st-restart">重新开始</button>
        </div>`;
        const btn = $('#st-email-done', root);
        const err = $('#st-err', root);
        btn.onclick = async () => {
          err.classList.add('hidden'); setBusy(btn, true, '检查中…');
          try {
            const r = await invoke('steam_login_retry_link');
            if (sid !== sessionId) return;
            if (r && r.state === 'await_op') renderOp(r.action || action, acc);
            else if (r && r.state === 'await_email_confirm') { setBusy(btn, false); showErr(err, r.message || '还没有检测到邮箱确认'); }
            else if (r && r.state === 'await_finalize') { renderWaiting('该账号尚未绑定 Steam 令牌，请先在「添加账户 → Steam 登录」完成绑定。'); }
            else { renderWaiting('正在等待 Steam 完成登录…'); schedulePoll(sid, action, acc); }
          } catch (e) { if (sid === sessionId) { showErr(err, errMsg(e)); setBusy(btn, false); } }
        };
        $('#st-restart', root).onclick = () => { cleanup(); renderPick(); };
        return;
      }
      if (res.state === 'await_finalize') {
        root.innerHTML = `<div class="steam-card">
          ${header(acc)}
          <p class="steam-lead">该 Steam 账号当前没有绑定令牌。</p>
          <p class="hint">此工具用于管理已绑定的令牌；如需新绑定额外令牌，请使用「添加账户 → Steam 登录」。</p>
          <div class="modal-foot"><button type="button" class="primary" data-close>关闭</button></div>
        </div>`;
        return;
      }
      schedulePoll(sid, action, acc);
    }, interval);
  }

  function showOpError(err, msg) {
    if (err) { err.textContent = msg; err.classList.remove('hidden'); }
    else toast(msg, 3600);
  }

  function renderOp(action, acc) {
    if (action === 'remove') {
      root.innerHTML = `<div class="steam-card">
        ${header(acc)}
        <p class="muted small"><b>移除 Steam 令牌</b>：需要输入绑定令牌时 Steam 给出的一次性撤销代码（R#####）。移除成功后该账号的 Steam 令牌失效，并从本机保险库删除该账户。</p>
        <label class="field">撤销代码<input id="st-rev" class="text-input" type="text" placeholder="R#####" autocomplete="off" spellcheck="false"></label>
        <div class="error hidden" id="st-err"></div>
        <button type="button" class="primary wide" id="st-remove-btn">确认移除令牌</button>
        <button type="button" class="ghost wide" id="st-restart">重新开始</button>
      </div>`;
      $('#st-rev', root).focus();
      $('#st-remove-btn', root).onclick = async () => {
        const err = $('#st-err', root);
        const btn = $('#st-remove-btn', root);
        const code = $('#st-rev', root).value.trim();
        if (!code) { showErr(err, '请输入撤销代码（R#####）'); return; }
        err.classList.add('hidden');
        setBusy(btn, true, '移除中…');
        try {
          const r = await invoke('steam_op_remove', { revocationCode: code });
          if (r.report) await afterMutation(r.report);
          toast(r.message, 4200);
          cleanup();
          m.close();
        } catch (e) { showErr(err, errMsg(e)); setBusy(btn, false); }
      };
    } else if (action === 'transfer') {
      renderTransferStart(acc);
    } else if (action === 'approve') {
      root.innerHTML = `<div class="steam-card">
        ${header(acc)}
        <p class="muted small"><b>批准 Steam 登录</b>：在另一台设备上发起 Steam 登录并显示 QR 码，复制二维码里的 <code>https://s.team/q/...</code> 链接（或在手机端复制链接发过来）后粘贴到这里批准。</p>
        <label class="field">登录链接 / 二维码内容<input id="st-challenge" class="text-input" type="text" placeholder="https://s.team/q/1/..." autocomplete="off" spellcheck="false"></label>
        <div class="row">
          <button type="button" class="ghost" id="st-approve-paste">从剪贴板粘贴 s.team 链接</button>
          <button type="button" class="ghost" id="st-approve-clip-img">识别剪贴板截图二维码</button>
          <button type="button" class="ghost" id="st-approve-img">从图片识别…</button>
        </div>
        <div class="muted small" id="st-approve-msg"></div>
        <div class="error hidden" id="st-err"></div>
        <button type="button" class="primary wide" id="st-approve-btn">批准登录</button>
        <button type="button" class="ghost wide" id="st-restart">重新开始</button>
      </div>`;
      $('#st-challenge', root).focus();
      const setChallenge = (link) => {
        $('#st-err', root).classList.add('hidden');
        $('#st-challenge', root).value = link;
        $('#st-challenge', root).focus();
      };
      $('#st-approve-paste', root).onclick = async () => {
        const err = $('#st-err', root);
        try {
          const link = await invoke('clipboard_steam_challenge');
          if (!link) { showErr(err, '剪贴板里没有 https://s.team/ 开头的 Steam 登录链接'); return; }
          setChallenge(link);
        } catch (e) { showErr(err, errMsg(e)); }
      };
      $('#st-approve-clip-img', root).onclick = async () => {
        const err = $('#st-err', root);
        try {
          const link = await invoke('steam_challenge_from_clipboard');
          if (!link) { showErr(err, '剪贴板里没有 s.team 链接，也没有可识别的 Steam 登录二维码截图'); return; }
          setChallenge(link);
        } catch (e) { showErr(err, errMsg(e)); }
      };
      $('#st-approve-img', root).onclick = async () => {
        const err = $('#st-err', root);
        try {
          const link = await invoke('steam_challenge_from_image_dialog');
          if (link) setChallenge(link);
        } catch (e) { showErr(err, errMsg(e)); }
      };
      $('#st-approve-btn', root).onclick = async () => {
        const err = $('#st-err', root);
        const btn = $('#st-approve-btn', root);
        const url = $('#st-challenge', root).value.trim();
        if (!url) { showErr(err, '请粘贴 Steam 登录二维码里的 s.team 链接'); return; }
        err.classList.add('hidden');
        $('#st-approve-msg', root).textContent = '';
        setBusy(btn, true, '批准中…');
        try {
          const r = await invoke('steam_op_approve', { challengeUrl: url });
          $('#st-approve-msg', root).textContent = r.message || '已批准该次 Steam 登录';
          $('#st-challenge', root).value = '';
          toast('已批准该次 Steam 登录');
          setBusy(btn, false);
        } catch (e) { showErr(err, errMsg(e)); setBusy(btn, false); }
      };
    } else if (action === 'confirmations') {
      renderConfirmations(acc);
    } else {
      errScreen('未知的 Steam 操作');
      return;
    }
    $('#st-restart', root)?.addEventListener('click', () => { cleanup(); renderPick(); });
  }

  function showDoneTransfer(res) {
    root.innerHTML = `<div class="steam-card">
      <div class="steam-step-icon ok">✓</div>
      <p class="steam-lead">Steam 令牌已转移到本机并保存。</p>
      <p class="muted small">新的撤销代码（只显示这一次，请离线保存）：</p>
      <div class="recovery-code">${esc(res.revocationCode)}</div>
      <div class="modal-foot">
        <button type="button" class="ghost" id="st-copy-rev">复制撤销代码</button>
        <button type="button" class="primary" id="st-done-close">完成</button>
      </div>
    </div>`;
    $('#st-copy-rev', root).onclick = () => invoke('copy_text', { text: res.revocationCode }).then(() => toast('已复制撤销代码')).catch((e) => toast(errMsg(e)));
    $('#st-done-close', root).onclick = () => { cleanup(); m.close(); };
  }

  function renderTransferStart(acc) {
    root.innerHTML = `<div class="steam-card">
      ${header(acc)}
      <p class="muted small"><b>转移已有 Steam 手机令牌</b>：Steam 会为该账号生成一套新的令牌密钥并在手机上发送短信验证码；转移成功后旧手机上的令牌会失效，新令牌保存到本机。Steam 要求账号已绑定手机号。</p>
      <div class="error hidden" id="st-err"></div>
      <button type="button" class="primary wide" id="st-transfer-start">发送短信验证码并开始转移</button>
      <button type="button" class="ghost wide" id="st-restart">重新开始</button>
    </div>`;
    $('#st-restart', root).onclick = () => { cleanup(); renderPick(); };
    $('#st-transfer-start', root).onclick = async () => {
      const err = $('#st-err', root);
      const btn = $('#st-transfer-start', root);
      err.classList.add('hidden');
      setBusy(btn, true, '请求中…');
      try {
        await invoke('steam_op_transfer_start');
        renderTransferSms(acc);
      } catch (e) { showErr(err, errMsg(e)); setBusy(btn, false); }
    };
  }

  function renderTransferSms(acc) {
    root.innerHTML = `<div class="steam-card">
      ${header(acc)}
      <p class="muted small">Steam 已向绑定手机发送短信验证码，请输入：</p>
      <div class="steam-inline">
        <input id="st-sms" class="text-input" type="text" inputmode="numeric" autocomplete="one-time-code" placeholder="短信验证码" maxlength="12">
        <button type="button" class="primary" id="st-sms-btn">确认转移</button>
      </div>
      <div class="error hidden" id="st-err"></div>
      <button type="button" class="ghost wide" id="st-restart">重新开始</button>
    </div>`;
    $('#st-sms', root).focus();
    $('#st-restart', root).onclick = () => { cleanup(); renderPick(); };
    const doFinish = async () => {
      const err = $('#st-err', root);
      const btn = $('#st-sms-btn', root);
      const code = $('#st-sms', root).value.trim();
      if (!code) { showErr(err, '请输入短信验证码'); return; }
      err.classList.add('hidden');
      setBusy(btn, true, '转移中…');
      try {
        const res = await invoke('steam_op_transfer_finish', { smsCode: code });
        await afterMutation(res.report);
        showDoneTransfer(res);
      } catch (e) { showErr(err, errMsg(e)); setBusy(btn, false); }
    };
    $('#st-sms-btn', root).onclick = doFinish;
    $('#st-sms', root).addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); doFinish(); } });
  }

  function renderConfirmations(acc) {
    root.innerHTML = `<div class="steam-card">
      ${header(acc)}
      <p class="muted small">正在加载 Steam 交易确认…</p>
      <div class="error hidden" id="st-err"></div>
      <button type="button" class="ghost wide" id="st-confirm-refresh">刷新</button>
      <button type="button" class="ghost wide" id="st-restart">重新开始</button>
    </div>`;
    $('#st-restart', root).onclick = () => { cleanup(); renderPick(); };
    const load = async () => {
      const err = $('#st-err', root);
      const refresh = $('#st-confirm-refresh', root);
      err.classList.add('hidden');
      if (refresh) setBusy(refresh, true, '加载中…');
      try {
        const list = await invoke('steam_op_confirmations');
        const confType = (c) => ({ Trade: '交易确认', Market: '市场挂单', Phone: '手机号码', AccountRecovery: '账户恢复', EmailConfirmation: '邮箱确认', Device: '新设备' }[c.typeName] || c.typeName || '待确认');
        const items = list.map((c) => `<div class="steam-method">
          <strong>${esc(c.headline || c.typeName || '待确认')}</strong>
          <p class="muted small"><span class="chip">${esc(confType(c))}</span> ${esc(c.summary || '')}${c.creationTime ? ` · ${esc(formatTime(c.creationTime))}` : ''}</p>
          <div class="steam-inline">
            <button type="button" class="ghost small-btn" data-conf-detail="${escAttr(c.id)}">查看详情</button>
            <button type="button" class="primary" data-conf-accept="${escAttr(c.id)}" data-conf-nonce="${escAttr(c.nonce)}">接受</button>
            <button type="button" class="ghost" data-conf-deny="${escAttr(c.id)}" data-conf-nonce="${escAttr(c.nonce)}">拒绝</button>
          </div>
        </div>`).join('');
        root.innerHTML = `<div class="steam-card">
          ${header(acc)}
          <p class="muted small">共 ${list.length} 条待确认。请仔细核对内容，避免接受不明交易。</p>
          <div class="steam-methods">${items || '<p class="muted small">当前没有待处理的交易确认。</p>'}</div>
          <div class="error hidden" id="st-err"></div>
          <button type="button" class="ghost wide" id="st-confirm-refresh">刷新</button>
          <button type="button" class="ghost wide" id="st-restart">重新开始</button>
        </div>`;
        $('#st-confirm-refresh', root).onclick = load;
        $('#st-restart', root).onclick = () => { cleanup(); renderPick(); };
        root.querySelectorAll('[data-conf-detail]').forEach((btn) => {
          btn.onclick = () => {
            const c = list.find((x) => x.id === btn.dataset.confDetail);
            if (!c) return;
            openModal(
              `<div class="modal-head">
                 <h2>交易确认详情</h2>
                 <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
               </div>
               <div class="audit-list">
                 <div class="audit-row"><strong>类型</strong><span>${esc(c.typeName || '未知')}（${esc(confType(c))}）</span></div>
                 <div class="audit-row"><strong>标题</strong><span>${esc(c.headline || '—')}</span></div>
                 <div class="audit-row"><strong>摘要</strong><span>${esc(c.summary || '—')}</span></div>
                 <div class="audit-row"><strong>ID</strong><span class="path">${esc(c.id)}</span></div>
                 <div class="audit-row"><strong>创建时间</strong><span>${esc(c.creationTime ? formatTime(c.creationTime) : '—')}</span></div>
               </div>
               <p class="muted small">以上内容来自 Steam 官方接口。请核对交易物品与对象后再接受，避免接受不明交易。</p>
               <div class="modal-foot"><button type="button" class="primary" data-close>关闭</button></div>`,
              { small: true }
            );
          };
        });
        root.querySelectorAll('[data-conf-accept],[data-conf-deny]').forEach((btn) => {
          btn.onclick = async () => {
            const accept = btn.hasAttribute('data-conf-accept');
            const id = accept ? btn.dataset.confAccept : btn.dataset.confDeny;
            const nonce = btn.dataset.confNonce;
            if (accept) {
              const c = list.find((x) => x.id === id);
              const ok = await confirmDialog({
                title: '确认接受该交易？',
                bodyHtml: `<p><b>${esc(c?.headline || '待确认')}</b></p><p class="muted small">${esc(c?.summary || '')}${c?.creationTime ? ' · ' + esc(formatTime(c.creationTime)) : ''}</p><p>接受后 Steam 将执行该操作，请确认是你本人发起。</p>`,
                confirmText: '接受',
              });
              if (!ok) return;
            }
            const errBox = $('#st-err', root);
            errBox.classList.add('hidden');
            setBusy(btn, true, accept ? '接受中…' : '拒绝中…');
            try {
              const r = await invoke('steam_op_confirmation', { id, nonce, accept });
              toast(r.message || '已处理');
              await load();
            } catch (e) { showErr(errBox, errMsg(e)); setBusy(btn, false); }
          };
        });
      } catch (e) {
        const errBox = $('#st-err', root);
        if (errBox) { errBox.textContent = errMsg(e); errBox.classList.remove('hidden'); }
        if (refresh) setBusy(refresh, false);
      }
    };
    $('#st-confirm-refresh', root).onclick = load;
    load();
  }

  renderPick();
}

function openRecoveryCard(prefill = '') {
  const m = openModal(
    `<div class="modal-head">
       <h2>应急恢复卡</h2>
       <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
     </div>
     <p class="muted small">生成一张可打印 / 保存为 PNG 的离线恢复卡，包含恢复步骤与（可选）一次性恢复密钥。<b>请离线保管，不要把带恢复密钥的卡片放在云盘或不安全的地方。</b></p>
     <label class="field">一次性恢复密钥（留空则卡片上只有恢复步骤）
       <input id="rc-code" type="text" class="text-input" placeholder="例如 ABCD-EFGH-..." value="${escAttr(prefill)}" autocomplete="off" spellcheck="false">
     </label>
     <div class="rc-preview" id="rc-preview"></div>
     <div class="modal-foot">
       <button type="button" class="ghost" data-close>关闭</button>
       <button type="button" class="ghost" id="rc-copy-steps">复制恢复步骤</button>
       <button type="button" class="ghost" id="rc-print">打印…</button>
       <button type="button" class="primary" id="rc-save">保存 PNG…</button>
     </div>`,
    { wide: true }
  );
  const codeInput = $('#rc-code', m.modal);
  const preview = $('#rc-preview', m.modal);
  const steps = [
    '1. 在新电脑安装 TwoFA（运行安装包，或直接运行 twofa.exe）。',
    '2. 启动后点击「从备份文件恢复…」，选择最新的 twofa-latest.2fa 备份文件。',
    '3. 输入备份对应的主密码；可选设置新的主密码。',
    '4. 如果忘记主密码：在解锁页点击「使用一次性恢复密钥解锁」，输入恢复密钥。',
    '5. 恢复后请立即重新生成恢复密钥，并添加一个云盘或移动硬盘备份目录。',
  ];
  const renderPreview = () => {
    const code = codeInput.value.trim();
    preview.innerHTML = `<div class="rc-card">
      <div class="rc-brand">TwoFA 应急恢复卡</div>
      <div class="rc-sub">离线保存 · 请勿分享 · 生成日期 ${esc(new Date().toLocaleDateString())}</div>
      ${code ? `<div class="rc-code">${esc(code)}</div><div class="rc-hint">一次性恢复密钥（忘记主密码时使用；修改主密码或恢复备份后会失效）</div>` : '<div class="rc-hint">（未填写恢复密钥，仅包含恢复步骤）</div>'}
      <div class="rc-steps">${steps.map((s) => `<div>${esc(s)}</div>`).join('')}</div>
      <div class="rc-foot">恢复卡的 PNG 图片包含敏感信息，请打印后离线保管或放在加密的离线介质中。</div>
    </div>`;
  };
  renderPreview();
  codeInput.addEventListener('input', renderPreview);
  $('#rc-copy-steps', m.modal).onclick = () => {
    const text = steps.join('\n') + (codeInput.value.trim() ? `\n\n一次性恢复密钥：${codeInput.value.trim()}` : '');
    invoke('copy_text', { text }).then(() => toast('已复制恢复步骤')).catch((e) => toast(errMsg(e)));
  };
  $('#rc-save', m.modal).onclick = async () => {
    const code = codeInput.value.trim();
    const canvas = document.createElement('canvas');
    canvas.width = 1200; canvas.height = 1680;
    const ctx = canvas.getContext('2d');
    ctx.fillStyle = '#ffffff'; ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.fillStyle = '#ff3b5c'; ctx.fillRect(0, 0, canvas.width, 24);
    ctx.fillStyle = '#17171a'; ctx.font = 'bold 64px "Microsoft YaHei", "Segoe UI", sans-serif';
    ctx.fillText('TwoFA 应急恢复卡', 80, 170);
    ctx.fillStyle = '#777'; ctx.font = '26px "Microsoft YaHei", "Segoe UI", sans-serif';
    ctx.fillText('离线保存 · 请勿分享 · 生成日期 ' + new Date().toLocaleDateString(), 80, 225);
    ctx.strokeStyle = '#e5e5ea'; ctx.lineWidth = 2; ctx.beginPath(); ctx.moveTo(80, 270); ctx.lineTo(1120, 270); ctx.stroke();
    if (code) {
      ctx.fillStyle = '#f5f5f7'; ctx.fillRect(80, 320, 1040, 220);
      ctx.fillStyle = '#ff3b5c'; ctx.font = 'bold 44px Consolas, "Courier New", monospace';
      ctx.fillText(code, 110, 410);
      ctx.fillStyle = '#555'; ctx.font = '24px "Microsoft YaHei", "Segoe UI", sans-serif';
      ctx.fillText('一次性恢复密钥：忘记主密码时在解锁页使用；修改主密码或恢复备份后会失效', 110, 470);
    } else {
      ctx.fillStyle = '#777'; ctx.font = '28px "Microsoft YaHei", "Segoe UI", sans-serif';
      ctx.fillText('（本卡未填写恢复密钥，仅包含恢复步骤）', 80, 380);
    }
    ctx.fillStyle = '#17171a'; ctx.font = 'bold 36px "Microsoft YaHei", "Segoe UI", sans-serif';
    ctx.fillText('换电脑 / 电脑坏了怎么恢复', 80, 640);
    ctx.font = '28px "Microsoft YaHei", "Segoe UI", sans-serif'; ctx.fillStyle = '#222';
    let y = 710;
    const wrap = (text, maxWidth) => {
      const lines = []; let cur = '';
      for (const ch of text) {
        if (ctx.measureText(cur + ch).width > maxWidth) { lines.push(cur); cur = ch; } else cur += ch;
      }
      if (cur) lines.push(cur);
      return lines;
    };
    for (const s of steps) {
      for (const line of wrap(s, 1010)) { ctx.fillText(line, 100, y); y += 46; }
      y += 26;
    }
    ctx.strokeStyle = '#e5e5ea'; ctx.beginPath(); ctx.moveTo(80, y + 10); ctx.lineTo(1120, y + 10); ctx.stroke();
    ctx.fillStyle = '#888'; ctx.font = '24px "Microsoft YaHei", "Segoe UI", sans-serif';
    ctx.fillText('备份文件：twofa-latest.2fa / twofa-YYYYMMDD-HHMMSS.2fa（主密码加密，可放在云盘或移动硬盘）', 80, y + 70);
    ctx.fillText('请离线保管本卡片；恢复完成后请立即重新生成恢复密钥。', 80, y + 118);
    let dataUrl;
    try { dataUrl = canvas.toDataURL('image/png'); } catch (e) { toast('生成图片失败'); return; }
    const name = 'twofa-recovery-card-' + new Date().toISOString().slice(0, 10) + '.png';
    try {
      const path = await invoke('save_png_dialog', { dataUrl, name });
      if (path) toast('已保存恢复卡：' + path, 4000);
    } catch (e) { toast(errMsg(e), 3600); }
  };
  $('#rc-print', m.modal).onclick = () => {
    const card = preview.querySelector('.rc-card');
    if (card) printInPage(card.outerHTML);
  };
}

async function handleAboutAction(act, btn) {
  const st = state.status;
  if (!st) return;
  if (act === 'open-data' || act === 'open-default') {
    const dir = act === 'open-data' ? st.dataDir : st.backupDir;
    invoke('open_dir', { path: dir }).catch((e) => toast(errMsg(e)));
    return;
  }
  if (act === 'reset-window') {
    try { await invoke('reset_window_position'); toast('窗口位置已重置'); } catch (e) { toast(errMsg(e)); }
    return;
  }
  if (act === 'clean-temp') {
    try {
      const r = await invoke('clean_temp_files');
      toast(r.removed ? `已清理 ${r.removed} 个临时文件（${formatSize(r.freed)}）` : '没有需要清理的临时文件');
    } catch (e) { toast(errMsg(e)); }
    return;
  }
  if (act === 'copy-diag') {
    const diag = state.diagInfo || await invoke('get_diag_info');
    const text = `TwoFA ${diag.version}\n平台: ${diag.runningPlatform}\n数据目录: ${diag.dataDir}\n日志目录: ${diag.logDir}\n上次异常退出: ${diag.crashRecovered ? '是' : '否'}\n最近崩溃: ${state.status?.lastCrash || '无'}\n目录提示: ${(state.status?.locationWarnings || []).join('；') || '无'}`;
    await invoke('copy_text', { text });
    toast('已复制诊断信息');
    return;
  }
  if (act === 'open-logs' || act === 'logs-view') {
    handleSecurityAction(act, btn);
    return;
  }
  if (act === 'check-update') {
    const out = $('#update-result');
    if (out) out.textContent = '检查中…';
    setBusy(btn, true, '检查中…');
    try {
      const res = await invoke('check_update');
      if (res.error) { if (out) out.textContent = '检查失败：' + res.error; return; }
      if (res.hasUpdate) {
        if (out) out.innerHTML = `发现新版本 <b>${esc(res.latest)}</b>（当前 ${esc(res.current)}）${res.url ? ' ' : ''}${res.url ? '<button type="button" class="ghost small-btn" data-act="update-download">下载并安装</button>' : ''}`;
        const dl = $('[data-act="update-download"]', out);
        if (dl) dl.onclick = () => downloadAndInstallUpdate(res, (t) => { if (out) out.textContent = t; }, dl);
        if (res.notes) toast(`新版本 ${res.latest}：${res.notes.slice(0, 60)}`, 3600);
      } else {
        if (out) out.textContent = `已是最新版本（${res.current}）`;
      }
    } catch (e) { if (out) out.textContent = '检查失败：' + errMsg(e); }
    finally { setBusy(btn, false); }
  }
}

// 下载更新并提示运行安装包；setStatus 用来在页面上显示进度。
async function downloadAndInstallUpdate(res, setStatus, btn) {
  if (btn) setBusy(btn, true, '下载中…');
  if (setStatus) setStatus('正在下载安装包…');
  try {
    const info = await invoke('download_update', {
      url: res.url,
      sha256: res.sha256 || '',
      apiUrl: res.apiUrl || '',
      fileName: res.fileName || '',
    });
    if (setStatus) setStatus(`安装包已下载（${formatSize(info.size)}）${info.verified ? '，SHA256 校验通过' : '，未提供 SHA256，请自行确认来源'}`);
    const ok = await confirmDialog({
      title: '安装新版本',
      bodyHtml: `<p>安装包已下载并${info.verified ? '通过 SHA256 校验' : '完成下载'}：</p>
        <div class="restore-path">${esc(info.path)}</div>
        <p>安装会关闭当前程序。建议先锁定保险库，备份文件都在本机，不会丢失。</p>`,
      confirmText: '立即安装',
    });
    if (!ok) return;
    await invoke('install_update', { path: info.path });
    toast('已启动安装包，请按提示完成安装');
  } catch (e) {
    if (setStatus) setStatus('下载失败：' + errMsg(e));
    toast(errMsg(e), 4200);
  } finally {
    if (btn) setBusy(btn, false);
  }
}

// 启动时自动检查更新（每个版本只提示一次，可跳过）。
async function checkUpdateOnStartup() {
  if (!state.status?.config) return;
  const skip = localStorage.getItem('twofa_skip_update') || '';
  let res;
  try { res = await invoke('check_update'); } catch { return; }
  if (!res || !res.hasUpdate || !res.latest) return;
  if (res.latest === skip) return;
  showUpdateDialog(res);
}

function showUpdateDialog(res) {
  const notes = (res.notes || '').trim();
  const m = openModal(
    `<div class="modal-head">
       <h2>发现新版本 ${esc(res.latest)}</h2>
       <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
     </div>
     <div class="modal-body">
       <p class="muted small">当前版本 ${esc(res.current)}，最新版本 <b>${esc(res.latest)}</b>。</p>
       ${notes ? `<div class="update-notes">${esc(notes.slice(0, 1200))}</div>` : ''}
       <p class="muted small" id="update-status">安装包来自 GitHub Releases，下载后会校验 SHA256。</p>
     </div>
     <div class="modal-foot">
       <button type="button" class="ghost" data-act="skip">跳过这个版本</button>
       <button type="button" class="ghost" data-act="later">以后再说</button>
       <button type="button" class="primary" data-act="download" ${res.url ? '' : 'disabled'}>下载并安装</button>
     </div>`,
    { small: true }
  );
  const statusEl = $('#update-status', m.modal);
  $('[data-act="later"]', m.modal).onclick = () => m.close();
  $('[data-act="skip"]', m.modal).onclick = () => {
    localStorage.setItem('twofa_skip_update', res.latest);
    m.close();
  };
  const dl = $('[data-act="download"]', m.modal);
  if (dl) dl.onclick = async () => {
    await downloadAndInstallUpdate(res, (t) => { if (statusEl) statusEl.textContent = t; }, dl);
    if (statusEl && statusEl.textContent.startsWith('安装包已下载')) m.close();
  };
}

async function restoreSnapshotFlow(path, currentKeyOk) {
  const ok = await confirmDialog({
    title: '从历史快照恢复',
    bodyHtml: `<p>将用该快照覆盖当前保险库，当前内容会先自动保存为 pre-restore 快照。继续吗？</p><div class="restore-path">${esc(path)}</div>`,
    confirmText: '继续恢复',
    danger: true,
  });
  if (!ok) return;
  let password = null;
  if (!currentKeyOk) {
    const p = await new Promise((resolve) => {
      const m = openModal(
        `<div class="modal-head">
           <h2>输入该快照的旧密码</h2>
           <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
         </div>
         <p class="muted small">该快照可能由旧主密码加密。输入当时的主密码后恢复，之后可用新设置里的「修改主密码」重新加密历史备份。</p>
         <div class="form-stack"><label class="field">快照密码<input type="password" id="snap-pw" autocomplete="off"></label></div>
         <div class="modal-foot">
           <button type="button" class="ghost" data-act="cancel">取消</button>
           <button type="button" class="primary" data-act="ok">恢复</button>
         </div>`,
        { small: true, onClose: () => resolve(null) }
      );
      const input = $('#snap-pw', m.modal);
      setTimeout(() => input.focus(), 30);
      $('[data-act="ok"]', m.modal).onclick = () => { resolve(input.value); m.close(); };
      $('[data-act="cancel"]', m.modal).onclick = () => { resolve(null); m.close(); };
      input.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); resolve(input.value); m.close(); } });
    });
    if (!p) return;
    password = p;
  }
  try {
    const res = await invoke('restore_snapshot', { path, password });
    renderStatus(res.status);
    state.page = 'codes';
    await enterMain();
    toast(`已从快照恢复 ${res.restored} 个账户${res.preRestoreSnapshot ? '，原内容已自动留快照' : ''}`, 3600);
  } catch (e) { toast('恢复失败：' + errMsg(e), 4000); }
}

function askBackupPassword(title, note) {
  return new Promise((resolve) => {
    const m = openModal(
      `<div class="modal-head">
         <h2>${esc(title)}</h2>
         <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
       </div>
       <p class="muted small">${esc(note)}</p>
       <div class="form-stack"><label class="field">主密码<input type="password" id="snap-pw" autocomplete="off"></label></div>
       <div class="modal-foot">
         <button type="button" class="ghost" data-act="cancel">取消</button>
         <button type="button" class="primary" data-act="ok">确定</button>
       </div>`,
      { small: true, onClose: () => resolve(null) }
    );
    const input = $('#snap-pw', m.modal);
    setTimeout(() => input.focus(), 30);
    const ok = () => { resolve(input.value); m.close(); };
    $('[data-act="ok"]', m.modal).onclick = ok;
    $('[data-act="cancel"]', m.modal).onclick = () => { resolve(null); m.close(); };
    input.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); ok(); } });
  });
}

async function showSnapshotDiff(path, currentKeyOk = true) {
  try {
    let d;
    let password = null;
    if (currentKeyOk) {
      d = await invoke('diff_snapshot', { path });
    } else {
      const p = await askBackupPassword('输入该快照的旧主密码', '该快照由旧主密码加密。输入当时的主密码后可以对比差异，并只恢复其中某一个账户。');
      if (p === null) return;
      if (!p) { toast('请输入快照的原主密码'); return; }
      password = p;
      d = await invoke('preview_restore_backup', { path, password });
    }
    await showBackupDiffModal(path, d, password, '快照对比与单账户恢复');
  } catch (e) { toast(errMsg(e), 4000); }
}

async function showBackupDiffModal(path, d, password, title = '备份差异与单账户恢复') {
  const list = (arr) => (arr && arr.length) ? arr.map((x) => `<span class="chip">${esc(x)}</span>`).join('') : '<span class="muted small">无</span>';
  let accounts = [];
  try { accounts = await invoke('list_backup_accounts', { path, password: password || null }); } catch { accounts = []; }
  const rows = (accounts || []).map((a) => `<div class="snap-item">
      <div class="snap-copy"><strong>${esc(a.title || '未命名')}</strong><span class="muted small">${esc(a.otpType || 'totp')} · ${esc(a.group || '未分组')}</span></div>
      <button type="button" class="ghost small-btn" data-restore-one="${escAttr(a.id)}">仅恢复此账户</button>
    </div>`).join('');
  const m = openModal(
    `<div class="modal-head">
       <h2>${esc(title)}</h2>
       <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
     </div>
     <p class="muted small">快照 / 备份有 ${d.snapshotAccounts} 个账户，当前有 ${d.currentAccounts} 个账户；相同 ${d.unchanged} 个。</p>
     <div class="diff-block"><strong>备份中有、当前没有（+${d.added.length}）</strong><div class="chips">${list(d.added)}</div></div>
     <div class="diff-block"><strong>当前有、备份中没有（-${d.removed.length}）</strong><div class="chips">${list(d.removed)}</div></div>
     <div class="diff-block"><strong>同名但内容有变化（~${d.changed.length}）</strong><div class="chips">${list(d.changed)}</div></div>
     <div class="section-head" style="margin-top:14px"><div><h3>快照 / 备份中的账户</h3><p class="muted small">可以只恢复某一个账户，不会覆盖其他账号</p></div></div>
     <div class="snap-list">${rows || '<p class="muted small">无法列出账户</p>'}</div>
     <div class="modal-foot"><button type="button" class="primary" data-close>关闭</button></div>`,
    { wide: true }
  );
  $$('[data-restore-one]', m.modal).forEach((b) => b.onclick = async () => {
    try {
      const report = await invoke('restore_account_from_backup', { path, password: password || null, accountId: b.dataset.restoreOne });
      toast('已恢复该账户，备份已更新');
      await afterMutation(report);
    } catch (e) { toast(errMsg(e), 4000); }
  });
}

async function mergeExternalFlow(path, readable) {
  let result;
  if (readable) {
    const ok = await confirmDialog({
      title: '合并外部备份',
      bodyHtml: `<p>将从下面的备份里补充缺失或更新时间较新的账户（不会删除本地账户）：</p><div class="restore-path">${esc(path)}</div>`,
      confirmText: '开始合并',
    });
    if (!ok) return;
    result = await invoke('merge_external', { path, password: null }).catch((e) => { toast(errMsg(e), 4000); return null; });
  } else {
    const pw = await new Promise((resolve) => {
      const m = openModal(
        `<div class="modal-head">
           <h2>输入外部备份密码</h2>
           <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
         </div>
         <div class="restore-path">${esc(path)}</div>
         <div class="form-stack"><label class="field">该备份文件的主密码<input type="password" id="ext-pw" autocomplete="off"></label></div>
         <div class="modal-foot">
           <button type="button" class="ghost" data-act="cancel">取消</button>
           <button type="button" class="primary" data-act="ok">合并</button>
         </div>`,
        { small: true, onClose: () => resolve(null) }
      );
      const input = $('#ext-pw', m.modal);
      setTimeout(() => input.focus(), 30);
      $('[data-act="ok"]', m.modal).onclick = () => { resolve(input.value); m.close(); };
      $('[data-act="cancel"]', m.modal).onclick = () => { resolve(null); m.close(); };
      input.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); resolve(input.value); m.close(); } });
    });
    if (!pw) return;
    result = await invoke('merge_external', { path, password: pw }).catch((e) => { toast(errMsg(e), 4000); return null; });
  }
  if (!result) return;
  renderStatus(result.status);
  await refreshCodes();
  await loadBackupData();
  toast(`合并完成：新增 ${result.added} 个，更新 ${result.updated} 个，共 ${result.total} 个账户`, 4200);
}

async function switchVaultFlow(id) {
  const ok = await confirmDialog({
    title: '切换保险库',
    bodyHtml: '<p>切换后会锁定当前保险库并回到解锁界面，需要使用目标保险库的主密码解锁。继续吗？</p>',
    confirmText: '切换',
  });
  if (!ok) return;
  try {
    const st2 = await invoke('switch_vault', { id });
    renderStatus(st2);
    showLock();
  } catch (e) { toast(errMsg(e)); }
}

// ---------------------------------------------------------------------------
// 修改主密码 / 从备份恢复 / 恢复密钥 / Hello / 拖拽
// ---------------------------------------------------------------------------

function openChangePassword() {
  const m = openModal(
    `<div class="modal-head">
       <h2>修改主密码</h2>
       <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
     </div>
     <div class="form-stack">
       <label class="field">旧密码<input type="password" id="cp-old" autocomplete="off"></label>
       <label class="field">新密码（至少 8 位）<input type="password" id="cp-new" autocomplete="new-password"><span class="pw-strength" id="cp-strength">密码强度：—</span></label>
       <label class="field">确认新密码<input type="password" id="cp-new2" autocomplete="new-password"></label>
     </div>
     <p class="muted small">修改后，本地保险库和所有历史备份 / 额外备份会用新密码重新加密（旧密码不再能解锁旧快照）。一次性恢复密钥会被清除，需要重新生成；Windows Hello 会自动用新密钥重新保护。</p>
     <div class="error hidden" id="cp-err"></div>
     <div class="modal-foot">
       <button type="button" class="ghost" data-close>取消</button>
       <button type="button" class="primary" id="cp-go">修改密码</button>
     </div>`
  );
  const oldEl = $('#cp-old', m.modal);
  const newEl = $('#cp-new', m.modal);
  const new2El = $('#cp-new2', m.modal);
  const errEl = $('#cp-err', m.modal);
  const go = $('#cp-go', m.modal);
  setTimeout(() => oldEl.focus(), 30);
  newEl.addEventListener('input', () => {
    const s = passwordScore(newEl.value);
    const el = $('#cp-strength', m.modal);
    if (el) el.textContent = `密码强度：${s.label}`;
  });

  const submit = async () => {
    errEl.classList.add('hidden');
    if (!oldEl.value) return showErr(errEl, '请输入旧密码');
    if (newEl.value.length < 8) return showErr(errEl, '新密码至少需要 8 个字符');
    if (newEl.value !== new2El.value) return showErr(errEl, '两次输入的新密码不一致');
    setBusy(go, true, '处理中…');
    try {
      const st = await invoke('change_password', { oldPassword: oldEl.value, newPassword: newEl.value });
      renderStatus(st);
      m.close();
      toast('主密码已修改，本地与历史备份已用新密码重新加密', 3600);
      await refreshCodes();
    } catch (e) {
      showErr(errEl, errMsg(e));
      setBusy(go, false);
    }
  };
  go.onclick = submit;
  new2El.addEventListener('keydown', (ev) => {
    if (ev.key === 'Enter') { ev.preventDefault(); submit(); }
  });
}

async function restoreFlow(presetPath = null) {
  let path = presetPath;
  if (!path) {
    try {
      path = await invoke('pick_backup_file');
    } catch (e) {
      toast(errMsg(e));
      return;
    }
  }
  if (!path) return;
  if (state.status && !state.status.locked) {
    const n = state.codes.length;
    const ok = await confirmDialog({
      title: '从备份恢复',
      bodyHtml: `<p>将用备份文件覆盖当前保险库${n ? `（现有 ${n} 个账户会被替换）` : ''}，恢复前会自动保存当前保险库为 pre-restore 快照。继续吗？</p><div class="restore-path">${esc(path)}</div>`,
      confirmText: '继续恢复',
      danger: true,
    });
    if (!ok) return;
  }
  openRestorePassword(path);
}

function openRestorePassword(path) {
  const m = openModal(
    `<div class="modal-head">
       <h2>输入备份密码</h2>
       <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
     </div>
     <div class="restore-path">${esc(path)}</div>
     <div class="form-stack">
       <label class="field">该备份文件的主密码<input type="password" id="restore-pw" autocomplete="off"></label>
       <label class="field">恢复后设置新主密码（可选，至少 8 位）<input type="password" id="restore-newpw" placeholder="留空则沿用备份密码" autocomplete="new-password"></label>
     </div>
     <p class="muted small">恢复会自动应用备份里保存的便携设置；原有的一次性恢复密钥会被清除，需要重新生成。</p>
     <div class="error hidden" id="restore-err"></div>
     <div class="modal-foot">
       <button type="button" class="ghost" data-close>取消</button>
       <button type="button" class="ghost" id="restore-preview">预览差异</button>
       <button type="button" class="primary" id="restore-go">恢复</button>
     </div>`
  );
  const input = $('#restore-pw', m.modal);
  const newPw = $('#restore-newpw', m.modal);
  const errEl = $('#restore-err', m.modal);
  const btn = $('#restore-go', m.modal);
  setTimeout(() => input.focus(), 30);
  $('#restore-preview', m.modal).onclick = async () => {
    if (!input.value) { showErr(errEl, '请先输入备份文件的主密码'); return; }
    try {
      const d = await invoke('preview_restore_backup', { path, password: input.value });
      await showBackupDiffModal(path, d, input.value);
    } catch (e) { showErr(errEl, errMsg(e)); }
  };

  const go = async () => {
    if (!input.value) return;
    if (newPw.value && newPw.value.length < 8) { showErr(errEl, '新主密码至少需要 8 个字符'); return; }
    errEl.classList.add('hidden');
    setBusy(btn, true, '解密中…');
    try {
      const res = await invoke('restore_backup_ex', { path, password: input.value, newPassword: newPw.value || null });
      m.close();
      renderStatus(res.status);
      state.search = '';
      const s = $('#search');
      if (s) s.value = '';
      await enterMain();
      let msg = `已从备份恢复 ${res.restored} 个账户`;
      if (res.preRestoreSnapshot) msg += '，原内容已留快照';
      if (res.newPasswordApplied) msg += '，已应用新主密码';
      if (res.recoveryCleared) msg += '；请重新生成恢复密钥';
      toast(msg, 4600);
    } catch (e) {
      showErr(errEl, errMsg(e));
      setBusy(btn, false);
      input.select();
    }
  };
  btn.onclick = go;
  input.addEventListener('keydown', (ev) => {
    if (ev.key === 'Enter') { ev.preventDefault(); go(); }
  });
}

function openRecoveryUnlockModal() {
  const m = openModal(
    `<div class="modal-head">
       <h2>使用恢复密钥解锁</h2>
       <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
     </div>
     <div class="form-stack">
       <label class="field">24 位一次性恢复密钥<input type="text" id="rec-code" placeholder="XXXXXX-XXXXXX-XXXXXX-XXXXXX" spellcheck="false" autocomplete="off"></label>
     </div>
     <div class="error hidden" id="rec-err"></div>
     <div class="modal-foot">
       <button type="button" class="ghost" data-close>取消</button>
       <button type="button" class="primary" id="rec-go">解锁</button>
     </div>`,
    { small: true }
  );
  const input = $('#rec-code', m.modal);
  const errEl = $('#rec-err', m.modal);
  const btn = $('#rec-go', m.modal);
  setTimeout(() => input.focus(), 30);
  const go = async () => {
    errEl.classList.add('hidden');
    if (!input.value.trim()) return;
    setBusy(btn, true, '解锁中…');
    try {
      const st = await invoke('unlock_recovery', { code: input.value });
      m.close();
      renderStatus(st);
      if (st.lastUnlockNote) toast(st.lastUnlockNote, 4200);
      await enterMain();
      if (st.hasRecovery) {
        toast('建议在「安全」里重新生成恢复密钥，避免恢复密钥重复使用', 4000);
      }
    } catch (e) {
      showErr(errEl, errMsg(e));
      setBusy(btn, false);
      input.select();
    }
  };
  btn.onclick = go;
  input.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); go(); } });
}

async function handleDroppedPaths(paths) {
  if (!paths || !paths.length) return;
  try {
    const res = await invoke('parse_dropped_path', { path: paths[0] });
    if (res.kind === 'backup') {
      await restoreFlow(res.path);
      return;
    }
    const drafts = res.drafts || [];
    if (!drafts.length) { toast('文件里没有解析到账户', 3600); return; }
    const m = openModal(
      `<div class="modal-head">
         <h2>拖入文件导入</h2>
         <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
       </div>
       <p class="muted small">来自 ${esc(res.path)}，共找到 ${drafts.length} 个账户${(res.warnings || []).length ? `（${esc(res.warnings[0])}）` : ''}</p>
       <div class="batch-list">${drafts.slice(0, 50).map((d) => `<div class="batch-item">
         <div class="avatar">${esc((d.issuer || d.name || '?').charAt(0).toUpperCase())}</div>
         <div class="account-block"><div class="issuer">${esc(d.issuer || d.name || '未命名')}</div><div class="name muted small">${esc(d.name || '')} · ${esc((d.otpType || 'totp').toUpperCase())}</div></div>
       </div>`).join('')}</div>
       <label class="field inline-field">遇到重复账户
         <select id="drop-policy">
           <option value="skip">跳过已有</option>
           <option value="overwrite">覆盖已有</option>
           <option value="merge">合并（补充备注/网址/标签）</option>
         </select>
       </label>
       <div class="error hidden" id="drop-err"></div>
       <div class="modal-foot">
         <button type="button" class="ghost" data-close>取消</button>
         <button type="button" class="primary" id="drop-import">导入 ${drafts.length} 个账户</button>
       </div>`,
      { wide: true }
    );
    $('#drop-import', m.modal).onclick = async () => {
      const btn = $('#drop-import', m.modal);
      setBusy(btn, true, '导入中…');
      try {
        const policy = $('#drop-policy', m.modal).value;
        const out = await invoke('import_accounts_ex', { inputs: drafts, policy });
        m.close();
        toast(`导入完成：新增 ${out.imported}，更新 ${out.updated}，跳过 ${out.skipped}`);
        await afterMutation(out.report);
      } catch (e) {
        showErr($('#drop-err', m.modal), errMsg(e));
        setBusy(btn, false);
      }
    };
  } catch (e) {
    toast('拖入导入失败：' + errMsg(e), 4000);
  }
}

// ---------------------------------------------------------------------------
// 迷你悬浮窗
// ---------------------------------------------------------------------------

function renderMini() {
  if (!IS_MINI) return;
  let root = $('#mini-root');
  if (!root) {
    document.body.innerHTML = '<div id="mini-root" class="mini-root"></div><div id="toast" class="toast"></div>';
    root = $('#mini-root');
    document.body.classList.add('mini-body');
  }
  const st = state.status;
  const locked = !st || st.locked;
  if (locked) {
    root.innerHTML = `
      <div class="mini-head" data-tauri-drag-region>
        <div class="mini-brand"><span class="mini-logo"><svg viewBox="0 0 24 24"><path d="M4 10v4M8 7v10M12 4v16M16 8v8M20 10v4"/></svg></span><strong>TwoFA</strong></div>
        <div class="mini-actions">
          <button type="button" class="mini-win" id="mini-main" title="打开主窗口">主窗口</button>
          <button type="button" class="mini-win" id="mini-close" title="关闭">${ICONS.close}</button>
        </div>
      </div>
      <div class="mini-locked">
        ${ICONS.lock}
        <strong>保险库已锁定</strong>
        <p class="muted small">请回到主窗口解锁。</p>
        <button type="button" class="primary small-btn" id="mini-main2">打开主窗口</button>
      </div>`;
  } else {
    const el = state.codes.length ? (Date.now() - state.codesAt) / 1000 : 0;
    root.innerHTML = `
      <div class="mini-head" data-tauri-drag-region>
        <div class="mini-brand"><span class="mini-logo"><svg viewBox="0 0 24 24"><path d="M4 10v4M8 7v10M12 4v16M16 8v8M20 10v4"/></svg></span><strong>TwoFA 快速面板</strong></div>
        <div class="mini-actions">
          <button type="button" class="mini-win" id="mini-lock" title="锁定">${ICONS.lock}</button>
          <button type="button" class="mini-win" id="mini-main" title="打开主窗口">主窗口</button>
          <button type="button" class="mini-win" id="mini-close" title="关闭">${ICONS.close}</button>
        </div>
      </div>
      <div class="mini-list">
        ${state.codes.length ? sortedCodes().map((c) => {
          const rem = c.otpType === 'totp' || c.otpType === 'steam' ? Math.max(0, c.remaining - el) : 0;
          const brand = brandFor(c);
          const title = c.issuer || c.name || '未命名';
          return `<button type="button" class="mini-card${rem <= 5 && c.otpType !== 'hotp' ? ' low' : ''}" data-mini-id="${escAttr(c.id)}">
            <span class="mini-avatar" style="--brand:${escAttr(brand.color)}">${brand.html}</span>
            <span class="mini-meta"><strong>${esc(title)}</strong><small>${esc(c.issuer ? c.name : c.group || '')}</small></span>
            <span class="mini-code">${esc(formatCode(c.code, c.digits))}</span>
            <span class="mini-rem">${c.otpType === 'hotp' ? `#${c.counter}` : `${Math.ceil(rem)}s`}</span>
          </button>`;
        }).join('') : '<div class="mini-locked"><p class="muted small">还没有账户</p></div>'}
      </div>
      <div class="mini-foot">点击任意账户复制验证码</div>`;
  }
  const close = () => { try { window.__TAURI__.window.getCurrentWindow().close(); } catch {} };
  $('#mini-close', root)?.addEventListener('click', close);
  $('#mini-main', root)?.addEventListener('click', () => invoke('show_main_window').catch(() => {}));
  $('#mini-main2', root)?.addEventListener('click', () => invoke('show_main_window').catch(() => {}));
  $('#mini-lock', root)?.addEventListener('click', async () => {
    try { const s = await invoke('lock_vault'); renderStatus(s); renderMini(); } catch {}
  });
  $$('.mini-card', root).forEach((btn) => btn.addEventListener('click', async () => {
    const item = state.codes.find((c) => c.id === btn.dataset.miniId);
    if (!item) return;
    try {
      await invoke('copy_text', { text: item.code });
      toast(`已复制 ${formatCode(item.code, item.digits)}`, 1400);
    } catch (e) { toast(errMsg(e)); }
  }));
}

async function initMini() {
  bindWindowChrome();
  listen('vault-locked', () => { if (state.status) state.status.locked = true; renderMini(); }).catch(() => {});
  try {
    const st = await invoke('get_status');
    state.status = st;
    if (st && !st.locked) await refreshCodes();
    renderMini();
    setInterval(async () => {
      try {
        const list = await invoke('get_codes');
        state.codes = Array.isArray(list) ? list : [];
        state.codesAt = Date.now();
        if (state.status) state.status.locked = false;
        renderMini();
      } catch {
        if (state.status) state.status.locked = true;
        renderMini();
      }
    }, 1000);
  } catch (e) {
    renderMini();
  }
}

// ---------------------------------------------------------------------------
// 事件绑定与启动
// ---------------------------------------------------------------------------

function bindEvents() {
  bindWindowChrome();

  $('#btn-theme').addEventListener('click', async () => {
    const next = effectiveTheme() === 'dark' ? 'light' : 'dark';
    state.theme = next;
    localStorage.setItem('twofa-theme', next);
    applyTheme();
    await saveConfig({ theme: next }, null);
  });

  $('#btn-lock').addEventListener('click', async () => {
    try {
      const st = await invoke('lock_vault');
      renderStatus(st);
    } catch { /* ignore */ }
    showLock();
  });

  $('#btn-add').addEventListener('click', () => openAccountModal(null));
  $('#btn-clip').addEventListener('click', () => openAccountModal(null, 'clip'));
  $('#btn-empty-batch')?.addEventListener('click', () => openAccountModal(null, 'batch'));
  $('#btn-empty-add')?.addEventListener('click', () => openAccountModal(null, 'form'));
  $('#btn-empty-restore')?.addEventListener('click', () => restoreFlow());

  $('#search').addEventListener('input', (ev) => {
    state.search = ev.target.value;
    if (state.page !== 'codes') navigate('codes');
    else {
      state.metaSig = '';
      syncList();
    }
  });
  $('#search').addEventListener('keydown', (ev) => {
    if (ev.key !== 'Enter') return;
    const v = ev.target.value.trim();
    if (!v) return;
    try {
      const prev = JSON.parse(localStorage.getItem('twofa_search_history') || '[]');
      const next = [v, ...prev.filter((x) => x !== v)].slice(0, 8);
      localStorage.setItem('twofa_search_history', JSON.stringify(next));
      const dl = $('#search-history');
      if (dl) dl.innerHTML = next.map((x) => `<option value="${escAttr(x)}"></option>`).join('');
    } catch { /* ignore */ }
  });
  try {
    const prev = JSON.parse(localStorage.getItem('twofa_search_history') || '[]');
    const dl = $('#search-history');
    if (dl && Array.isArray(prev)) dl.innerHTML = prev.slice(0, 8).map((x) => `<option value="${escAttr(String(x))}"></option>`).join('');
    $('#search')?.setAttribute('list', 'search-history');
  } catch { /* ignore */ }

  $('#btn-collapse-sidebar').addEventListener('click', () => {
    state.sidebarCollapsed = true;
    localStorage.setItem('twofa-sidebar-collapsed', '1');
    applySidebarState();
  });
  $('#btn-reveal-sidebar').addEventListener('click', () => {
    state.sidebarCollapsed = false;
    localStorage.setItem('twofa-sidebar-collapsed', '0');
    applySidebarState();
  });
  $('#btn-back-home').addEventListener('click', () => navigate('codes'));
  $('#side-vault-item').addEventListener('click', () => navigate('codes'));

  $$('.nav-item').forEach((btn) => {
    btn.addEventListener('click', () => navigate(btn.dataset.page));
  });

  // 动态插入验证码工具栏按钮 / 分组筛选 / 多选条
  const toolbar = $('.codes-toolbar');
  if (toolbar) {
    const tools = document.createElement('div');
    tools.className = 'codes-tools';
    tools.innerHTML = `
      <select id="sort-mode" class="tool-select" title="排序方式">
        <option value="manual">手动排序</option>
        <option value="name">按名称</option>
        <option value="recent">最近使用</option>
        <option value="group">按分组</option>
      </select>
      <button type="button" class="ghost small-btn" id="btn-multi">多选</button>
      <button type="button" class="ghost small-btn" id="btn-export">${ICONS.download} 导出</button>
      <button type="button" class="ghost small-btn" id="btn-trash">回收站</button>`;
    toolbar.appendChild(tools);
    const sortSel = $('#sort-mode', tools);
    sortSel.value = state.sortMode;
    sortSel.addEventListener('change', () => {
      state.sortMode = sortSel.value;
      localStorage.setItem('twofa-sort', state.sortMode);
      state.metaSig = '';
      syncList();
    });
    $('#btn-multi', tools).addEventListener('click', () => {
      state.multiMode = !state.multiMode;
      state.checked.clear();
      $('#btn-multi', tools).classList.toggle('is-active', state.multiMode);
      state.metaSig = '';
      syncList();
    });
    $('#btn-export', tools).addEventListener('click', () => openExportModal(null));
    $('#btn-trash', tools).addEventListener('click', openTrashModal);
  }
  const pageCodes = $('#page-codes');
  if (pageCodes) {
    const filter = document.createElement('div');
    filter.id = 'group-filter';
    filter.className = 'group-filter hidden';
    const bar = document.createElement('div');
    bar.id = 'selection-bar';
    bar.className = 'selection-bar hidden';
    const dups = document.createElement('div');
    dups.id = 'dups-banner';
    dups.className = 'dups-banner hidden';
    const head = $('#list-head');
    if (head) {
      head.parentNode.insertBefore(dups, head);
      head.parentNode.insertBefore(filter, head);
      head.parentNode.insertBefore(bar, head);
    }
    filter.addEventListener('click', (ev) => {
      const btn = ev.target.closest('[data-group]');
      if (!btn) return;
      state.groupFilter = btn.dataset.group;
      renderGroupFilter();
      applyFilter();
    });
    dups.addEventListener('click', () => openDuplicatesModal());
  }

  $('#list').addEventListener('contextmenu', (ev) => {
    const card = ev.target.closest('.card');
    if (!card) return;
    const item = state.codes.find((c) => c.id === card.dataset.id);
    if (!item) return;
    openCardContextMenu(ev, item);
  });
  document.addEventListener('mousedown', (ev) => {
    if (!ev.target.closest('#ctx-menu')) hideContextMenu();
  });
  document.addEventListener('scroll', hideContextMenu, true);

  $('#list').addEventListener('click', async (ev) => {
    const card = ev.target.closest('.card');
    if (!card) return;
    const item = state.codes.find((c) => c.id === card.dataset.id);
    if (!item) return;
    if (ev.shiftKey && state.lastClickedId && state.lastClickedId !== item.id) {
      const visible = $$('#list .card').filter((el) => !el.classList.contains('hidden')).map((el) => el.dataset.id);
      const a = visible.indexOf(state.lastClickedId);
      const b = visible.indexOf(item.id);
      if (a >= 0 && b >= 0) {
        const [lo, hi] = a < b ? [a, b] : [b, a];
        state.multiMode = true;
        for (let i = lo; i <= hi; i++) state.checked.add(visible[i]);
        state.metaSig = '';
        syncList();
        return;
      }
    }
    if (!ev.target.closest('.card-check') && !state.multiMode) state.lastClickedId = item.id;
    if (ev.target.closest('.card-check')) {
      const cb = $('.card-check', card);
      if (cb.checked) state.checked.add(item.id);
      else state.checked.delete(item.id);
      card.classList.toggle('checked', cb.checked);
      renderSelectionBar();
      return;
    }
    if (state.multiMode) {
      const next = !state.checked.has(item.id);
      if (next) state.checked.add(item.id);
      else state.checked.delete(item.id);
      card.classList.toggle('checked', next);
      const cb = $('.card-check', card);
      if (cb) cb.checked = next;
      renderSelectionBar();
      return;
    }
    setSelected(item.id);
    if (ev.target.closest('.edit')) { openAccountModal(item.id); return; }
    if (ev.target.closest('.del')) { confirmDelete(item); return; }
    if (ev.target.closest('.qr')) { openAccountQr(item.id); return; }
    if (ev.target.closest('.steam-tool')) { openSteamTools(item.id); return; }
    if (ev.target.closest('.copy-user')) {
      if (item.name) {
        try { await invoke('copy_text', { text: item.name }); toast('已复制用户名：' + item.name); } catch (e) { toast(errMsg(e)); }
      }
      return;
    }
    if (ev.target.closest('.open-url')) {
      if (item.url) invoke('open_url', { url: item.url }).catch((e) => toast(errMsg(e)));
      return;
    }
    if (ev.target.closest('.next-hotp')) {
      try {
        const v = await askText('推进 HOTP 计数器', '要推进几步？（1 ~ 1000）', '1', '1', '如果网站连续校验失败或计数器不一致，可一次推进多步；推进前会自动记录撤销点。');
        if (v === null) return;
        const steps = Math.max(1, Math.min(1000, Math.floor(Number(v) || 1)));
        const report = await invoke('increment_hotp_steps', { id: item.id, steps });
        toast(`HOTP 计数器已推进 ${steps} 步`);
        await afterMutation(report);
      } catch (e) { toast(errMsg(e)); }
      return;
    }
    if (ev.target.closest('.reveal')) {
      if (state.revealed.has(item.id)) state.revealed.delete(item.id);
      else state.revealed.add(item.id);
      const ref = state.cards.get(item.id);
      if (ref) {
        const show = state.revealed.has(item.id) || ref.el.matches(':hover');
        ref.lastCode = show ? '' : '__masked__';
        updatePrivacyTimer();
        if (show && ref.codeEl.textContent.startsWith('•')) {
          ref.codeEl.textContent = formatCode(item.code, item.digits);
          ref.lastCode = item.code;
          ref.codeEl.classList.remove('masked');
        }
      }
      return;
    }
    await copyCode(item, card);
  });

  // 创建保险库
  $('#setup-pw')?.addEventListener('input', (ev) => {
    const s = passwordScore(ev.target.value);
    const el = $('#setup-strength');
    if (el) el.textContent = ev.target.value ? `密码强度：${s.label}` : '密码强度：—';
  });
  $('#setup-pick-dir').addEventListener('click', async () => {
    try {
      const dir = await invoke('pick_backup_dir');
      if (!dir) return;
      state.setupDir = dir;
      $('#setup-dir').textContent = dir + ' （创建后立即同步一份加密备份）';
    } catch (e) {
      showErr($('#setup-error'), errMsg(e));
    }
  });

  $('#setup-form').addEventListener('submit', async (ev) => {
    ev.preventDefault();
    const errEl = $('#setup-error');
    errEl.classList.add('hidden');
    const pw = $('#setup-pw').value;
    const pw2 = $('#setup-pw2').value;
    if (pw.length < 8) return showErr(errEl, '主密码至少需要 8 个字符');
    if (pw !== pw2) return showErr(errEl, '两次输入的主密码不一致');
    const btn = $('#setup-submit');
    setBusy(btn, true, '创建中…');
    try {
      const hint = $('#setup-hint')?.value.trim() || '';
      let st = await invoke('setup_vault', { password: pw });
      if (hint) st = await invoke('update_config', { patch: { passwordHint: hint } });
      renderStatus(st);
      if (state.setupDir) {
        try {
          const st2 = await invoke('add_backup_dir', { path: state.setupDir });
          renderStatus(st2);
        } catch (e) {
          toast('保险库已创建，但额外备份目录添加失败：' + errMsg(e), 4200);
        }
        state.setupDir = null;
      }
      $('#setup-pw').value = '';
      $('#setup-pw2').value = '';
      if ($('#setup-hint')) $('#setup-hint').value = '';
      toast('保险库已创建，已开启实时备份');
      await enterMain();
    } catch (e) {
      showErr(errEl, errMsg(e));
      setBusy(btn, false);
    }
  });

  $('#setup-restore').addEventListener('click', () => restoreFlow());
  $('#unlock-restore').addEventListener('click', () => restoreFlow());

  // 解锁
  $('#unlock-form').addEventListener('submit', async (ev) => {
    ev.preventDefault();
    const errEl = $('#unlock-error');
    errEl.classList.add('hidden');
    const pw = $('#unlock-pw').value;
    if (!pw) return;
    const btn = $('#unlock-submit');
    setBusy(btn, true, '解锁中…');
    try {
      const st = await invoke('unlock_vault', { password: pw });
      renderStatus(st);
      $('#unlock-pw').value = '';
      await enterMain();
    } catch (e) {
      showErr(errEl, errMsg(e));
      $('#unlock-pw').select();
    } finally {
      setBusy(btn, false);
    }
  });

  $('#unlock-hint-btn')?.addEventListener('click', () => {
    const box = $('#unlock-hint');
    if (!box) return;
    if (box.classList.contains('hidden')) {
      box.textContent = `主密码提示：${state.status?.passwordHint || ''}`;
      box.classList.remove('hidden');
    } else {
      box.classList.add('hidden');
    }
  });

  $('#unlock-recovery')?.addEventListener('click', openRecoveryUnlockModal);

  $('#unlock-hello')?.addEventListener('click', async () => {
    const errEl = $('#unlock-error');
    errEl.classList.add('hidden');
    const btn = $('#unlock-hello');
    setBusy(btn, true, '等待 Windows Hello…');
    try {
      const st = await invoke('unlock_hello');
      renderStatus(st);
      await enterMain();
    } catch (e) {
      showErr(errEl, errMsg(e));
    } finally {
      setBusy(btn, false);
    }
  });

  window.addEventListener('keydown', (ev) => {
    if (ev.key === 'Escape' && modalStack.length) {
      modalStack[modalStack.length - 1].close();
    }
  });

  // 应用内键盘操作
  window.addEventListener('keydown', async (ev) => {
    if (modalStack.length) return;
    if ($('#screen-main').classList.contains('hidden')) return;
    const target = ev.target;
    const typing = !!target && (
      target.tagName === 'INPUT'
      || target.tagName === 'TEXTAREA'
      || target.tagName === 'SELECT'
      || target.isContentEditable
    );
    const key = ev.key;
    const mod = ev.ctrlKey || ev.metaKey;
    const focusSearch = () => {
      if (state.page !== 'codes') navigate('codes');
      const input = $('#search');
      input.focus();
      input.select();
    };
    if (mod && key.toLowerCase() === 'k') {
      ev.preventDefault();
      openCommandPalette();
      return;
    }
    if (mod && key.toLowerCase() === 'a' && state.page === 'codes' && !typing) {
      const visible = $$('#list .card').filter((el) => !el.classList.contains('hidden')).map((el) => el.dataset.id);
      if (visible.length) {
        ev.preventDefault();
        state.multiMode = true;
        visible.forEach((id) => state.checked.add(id));
        state.metaSig = '';
        syncList();
      }
      return;
    }
    if (state.page === 'codes' && !typing && key === ' ') {
      if (state.selectedId) {
        ev.preventDefault();
        state.multiMode = true;
        if (state.checked.has(state.selectedId)) state.checked.delete(state.selectedId);
        else state.checked.add(state.selectedId);
        state.metaSig = '';
        syncList();
      }
      return;
    }
    if (state.page === 'codes' && !typing && key === 'Delete' && state.checked.size) {
      ev.preventDefault();
      handleBulk('delete');
      return;
    }
    if (mod && key.toLowerCase() === 'f') {
      ev.preventDefault();
      focusSearch();
      return;
    }
    if (mod && key.toLowerCase() === 'l') {
      ev.preventDefault();
      try {
        const st = await invoke('lock_vault');
        renderStatus(st);
      } catch { /* ignore */ }
      showLock();
      return;
    }
    if (mod && (key === '=' || key === '+')) {
      ev.preventDefault();
      const cur = Number(state.status?.config?.uiScale) || 1;
      const next = Math.min(1.6, Math.round((cur + 0.1) * 100) / 100);
      saveConfig({ uiScale: next }, null);
      return;
    }
    if (mod && key === '-') {
      ev.preventDefault();
      const cur = Number(state.status?.config?.uiScale) || 1;
      const next = Math.max(0.6, Math.round((cur - 0.1) * 100) / 100);
      saveConfig({ uiScale: next }, null);
      return;
    }
    if (mod && key === '0') {
      ev.preventDefault();
      saveConfig({ uiScale: 1 }, null);
      return;
    }
    if (typing) {
      if (key === 'Escape' && target.id === 'search') {
        state.search = '';
        target.value = '';
        state.metaSig = '';
        syncList();
        target.blur();
      }
      return;
    }
    if (mod && key.toLowerCase() === 'n') {
      ev.preventDefault();
      openAccountModal(null);
      return;
    }
    if (mod && key.toLowerCase() === 'b') {
      ev.preventDefault();
      copySelectedUsername();
      return;
    }
    if (mod && key.toLowerCase() === 'e') {
      ev.preventDefault();
      openExportModal(null);
      return;
    }
    if (key === '/') {
      ev.preventDefault();
      focusSearch();
      return;
    }
    if (state.page === 'codes' && key === 'ArrowDown') {
      ev.preventDefault();
      selectRelative(1);
    } else if (state.page === 'codes' && key === 'ArrowUp') {
      ev.preventDefault();
      selectRelative(-1);
    } else if (
      state.page === 'codes'
      && key === 'Enter'
      && state.selectedId
      && target
      && target.tagName !== 'BUTTON'
      && target.tagName !== 'A'
    ) {
      ev.preventDefault();
      copySelectedCode();
    } else if (key === 'Escape' && state.search) {
      state.search = '';
      $('#search').value = '';
      state.metaSig = '';
      syncList();
    }
  });

  const activity = () => {
    const now = Date.now();
    if (now - state.touchAt > 15000) {
      state.touchAt = now;
      invoke('touch').catch(() => {});
    }
  };
  ['pointerdown', 'keydown', 'wheel', 'mousemove'].forEach((name) => {
    window.addEventListener(name, activity, { passive: true });
  });
}

function printInPage(html) {
  let area = $('#print-area');
  if (!area) {
    area = document.createElement('div');
    area.id = 'print-area';
    document.body.appendChild(area);
  }
  area.innerHTML = html;
  window.print();
  const clear = () => { if (area) area.innerHTML = ''; };
  window.addEventListener('afterprint', clear, { once: true });
  setTimeout(clear, 60000);
}

let pendingBackupPath = null;
async function processPendingBackupFile() {
  if (!pendingBackupPath) return;
  if ($('#modal-root .modal')) {
    setTimeout(processPendingBackupFile, 1500);
    return;
  }
  const mainVisible = !$('#screen-main')?.classList.contains('hidden');
  const setupVisible = $('#screen-setup') && !$('#screen-setup').classList.contains('hidden');
  if (mainVisible && state.status && state.status.locked) return;
  if (!mainVisible && !setupVisible) return;
  const path = pendingBackupPath;
  pendingBackupPath = null;
  await restoreFlow(path);
}
function queueBackupFile(path) {
  if (!path) return;
  pendingBackupPath = path;
  processPendingBackupFile();
}

function showLanPairRequest(req) {
  if (!req || !req.id) return;
  let answered = false;
  const m = openModal(
    `<div class="modal-head">
       <h2>局域网配对确认</h2>
       <button type="button" class="icon-btn" data-close title="关闭">${ICONS.close}</button>
     </div>
     <p class="muted small">有设备请求通过局域网查看验证码 / 下载加密备份：</p>
     <div class="audit-list">
       <div class="audit-row"><strong>来源 IP</strong><span>${esc(req.ip || '未知')}</span></div>
       <div class="audit-row"><strong>设备</strong><span>${esc(describeUA(req.userAgent))}</span></div>
       <div class="audit-row"><strong>浏览器标识</strong><span class="path">${esc((req.userAgent || '未知').slice(0, 140))}</span></div>
       <div class="audit-row"><strong>连接</strong><span>${req.https ? 'HTTPS' : 'HTTP'}</span></div>
     </div>
     <p class="muted small">如果是你本人正在手机 / 平板上配对，请点击「允许配对」；否则请点击「拒绝」。请求约 60 秒内有效。</p>
     <div class="modal-foot">
       <button type="button" class="ghost" id="lan-pair-deny">拒绝</button>
       <button type="button" class="primary" id="lan-pair-allow">允许配对</button>
     </div>`,
    { small: true, onClose: () => { if (!answered) invoke('respond_lan_pair', { id: req.id, allow: false }).catch(() => {}); } }
  );
  const answer = async (allow) => {
    answered = true;
    try {
      const ok = await invoke('respond_lan_pair', { id: req.id, allow });
      if (!ok) toast('该配对请求已过期或已处理');
      else toast(allow ? '已允许本次局域网配对' : '已拒绝本次局域网配对');
    } catch (e) { toast(errMsg(e)); }
    m.close();
  };
  $('#lan-pair-allow', m.modal).onclick = () => answer(true);
  $('#lan-pair-deny', m.modal).onclick = () => answer(false);
}

let lastClipHintDigest = '';
let clipHintBusy = false;
async function checkClipboardImportHint() {
  if (clipHintBusy) return;
  if (!state.status || state.status.locked) return;
  if ($('#screen-main')?.classList.contains('hidden')) return;
  if ($('#modal-root .modal')) return;
  clipHintBusy = true;
  try {
    const hint = await invoke('clipboard_import_hint');
    if (!hint || !hint.digest || hint.digest === lastClipHintDigest) return;
    lastClipHintDigest = hint.digest;
    const label = hint.kind === 'migration' ? 'Google 迁移链接' : (hint.kind === 'twofa-enc' ? 'TwoFA 加密分享内容' : 'otpauth 链接');
    toast(`剪贴板检测到 ${label}`, 6500, {
      label: '导入',
      fn: () => {
        if (hint.kind === 'twofa-enc') {
          invoke('clipboard_share_text').then((text) => {
            if (!text) { toast('剪贴板内容已变化，请重新复制'); return; }
            openAccountModal(null, 'batch').then(() => {
              setTimeout(() => {
                const ta = $('#batch-text');
                if (ta) ta.value = text;
                $('#batch-parse')?.click();
              }, 180);
            });
          }).catch((e) => toast(errMsg(e)));
        } else {
          openAccountModal(null, 'clip').then(() => setTimeout(() => $('#acct-clip')?.click(), 180));
        }
      },
    });
  } catch { /* 忽略剪贴板读取失败 */ }
  finally { clipHintBusy = false; }
}

function installCapsLockHint() {
  const update = (ev) => {
    const el = ev.target;
    if (!el || el.tagName !== 'INPUT' || el.type !== 'password') return;
    let hint = el.parentElement ? el.parentElement.querySelector('.caps-hint') : null;
    if (!hint) {
      hint = document.createElement('div');
      hint.className = 'caps-hint hidden';
      hint.textContent = '大写锁定（Caps Lock）已开启';
      el.insertAdjacentElement('afterend', hint);
    }
    let on = false;
    try { on = el.getModifierState('CapsLock'); } catch { on = false; }
    hint.classList.toggle('hidden', !on);
  };
  document.addEventListener('keydown', update);
  document.addEventListener('keyup', update);
  document.addEventListener('focusin', (ev) => {
    if (ev.target && ev.target.tagName === 'INPUT' && ev.target.type === 'password') {
      const hint = ev.target.parentElement?.querySelector('.caps-hint');
      if (hint) hint.classList.add('hidden');
    }
  });
}

let clipHideTimer = null;
function showClipboardCountdown(secs) {
  const el = $('#clip-indicator');
  if (!el) return;
  if (clipHideTimer) { clearInterval(clipHideTimer); clipHideTimer = null; }
  let left = Math.floor(Number(secs) || 0);
  if (left <= 0) { el.classList.add('hidden'); return; }
  el.textContent = `剪贴板将在 ${left} 秒后清空`;
  el.classList.remove('hidden');
  clipHideTimer = setInterval(() => {
    left -= 1;
    if (left <= 0) {
      clearInterval(clipHideTimer);
      clipHideTimer = null;
      el.classList.add('hidden');
    } else {
      el.textContent = `剪贴板将在 ${left} 秒后清空`;
    }
  }, 1000);
}

async function bindTauriEvents() {
  try {
    await listen('clipboard-copied', (ev) => {
      if (IS_MINI) return;
      showClipboardCountdown(ev.payload);
    });
    await listen('lan-pair-request', (ev) => {
      if (IS_MINI) return;
      showLanPairRequest(ev.payload || {});
    }).catch(() => {});
    await listen('open-backup-file', (ev) => {
      if (IS_MINI) return;
      queueBackupFile(String(ev.payload || ''));
    }).catch(() => {});
    window.addEventListener('focus', () => setTimeout(checkClipboardImportHint, 350));
    document.addEventListener('visibilitychange', () => { if (!document.hidden) setTimeout(checkClipboardImportHint, 350); });
    await listen('vault-locked', () => {
      if (IS_MINI) {
        if (state.status) state.status.locked = true;
        renderMini();
        return;
      }
      if (!$('#screen-main').classList.contains('hidden')) showLock();
    });
    await listen('quick-search', () => {
      if (IS_MINI) return;
      showCodesAndSearch();
    });
    await listen('backup-warning', (ev) => {
      const warnings = ev.payload || [];
      if (state.status) {
        state.status.backupLastError = warnings[0] || '';
        renderStatus(state.status);
      }
      if (warnings.length) toast(`备份失败：${warnings[0]}`, 5000);
    });
    await listen('hotkey-status', (ev) => {
      const errors = ev.payload || [];
      if (state.status) {
        state.status.hotkeyErrors = errors;
        if (state.page === 'security') renderSettingsPages();
      }
      if (errors.length) toast(errors[0], 4500);
    });
    await listen('tauri://drag-enter', () => {
      if (!IS_MINI) $('#drop-overlay')?.classList.remove('hidden');
    });
    await listen('tauri://drag-leave', () => {
      $('#drop-overlay')?.classList.add('hidden');
    });
    await listen('tauri://drag-drop', (ev) => {
      $('#drop-overlay')?.classList.add('hidden');
      if (IS_MINI) return;
      const paths = ev.payload?.paths || ev.payload || [];
      handleDroppedPaths(Array.isArray(paths) ? paths : []);
    });
  } catch { /* ignore */ }
}

function showCodesAndSearch() {
  if (!$('#screen-main').classList.contains('hidden')) {
    if (state.page !== 'codes') navigate('codes');
    const input = $('#search');
    if (input) { input.focus(); input.select(); }
  }
}

async function init() {
  if (IS_MINI) {
    await initMini();
    return;
  }
  applyTheme();
  applySidebarState();
  renderSmartGroups();
  bindEvents();
  installCapsLockHint();
  bindTauriEvents();
  try {
    const st = await invoke('get_status');
    renderStatus(st);
    const pendingFile = await invoke('take_pending_open_file').catch(() => null);
    if (pendingFile) pendingBackupPath = pendingFile;
    if (!st.initialized) { showSetup(); processPendingBackupFile(); }
    else if (st.locked) showLock();
    else await enterMain();
    refreshDuplicates();
  } catch (e) {
    hideScreens();
    toast('初始化失败：' + errMsg(e), 5000);
  }
}

init();
