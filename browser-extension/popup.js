const $ = (id) => document.getElementById(id);
let cfg = { apiUrl: 'http://127.0.0.1:17632', apiToken: '' };
let timer = null;
let lastCodes = [];
let recentIds = [];

async function loadConfig() {
  cfg = await chrome.storage.local.get(['apiUrl', 'apiToken']);
  if (!cfg.apiUrl) cfg.apiUrl = 'http://127.0.0.1:17632';
  if (!cfg.apiToken) cfg.apiToken = '';
  const st = await chrome.storage.local.get(['recentIds']);
  recentIds = Array.isArray(st.recentIds) ? st.recentIds : [];
}

function markRecent(id) {
  if (!id) return;
  recentIds = [id, ...recentIds.filter((x) => x !== id)].slice(0, 5);
  chrome.storage.local.set({ recentIds }).catch(() => {});
}

function escAttr(s) { return String(s == null ? '' : s).replace(/[&<>"']/g, (m) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[m])); }
function fmt(c, d) { if (!c) return '------'; if (!/^\d+$/.test(c)) return c; const h = Math.ceil((d || c.length) / 2); return c.length > h ? c.slice(0, h) + ' ' + c.slice(h) : c; }

async function fillActiveTab(code) {
  try {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
    if (!tab || !tab.id) return false;
    await chrome.scripting.executeScript({
      target: { tabId: tab.id },
      func: (value) => {
        const isOtp = (el) => {
          if (!el || el.disabled || el.readOnly) return false;
          const ac = (el.getAttribute('autocomplete') || '').toLowerCase();
          const im = (el.getAttribute('inputmode') || '').toLowerCase();
          const name = ((el.name || '') + ' ' + (el.id || '') + ' ' + (el.placeholder || '')).toLowerCase();
          return (ac === 'one-time-code' || im === 'numeric' || /code|otp|totp|验证码|token|twofa|2fa/.test(name)) && el.offsetParent !== null;
        };
        const inputs = [...document.querySelectorAll('input')].filter(isOtp);
        const target = inputs.find((el) => document.activeElement === el) || inputs[0];
        if (!target) return false;
        const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
        setter.call(target, value);
        target.dispatchEvent(new Event('input', { bubbles: true }));
        target.dispatchEvent(new Event('change', { bubbles: true }));
        target.focus();
        return true;
      },
      args: [code],
    });
    return true;
  } catch { return false; }
}

async function copy(text) {
  try { await navigator.clipboard.writeText(text); return true; } catch { return false; }
}

function render(list, message, bad) {
  const root = $('list');
  if (!list.length) {
    root.innerHTML = `<div class="msg ${bad ? 'bad' : ''}">${escAttr(message || '没有匹配的账户')}</div>`;
    return;
  }
  root.innerHTML = '';
  for (const c of list) {
    const node = $('tpl').content.cloneNode(true);
    const isRecent = recentIds.includes(c.id);
    const issuer = node.querySelector('.issuer');
    issuer.textContent = (c.issuer || c.name || '未命名') + (isRecent ? ' · 最近' : '');
    node.querySelector('.name').textContent = c.issuer ? (c.name || '') : '';
    const btn = node.querySelector('.code');
    btn.textContent = fmt(c.code, c.digits);
    btn.onclick = async () => {
      markRecent(c.id);
      await copy(c.code);
      const filled = await fillActiveTab(c.code);
      btn.textContent = filled ? '已填入 ✓' : '已复制 ✓';
      setTimeout(() => { btn.textContent = fmt(c.code, c.digits); }, 1200);
    };
    node.querySelector('.rem').textContent = c.remaining + 's';
    node.querySelector('.rem').dataset.rem = String(c.remaining);
    node.querySelector('.rem').dataset.at = String(Date.now());
    node.querySelector('.rem').dataset.period = String(c.period || 30);
    root.appendChild(node);
  }
}

async function refresh() {
  if (!cfg.apiToken) {
    render([], '尚未设置 API 令牌。请点击右上角「设置」并先在 TwoFA 中启用本地 API。', true);
    return;
  }
  try {
    const q = $('q').value.trim();
    const r = await fetch(`${cfg.apiUrl}/api/codes?q=${encodeURIComponent(q)}`, { headers: { Authorization: `Bearer ${cfg.apiToken}` } });
    if (r.status === 401) { render([], 'API 令牌不正确，请在设置里重新填写。', true); return; }
    if (r.status === 423) { render([], 'TwoFA 当前已锁定，请先在电脑上解锁。', true); return; }
    if (!r.ok) { render([], `请求失败：HTTP ${r.status}`, true); return; }
    const data = await r.json();
    lastCodes = data.codes || [];
    try {
      const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
      const host = tab && tab.url && /^https?:/i.test(tab.url) ? new URL(tab.url).hostname.replace(/^www./i, '') : '';
      if (host) {
        const hostScore = (c) => {
          if (!c.url) return 0;
          try {
            const h = new URL(c.url.includes('://') ? c.url : 'https://' + c.url).hostname.replace(/^www./i, '');
            return h === host || h.endsWith('.' + host) || host.endsWith('.' + h) ? 2 : 0;
          } catch { return c.url.toLowerCase().includes(host) ? 2 : 0; }
        };
        const score = (c) => {
          const idx = recentIds.indexOf(c.id);
          return hostScore(c) * 10 + (idx >= 0 ? 10 - idx : 0);
        };
        lastCodes.sort((a, b) => score(b) - score(a));
      } else {
        lastCodes.sort((a, b) => {
          const ia = recentIds.indexOf(a.id), ib = recentIds.indexOf(b.id);
          return (ia < 0 ? 99 : ia) - (ib < 0 ? 99 : ib);
        });
      }
    } catch {}
    render(lastCodes, '没有匹配的账户');
  } catch (e) {
    render([], '无法连接本机 TwoFA（请确认应用正在运行且已启用本地 API）。', true);
  }
}

$('opts').onclick = () => chrome.runtime.openOptionsPage();
$('q').addEventListener('input', () => refresh());
loadConfig().then(refresh);
timer = setInterval(refresh, 2100);
setInterval(() => {
  document.querySelectorAll('.rem').forEach((el) => {
    const at = Number(el.dataset.at || 0);
    const rem = Number(el.dataset.rem || 0) - (Date.now() - at) / 1000;
    const period = Number(el.dataset.period || 30);
    if (rem <= 0) { el.textContent = '刷新中…'; return; }
    el.textContent = Math.ceil(rem) + 's';
    el.style.opacity = rem <= 5 ? '0.55' : '1';
  });
}, 250);
window.addEventListener('unload', () => clearInterval(timer));
